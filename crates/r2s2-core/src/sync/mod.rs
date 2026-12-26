use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use tokio::sync::{mpsc as tmpsc, Semaphore};
use tokio::task::JoinSet;

use crate::db::SqliteStore;
use crate::feed::parser::redacted;
use crate::freshrss::api::{FreshRssApi, FreshRssError};
use crate::freshrss::sync::{sync, Dropped};
use crate::model::{Article, Feed};
use crate::store::{FeedFetcher, FeedMetaUpdate, FetchResult, IconError, IconFetcher, IconRequest};

// ── Public types ──────────────────────────────────────────────────────────────

/// Commands the UI sends to the sync loop.
pub enum SyncCommand {
    /// A feed has just been inserted in the DB; fetch it immediately.
    /// The URL can have white space around it, which the stored URL does not have.
    AddFeed(String),
    /// Refresh a single feed by its DB id.
    RefreshFeed(i64),
    /// Refresh every feed.
    RefreshAll,
    /// Sync the FreshRSS source.
    SyncFreshRss,
}

/// Events the sync loop sends back to the UI.
pub enum UiUpdate {
    ArticlesAdded { feed_id: i64, articles: Vec<Article> },
    FeedMetaUpdated { feed_id: i64, title: String, site_url: Option<String> },
    UnreadCountChanged { feed_id: i64, unread: i32 },
    SyncError { feed_id: i64, message: String },
    /// A FreshRSS sync wrote the server state to the store.
    SourceSynced,
    /// How the last FreshRSS sync of a source ended: with no error, or with this one.
    FreshRssStatus { source_id: i64, error: Option<FreshRssError> },
    /// The icon of a feed is stored.
    /// It can arrive inside a fetch run, and it does not count as a run.
    FeedIconUpdated { feed_id: i64, png: Vec<u8> },
    /// A fetch run starts.
    /// Each one is followed by exactly one `SyncDone`.
    SyncStarted,
    /// The fetch run that `SyncStarted` announced is over.
    SyncDone,
}

const SYNC_INTERVAL: Duration = Duration::from_mins(15);

/// The number of feeds that a refresh fetches at the same time.
const PARALLEL_FETCHES: usize = 8;

/// The number of icon attempts that run at the same time.
const PARALLEL_ICONS: usize = 4;

/// The time that one icon attempt may run, from the moment it gets a slot.
const ICON_ATTEMPT_LIMIT: Duration = Duration::from_secs(60);

/// A feed is due for a new icon attempt this long after its last attempt.
const ICON_RETRY: TimeDelta = TimeDelta::days(7);

// ── Entry point ───────────────────────────────────────────────────────────────

/// Spawn the background sync loop on a dedicated OS thread.
///
/// Returns the receiver for UI updates.
/// Its `recv()` needs no tokio runtime, so a GUI event loop can await it.
///
/// The loop shuts down cleanly when `rx_cmd` is dropped (channel closed).
pub fn spawn_sync_loop<F: FeedFetcher + 'static, I: IconFetcher, A: FreshRssApi>(
    db_path: PathBuf,
    fetcher: Arc<F>,
    icon_fetcher: Arc<I>,
    freshrss: Arc<A>,
    rx_cmd: tmpsc::UnboundedReceiver<SyncCommand>,
) -> tmpsc::UnboundedReceiver<UiUpdate> {
    let (tx_ui, rx_ui) = tmpsc::unbounded_channel::<UiUpdate>();

    std::thread::spawn(move || {
        let Ok(store) = SqliteStore::open(&db_path)
            .inspect_err(|e| log::error!("sync: failed to open DB: {e}"))
        else {
            return;
        };

        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .inspect_err(|e| log::error!("sync: failed to build tokio runtime: {e}"))
        else {
            return;
        };

        rt.block_on(run_sync(store, fetcher, icon_fetcher, freshrss, rx_cmd, tx_ui));
    });

    rx_ui
}

// ── Async core ────────────────────────────────────────────────────────────────

async fn run_sync<F: FeedFetcher + 'static, I: IconFetcher, A: FreshRssApi>(
    store: SqliteStore,
    fetcher: Arc<F>,
    icon_fetcher: Arc<I>,
    freshrss: Arc<A>,
    mut rx_cmd: tmpsc::UnboundedReceiver<SyncCommand>,
    tx_ui: tmpsc::UnboundedSender<UiUpdate>,
) {
    let mut icons = IconScheduler::new(icon_fetcher, ICON_ATTEMPT_LIMIT);
    let mut dropped = Dropped::default();

    // Unlike `interval()`, the first tick doesn't fire at once,
    // so the initial sync below doesn't run twice.
    let mut interval =
        tokio::time::interval_at(tokio::time::Instant::now() + SYNC_INTERVAL, SYNC_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Kick off an initial sync immediately.
    synced(&tx_ui, refresh_all(&store, &fetcher, &*freshrss, &mut dropped, &mut icons, &tx_ui)).await;

    loop {
        tokio::select! {
            _ = interval.tick() => {
                synced(&tx_ui, refresh_all(&store, &fetcher, &*freshrss, &mut dropped, &mut icons, &tx_ui)).await;
            }
            done = icons.next_done() => icons.settle(done, &store, &tx_ui),
            cmd = rx_cmd.recv() => {
                match cmd {
                    Some(SyncCommand::RefreshAll) => {
                        synced(&tx_ui, refresh_all(&store, &fetcher, &*freshrss, &mut dropped, &mut icons, &tx_ui)).await;
                    }
                    Some(SyncCommand::RefreshFeed(id)) => {
                        synced(&tx_ui, async {
                            icons.forget_settled();
                            match store.get_local_feeds() {
                                Ok(feeds) => match feeds.into_iter().find(|f| f.id == id) {
                                    Some(feed) => {
                                        refresh_feed(&feed, &store, &*fetcher, &mut icons, true, &tx_ui).await
                                    }
                                    // A feed that is not Local is a FreshRSS feed, or is gone.
                                    None => sync_freshrss(&store, &*freshrss, &mut dropped, &mut icons, Some(id), &tx_ui).await,
                                },
                                Err(e) => log::error!("sync: RefreshFeed: get_feeds failed: {e}"),
                            }
                        })
                        .await;
                    }
                    Some(SyncCommand::AddFeed(url)) => {
                        synced(&tx_ui, async {
                            icons.forget_settled();
                            match store.get_local_feeds() {
                                Ok(feeds) => {
                                    if let Some(feed) = feeds.into_iter().find(|f| f.url == url.trim()) {
                                        refresh_feed(&feed, &store, &*fetcher, &mut icons, false, &tx_ui).await;
                                    } else {
                                        log::warn!("{}", missing_feed_message(&url));
                                    }
                                }
                                Err(e) => log::error!("sync: AddFeed: get_feeds failed: {e}"),
                            }
                        })
                        .await;
                    }
                    Some(SyncCommand::SyncFreshRss) => {
                        synced(&tx_ui, async {
                            icons.forget_settled();
                            sync_freshrss(&store, &*freshrss, &mut dropped, &mut icons, None, &tx_ui).await;
                        })
                        .await;
                    }
                    None => {
                        log::info!("sync: command channel closed, shutting down");
                        break;
                    }
                }
            }
        }
    }
}

/// Run one fetch run between a `SyncStarted` and a `SyncDone`.
/// Every path of `run` ends in the `SyncDone`, early returns included.
async fn synced<T>(tx_ui: &tmpsc::UnboundedSender<UiUpdate>, run: impl Future<Output = T>) -> T {
    send_or_log(tx_ui, UiUpdate::SyncStarted);
    let out = run.await;
    send_or_log(tx_ui, UiUpdate::SyncDone);
    out
}

/// Fetch every Local feed, up to `PARALLEL_FETCHES` at the same time, then sync the FreshRSS source.
/// The results go to the store one by one, as the fetches finish.
/// An icon result that arrives meanwhile goes to the store at once.
async fn refresh_all<F: FeedFetcher + 'static, I: IconFetcher>(
    store: &SqliteStore,
    fetcher: &Arc<F>,
    freshrss: &impl FreshRssApi,
    dropped: &mut Dropped,
    icons: &mut IconScheduler<I>,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    icons.forget_settled();
    let Ok(feeds) = store
        .get_local_feeds()
        .inspect_err(|e| log::error!("sync: get_feeds failed: {e}"))
    else {
        return;
    };
    let mut feeds = feeds.into_iter();
    let mut fetches = JoinSet::new();
    loop {
        while fetches.len() < PARALLEL_FETCHES
            && let Some(feed) = feeds.next()
        {
            let fetcher = fetcher.clone();
            fetches.spawn(async move {
                let result = fetch(&feed, &*fetcher).await;
                (feed, result)
            });
        }
        tokio::select! {
            joined = fetches.join_next() => match joined {
                Some(Ok((feed, result))) => {
                    if let Some(request) = apply_fetch(&feed, result, store, tx_ui) {
                        icons.schedule(&feed, request, false);
                    }
                }
                Some(Err(e)) => log::error!("sync: fetch task failed: {e}"),
                None => break,
            },
            done = icons.next_done() => icons.settle(done, store, tx_ui),
        }
    }
    // After the Local fetches, so that the two never write at the same time.
    sync_freshrss(store, freshrss, dropped, icons, None, tx_ui).await;
}

/// Sync the FreshRSS source, then start the icon attempts of its feeds.
/// `forced` names a feed whose attempt skips the 7-day wait.
/// A failed sync starts no attempt.
async fn sync_freshrss<I: IconFetcher>(
    store: &SqliteStore,
    api: &impl FreshRssApi,
    dropped: &mut Dropped,
    icons: &mut IconScheduler<I>,
    forced: Option<i64>,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let source_id = store
        .get_freshrss_account()
        .inspect_err(|e| log::error!("sync: get_freshrss_account failed: {e}"))
        .ok()
        .flatten()
        .map(|account| account.source_id);
    let syncing = sync(store, api, dropped, Utc::now());
    tokio::pin!(syncing);
    let result = loop {
        tokio::select! {
            result = &mut syncing => break result,
            done = icons.next_done() => icons.settle(done, store, tx_ui),
        }
    };
    match result {
        Ok(Some(synced)) => {
            // A reload resets the sidebar and the list, and ends a drag.
            if synced.changed {
                send_or_log(tx_ui, UiUpdate::SourceSynced);
            }
            report_status(tx_ui, source_id, None);
            for feed in synced.feeds {
                // The server gives no feed image.
                let request = icon_request(&feed, feed.site_url.clone(), Vec::new());
                icons.schedule(&feed, request, forced == Some(feed.id));
            }
        }
        Ok(None) => {}
        Err(e) => {
            log::warn!("sync: FreshRSS sync failed: {e:#}");
            // A failure of the store says nothing about the server.
            if let Some(&error) = e.downcast_ref::<FreshRssError>() {
                report_status(tx_ui, source_id, Some(error));
            }
        }
    }
}

fn report_status(tx_ui: &tmpsc::UnboundedSender<UiUpdate>, source_id: Option<i64>, error: Option<FreshRssError>) {
    if let Some(source_id) = source_id {
        send_or_log(tx_ui, UiUpdate::FreshRssStatus { source_id, error });
    }
}

/// Fetch one feed.
/// `force` skips the 7-day wait of the icon attempt.
async fn refresh_feed<I: IconFetcher>(
    feed: &Feed,
    store: &SqliteStore,
    fetcher: &impl FeedFetcher,
    icons: &mut IconScheduler<I>,
    force: bool,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let fetching = fetch(feed, fetcher);
    tokio::pin!(fetching);
    let result = loop {
        tokio::select! {
            result = &mut fetching => break result,
            done = icons.next_done() => icons.settle(done, store, tx_ui),
        }
    };
    if let Some(request) = apply_fetch(feed, result, store, tx_ui) {
        icons.schedule(feed, request, force);
    }
}

async fn fetch(feed: &Feed, fetcher: &impl FeedFetcher) -> anyhow::Result<FetchResult> {
    log::debug!("sync: fetching feed {} ({})", feed.id, redacted(&feed.url));
    fetcher.fetch(&feed.url, feed.etag.as_deref(), feed.last_modified.as_deref()).await
}

/// Store the result of a fetch, and tell the UI what changed.
/// Returns the icon request of the feed, after a 200 that was saved or after a 304.
/// A failed fetch and a failed save give none, so they start no icon attempt.
fn apply_fetch(
    feed: &Feed,
    result: anyhow::Result<FetchResult>,
    store: &SqliteStore,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) -> Option<IconRequest> {
    let feed_id = feed.id;
    match result {
        Ok(FetchResult::NotModified) => {
            log::debug!("sync: feed {feed_id} not modified");
            Some(icon_request(feed, feed.site_url.clone(), Vec::new()))
        }
        Ok(FetchResult::Feed { mut parsed, etag, last_modified }) => {
            let now = Utc::now().to_rfc3339();
            // The store keeps the old link when the new answer has none.
            let site_url = parsed.site_url.clone().or_else(|| feed.site_url.clone());
            let feed_images = std::mem::take(&mut parsed.image_urls);

            // Stamp articles with the correct feed_id (fetcher sets it to 0).
            for a in &mut parsed.articles {
                a.feed_id = feed_id;
            }

            let meta_update = FeedMetaUpdate {
                title: parsed.title.clone(),
                site_url: parsed.site_url.clone(),
                etag,
                last_modified,
                last_fetched_at: Some(now),
            };

            if let Err(e) = store.save_fetch(feed_id, meta_update, &parsed.articles) {
                log::error!("sync: save_fetch for feed {feed_id}: {e}");
                send_or_log(tx_ui, UiUpdate::SyncError { feed_id, message: e.to_string() });
                return None;
            }

            if let Some(title) = parsed.title {
                send_or_log(
                    tx_ui,
                    UiUpdate::FeedMetaUpdated {
                        feed_id,
                        title,
                        site_url: parsed.site_url,
                    },
                );
            }

            if !parsed.articles.is_empty() {
                send_or_log(
                    tx_ui,
                    UiUpdate::ArticlesAdded { feed_id, articles: parsed.articles },
                );
            }

            match store.unread_count_for_feed(feed_id) {
                Ok(unread) => send_or_log(tx_ui, UiUpdate::UnreadCountChanged { feed_id, unread }),
                Err(e) => log::warn!("sync: unread_count_for_feed {feed_id}: {e}"),
            }
            Some(icon_request(feed, site_url, feed_images))
        }
        Err(e) => {
            log::warn!("sync: fetch failed for feed {feed_id}: {e}");
            send_or_log(tx_ui, UiUpdate::SyncError { feed_id, message: e.to_string() });
            None
        }
    }
}

/// The request of an icon attempt.
/// A stored link that is not an absolute `http` or `https` URL counts as none.
fn icon_request(feed: &Feed, site_url: Option<String>, feed_images: Vec<String>) -> IconRequest {
    let usable = |link: &String| {
        url::Url::parse(link).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    };
    IconRequest { feed_url: feed.url.clone(), site_url: site_url.filter(usable), feed_images }
}

// ── Icon attempts ─────────────────────────────────────────────────────────────

/// The end of one icon attempt.
struct IconDone {
    feed_id: i64,
    feed_url: String,
    /// The icon, when the attempt found one.
    png: Option<Vec<u8>>,
    /// Why the attempt found none.
    error: Option<IconError>,
}

/// Sends the end of an attempt when the task ends, also when the task panics.
struct DoneGuard {
    done: IconDone,
    tx: tmpsc::UnboundedSender<IconDone>,
}

impl DoneGuard {
    /// Send the end of the attempt, with its result.
    fn end(mut self, result: Result<Vec<u8>, IconError>) {
        match result {
            Ok(png) => {
                self.done.png = Some(png);
                self.done.error = None;
            }
            Err(error) => self.done.error = Some(error),
        }
    }
}

impl Drop for DoneGuard {
    fn drop(&mut self) {
        let done = IconDone {
            feed_id: self.done.feed_id,
            feed_url: std::mem::take(&mut self.done.feed_url),
            png: self.done.png.take(),
            error: self.done.error.take(),
        };
        let _ = self.tx.send(done);
    }
}

/// Runs the icon attempts apart from the article fetches.
/// A task never touches the store.
/// It reports to the loop, and the loop writes the result.
struct IconScheduler<I> {
    fetcher: Arc<I>,
    slots: Arc<Semaphore>,
    /// How long one attempt may run, from the moment it gets a slot.
    limit: Duration,
    running: HashSet<(i64, String)>,
    /// When each attempt settled in the current run, by feed id and feed URL.
    /// A run works on a list of feeds that an attempt can outlive.
    /// Each run clears the map before it reads its list.
    settled: HashMap<(i64, String), DateTime<Utc>>,
    tx: tmpsc::UnboundedSender<IconDone>,
    rx: tmpsc::UnboundedReceiver<IconDone>,
}

impl<I: IconFetcher> IconScheduler<I> {
    fn new(fetcher: Arc<I>, limit: Duration) -> Self {
        let (tx, rx) = tmpsc::unbounded_channel();
        Self {
            fetcher,
            slots: Arc::new(Semaphore::new(PARALLEL_ICONS)),
            limit,
            running: HashSet::new(),
            settled: HashMap::new(),
            tx,
            rx,
        }
    }

    /// Start an attempt for a feed, unless one runs or the feed is not due.
    /// `force` skips the 7-day wait.
    fn schedule(&mut self, feed: &Feed, request: IconRequest, force: bool) {
        if self.running.contains(&(feed.id, feed.url.clone())) {
            return;
        }
        if !force && !self.is_due(feed, Utc::now()) {
            return;
        }
        self.running.insert((feed.id, feed.url.clone()));
        let fetcher = self.fetcher.clone();
        let slots = self.slots.clone();
        let limit = self.limit;
        let guard = DoneGuard {
            // Until the task ends in `end`, the attempt counts as a task failure.
            done: IconDone { feed_id: feed.id, feed_url: feed.url.clone(), png: None, error: Some(IconError::Task) },
            tx: self.tx.clone(),
        };
        tokio::spawn(async move {
            let Ok(_slot) = slots.acquire_owned().await else {
                return;
            };
            let result = match tokio::time::timeout(limit, fetcher.fetch_icon(request)).await {
                Ok(result) => result,
                Err(_) => Err(IconError::Timeout),
            };
            guard.end(result);
        });
    }

    /// The last attempt is the time that settled in this loop, else the stored time.
    /// This loop is the only writer, so a settled time is newer than the stored time of an old list.
    /// A time in the future counts as due.
    fn is_due(&self, feed: &Feed, now: DateTime<Utc>) -> bool {
        let settled = self.settled.get(&(feed.id, feed.url.clone())).copied();
        match settled.or(feed.icon_attempted_at) {
            Some(last) => last > now || now - last >= ICON_RETRY,
            None => true,
        }
    }

    /// Start a run: a list that is read from now on already holds the stored times.
    fn forget_settled(&mut self) {
        self.settled.clear();
    }

    /// The next attempt that ended.
    async fn next_done(&mut self) -> IconDone {
        match self.rx.recv().await {
            Some(done) => done,
            // The scheduler holds a sender, so the channel stays open.
            None => std::future::pending().await,
        }
    }

    /// Store the result of an attempt, and tell the UI about a new icon.
    /// A feed that is gone, or whose id a new feed took, changes nothing.
    fn settle(&mut self, done: IconDone, store: &SqliteStore, tx_ui: &tmpsc::UnboundedSender<UiUpdate>) {
        let IconDone { feed_id, feed_url, png, error } = done;
        self.running.remove(&(feed_id, feed_url.clone()));
        if let Some(error) = error {
            log::debug!("sync: no icon for feed {feed_id} ({}): {error}", redacted(&feed_url));
        }
        let now = Utc::now();
        match store.set_feed_icon(feed_id, &feed_url, png.as_deref(), now) {
            Ok(true) => {
                self.settled.insert((feed_id, feed_url), now);
                if let Some(png) = png {
                    send_or_log(tx_ui, UiUpdate::FeedIconUpdated { feed_id, png });
                }
            }
            Ok(false) => log::debug!("sync: feed {feed_id} is gone, its icon attempt is dropped"),
            Err(e) => log::error!("sync: set_feed_icon for feed {feed_id}: {e}"),
        }
    }
}

/// Send a UI update, logging if the receiver has been dropped.
fn send_or_log(tx: &tmpsc::UnboundedSender<UiUpdate>, update: UiUpdate) {
    if let Err(_e) = tx.send(update) {
        log::debug!("sync: UI update channel closed");
    }
}

/// The log line for an added feed that the Local source does not have.
fn missing_feed_message(url: &str) -> String {
    format!("sync: AddFeed: no Local feed with url {}", redacted(url))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use super::*;
    use crate::feed::parser::ParsedFeed;
    use crate::freshrss::api::{FreshRssError, Mark};
    use crate::freshrss::sync::fake::{feed as server_feed, item, FakeApi};
    use crate::logic::feeds::add_feed;

    /// An icon fetcher that finds nothing.
    struct NoIcons;

    impl IconFetcher for NoIcons {
        async fn fetch_icon(&self, _: IconRequest) -> Result<Vec<u8>, IconError> {
            Err(IconError::Fetch)
        }
    }

    /// Takes a second per fetch, and gives each feed its URL as the title.
    #[derive(Default)]
    struct CountingFetcher {
        fetches: AtomicUsize,
        in_flight: AtomicUsize,
        most_in_flight: AtomicUsize,
    }

    impl FeedFetcher for CountingFetcher {
        async fn fetch(
            &self,
            url: &str,
            _etag: Option<&str>,
            _last_modified: Option<&str>,
        ) -> anyhow::Result<FetchResult> {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            let in_flight = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_in_flight.fetch_max(in_flight, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            let parsed = ParsedFeed { articles: Vec::new(), title: Some(url.into()), site_url: None, links: Vec::new(), image_urls: Vec::new() };
            Ok(FetchResult::Feed { parsed, etag: None, last_modified: None })
        }
    }

    struct SyncRun {
        fetcher: Arc<CountingFetcher>,
        /// The URL of each feed, by feed id.
        urls: HashMap<i64, String>,
        /// The feed titles that the UI got, by feed id.
        titles: HashMap<i64, String>,
    }

    /// Runs the sync loop with `feeds` feeds, for `minutes` of paused tokio time.
    async fn sync_for(feeds: usize, minutes: u64) -> SyncRun {
        let store = SqliteStore::open_in_memory().unwrap();
        let urls: HashMap<i64, String> = (0..feeds)
            .map(|i| {
                let url = format!("https://{i}.example/feed");
                (store.insert_feed(&url, None).unwrap(), url)
            })
            .collect();
        let fetcher = Arc::new(CountingFetcher::default());
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_ui, mut rx_ui) = tmpsc::unbounded_channel();

        let sync = run_sync(store, fetcher.clone(), Arc::new(NoIcons), Arc::new(FakeApi::default()), rx_cmd, tx_ui);
        let stop = async move {
            tokio::time::sleep(Duration::from_mins(minutes)).await;
            drop(tx_cmd);
        };
        tokio::join!(sync, stop);

        let mut titles = HashMap::new();
        while let Ok(update) = rx_ui.try_recv() {
            if let UiUpdate::FeedMetaUpdated { feed_id, title, .. } = update {
                titles.insert(feed_id, title);
            }
        }
        SyncRun { fetcher, urls, titles }
    }

    #[tokio::test(start_paused = true)]
    async fn fetches_each_feed_once_at_startup() {
        let run = sync_for(1, 1).await;
        assert_eq!(run.fetcher.fetches.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn fetches_again_after_the_interval() {
        let run = sync_for(1, 16).await;
        assert_eq!(run.fetcher.fetches.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn fetches_up_to_eight_feeds_at_once() {
        let run = sync_for(20, 1).await;
        assert_eq!(run.fetcher.fetches.load(Ordering::SeqCst), 20);
        assert_eq!(run.fetcher.most_in_flight.load(Ordering::SeqCst), PARALLEL_FETCHES);
        // Each result reaches the feed that it was fetched for.
        assert_eq!(run.titles, run.urls);
    }

    #[tokio::test(start_paused = true)]
    async fn a_freshrss_feed_is_never_fetched_from_its_site() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.insert_feed("https://local.example/feed", None).unwrap();
        let source = store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        let remote = store.insert_feed_in_source("https://remote.example/feed", None, source).unwrap();
        let fetcher = Arc::new(CountingFetcher::default());
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_ui, _rx_ui) = tmpsc::unbounded_channel();
        for command in [
            SyncCommand::RefreshFeed(remote),
            SyncCommand::AddFeed("https://remote.example/feed".into()),
            SyncCommand::RefreshAll,
        ] {
            tx_cmd.send(command).unwrap();
        }

        let sync = run_sync(store, fetcher.clone(), Arc::new(NoIcons), Arc::new(FakeApi::default()), rx_cmd, tx_ui);
        let stop = async move {
            tokio::time::sleep(Duration::from_mins(16)).await;
            drop(tx_cmd);
        };
        tokio::join!(sync, stop);

        // The Local feed: the first refresh, Refresh All and the timed refresh.
        assert_eq!(fetcher.fetches.load(Ordering::SeqCst), 3);
    }

    /// What the UI sees of a run: the two sync events, and any other update.
    #[derive(Debug, PartialEq)]
    enum Seen {
        Started,
        Done,
        /// An icon update, which may sit anywhere.
        Icon,
        Other,
    }

    fn seen_of(update: &UiUpdate) -> Seen {
        match update {
            UiUpdate::SyncStarted => Seen::Started,
            UiUpdate::SyncDone => Seen::Done,
            UiUpdate::FeedIconUpdated { .. } => Seen::Icon,
            _ => Seen::Other,
        }
    }

    /// A database file that goes away, with its `-wal` and `-shm` files, when the test ends.
    struct TempDb(std::path::PathBuf);

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut name = self.0.clone().into_os_string();
                name.push(suffix);
                let _ = std::fs::remove_file(name);
            }
        }
    }

    struct FailingFetcher;

    impl FeedFetcher for FailingFetcher {
        async fn fetch(&self, _: &str, _: Option<&str>, _: Option<&str>) -> anyhow::Result<FetchResult> {
            anyhow::bail!("no network")
        }
    }

    /// Runs the sync loop for a minute of paused time, with the commands sent at once.
    /// Returns what the UI saw.
    async fn seen_with<F: FeedFetcher + 'static>(
        store: SqliteStore,
        fetcher: F,
        commands: Vec<SyncCommand>,
        minutes: u64,
    ) -> Vec<Seen> {
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_ui, mut rx_ui) = tmpsc::unbounded_channel();
        for command in commands {
            tx_cmd.send(command).unwrap();
        }
        let sync = run_sync(store, Arc::new(fetcher), Arc::new(NoIcons), Arc::new(FakeApi::default()), rx_cmd, tx_ui);
        let stop = async move {
            tokio::time::sleep(Duration::from_mins(minutes)).await;
            drop(tx_cmd);
        };
        tokio::join!(sync, stop);

        let mut seen = Vec::new();
        while let Ok(update) = rx_ui.try_recv() {
            seen.push(seen_of(&update));
        }
        seen
    }

    fn store_with_feeds(feeds: usize) -> SqliteStore {
        let store = SqliteStore::open_in_memory().unwrap();
        for i in 0..feeds {
            store.insert_feed(&format!("https://{i}.example/feed"), None).unwrap();
        }
        store
    }

    /// The runs, each as the number of other updates between its two events.
    /// An icon update is not counted.
    /// It fails when the events do not form whole pairs that never nest.
    fn runs(seen: &[Seen]) -> Vec<usize> {
        let mut runs = Vec::new();
        let mut open: Option<usize> = None;
        for event in seen {
            match (event, &mut open) {
                (Seen::Icon, _) => {}
                (Seen::Started, None) => open = Some(0),
                (Seen::Other, Some(n)) => *n += 1,
                (Seen::Done, Some(n)) => {
                    runs.push(*n);
                    open = None;
                }
                _ => panic!("events out of order: {seen:?}"),
            }
        }
        assert_eq!(open, None, "a run was left open: {seen:?}");
        runs
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_refresh_is_one_run() {
        let seen = seen_with(store_with_feeds(1), CountingFetcher::default(), vec![], 1).await;
        assert_eq!(seen.first(), Some(&Seen::Started));
        assert_eq!(seen.last(), Some(&Seen::Done));
        assert_eq!(runs(&seen).len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_timed_refresh_is_one_more_run() {
        let seen = seen_with(store_with_feeds(1), CountingFetcher::default(), vec![], 16).await;
        assert_eq!(runs(&seen).len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_all_is_one_more_run() {
        let commands = vec![SyncCommand::RefreshAll];
        let seen = seen_with(store_with_feeds(2), CountingFetcher::default(), commands, 1).await;
        assert_eq!(runs(&seen).len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_feed_is_one_more_run() {
        let store = store_with_feeds(2);
        let id = store.get_feeds().unwrap()[0].id;
        let commands = vec![SyncCommand::RefreshFeed(id)];
        let seen = seen_with(store, CountingFetcher::default(), commands, 1).await;
        assert_eq!(runs(&seen).len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn add_feed_is_one_more_run() {
        let commands = vec![SyncCommand::AddFeed("https://0.example/feed".into())];
        let seen = seen_with(store_with_feeds(1), CountingFetcher::default(), commands, 1).await;
        assert_eq!(runs(&seen).len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn add_feed_fetches_a_url_with_white_space_around_it() {
        for typed in ["https://new.example/feed ", " https://new.example/feed", "\thttps://new.example/feed\r\n"] {
            let store = SqliteStore::open_in_memory().unwrap();
            add_feed(typed, None, &store).unwrap();
            let commands = vec![SyncCommand::AddFeed(typed.into())];
            let seen = seen_with(store, CountingFetcher::default(), commands, 1).await;
            assert_eq!(runs(&seen), [2, 2], "{typed:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn every_run_is_a_pair_in_a_row_of_commands() {
        let store = store_with_feeds(1);
        let id = store.get_feeds().unwrap()[0].id;
        let commands = vec![
            SyncCommand::RefreshAll,
            SyncCommand::RefreshFeed(id),
            SyncCommand::AddFeed("https://0.example/feed".into()),
            SyncCommand::RefreshAll,
        ];
        let seen = seen_with(store, CountingFetcher::default(), commands, 1).await;
        assert_eq!(runs(&seen).len(), 5);
    }

    #[tokio::test(start_paused = true)]
    async fn a_run_with_no_feeds_sends_only_the_pair() {
        let commands = vec![SyncCommand::RefreshAll];
        let seen = seen_with(store_with_feeds(0), CountingFetcher::default(), commands, 1).await;
        assert_eq!(seen, [Seen::Started, Seen::Done, Seen::Started, Seen::Done]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_unknown_feed_id_or_url_sends_only_the_pair() {
        let commands = vec![
            SyncCommand::RefreshFeed(9999),
            SyncCommand::AddFeed("https://nobody.example/feed".into()),
        ];
        let seen = seen_with(store_with_feeds(0), CountingFetcher::default(), commands, 1).await;
        assert_eq!(seen.len(), 6);
        assert_eq!(runs(&seen), [0, 0, 0]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_get_feeds_sends_only_the_pair() {
        let db = TempDb(std::env::temp_dir().join(format!(
            "r2s2-sync-test-failed-get-feeds-{}.db",
            std::process::id()
        )));
        let path = &db.0;
        let store = SqliteStore::open(path).unwrap();
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE feeds;")
            .unwrap();
        assert!(store.get_feeds().is_err());

        let commands = vec![SyncCommand::RefreshAll, SyncCommand::RefreshFeed(1)];
        let seen = seen_with(store, CountingFetcher::default(), commands, 1).await;

        assert_eq!(runs(&seen), [0, 0, 0]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_fetch_still_ends_the_run() {
        let seen = seen_with(store_with_feeds(2), FailingFetcher, vec![], 1).await;
        assert_eq!(runs(&seen), [2]);
    }

    // ── Saving a fetch ────────────────────────────────────────────────────────

    /// What the feed row holds: title, site URL, ETag, Last-Modified, last fetch time.
    type Row = (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>);

    fn feed_row(path: &std::path::Path, id: i64) -> Row {
        rusqlite::Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT title, site_url, etag, last_modified, last_fetched_at FROM feeds WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap()
    }

    fn article(guid: &str) -> Article {
        Article {
            id: 0,
            feed_id: 0,
            guid: guid.into(),
            title: Some(guid.into()),
            link: None,
            body: None,
            published_at: None,
            is_read: false,
            is_starred: false,
        }
    }

    fn answer(guids: &[&str]) -> anyhow::Result<FetchResult> {
        let parsed = ParsedFeed {
            articles: guids.iter().map(|g| article(g)).collect(),
            title: Some("New title".into()),
            site_url: Some("https://new.example/".into()),
            links: Vec::new(),
            image_urls: vec!["/logo.png".into()],
        };
        Ok(FetchResult::Feed {
            parsed,
            etag: Some("new-etag".into()),
            last_modified: Some("new-modified".into()),
        })
    }

    /// A database file with one feed that has old validators.
    fn stored_feed(name: &str) -> (TempDb, SqliteStore, Feed) {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-sync-test-{name}-{}.db", std::process::id())));
        let store = SqliteStore::open(&db.0).unwrap();
        let id = store.insert_feed("https://0.example/feed", None).unwrap();
        store
            .update_feed_meta(
                id,
                FeedMetaUpdate {
                    title: Some("Old title".into()),
                    site_url: Some("https://old.example/".into()),
                    etag: Some("old-etag".into()),
                    last_modified: Some("old-modified".into()),
                    last_fetched_at: Some("2020-01-01T00:00:00+00:00".into()),
                },
            )
            .unwrap();
        let feed = store.get_feeds().unwrap().remove(0);
        (db, store, feed)
    }

    fn fail_article_inserts(path: &std::path::Path) {
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER no_articles BEFORE INSERT ON articles
                 BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
            )
            .unwrap();
    }

    fn drain(rx: &mut tmpsc::UnboundedReceiver<UiUpdate>) -> Vec<UiUpdate> {
        let mut out = Vec::new();
        while let Ok(u) = rx.try_recv() {
            out.push(u);
        }
        out
    }

    #[test]
    fn missing_feed_message_hides_the_user_info() {
        let message = missing_feed_message("https://u:secret@example.com/feed.xml");
        assert!(message.contains("example.com/feed.xml"), "{message}");
        assert!(!message.contains("secret"), "{message}");
    }

    #[test]
    fn a_failed_save_stores_nothing_and_only_sends_sync_error() {
        let (db, store, feed) = stored_feed("failed-save");
        let before = feed_row(&db.0, feed.id);
        fail_article_inserts(&db.0);
        let (tx, mut rx) = tmpsc::unbounded_channel();

        apply_fetch(&feed, answer(&["a"]), &store, &tx);

        assert_eq!(feed_row(&db.0, feed.id), before);
        assert!(store.get_articles_for_feed(feed.id).unwrap().is_empty());
        let updates = drain(&mut rx);
        assert!(matches!(
            updates.as_slice(),
            [UiUpdate::SyncError { feed_id, message }] if *feed_id == feed.id && message.contains("upsert")
        ));
    }

    #[test]
    fn the_fetch_after_a_failed_save_sends_the_old_validators_and_stores_the_articles() {
        let (db, store, feed) = stored_feed("retry");
        fail_article_inserts(&db.0);
        let (tx, _rx) = tmpsc::unbounded_channel();
        apply_fetch(&feed, answer(&["a"]), &store, &tx);
        rusqlite::Connection::open(&db.0).unwrap().execute_batch("DROP TRIGGER no_articles;").unwrap();

        let stored = store.get_feeds().unwrap().remove(0);
        assert_eq!(stored.etag.as_deref(), Some("old-etag"));
        assert_eq!(stored.last_modified.as_deref(), Some("old-modified"));

        apply_fetch(&stored, answer(&["a"]), &store, &tx);

        assert_eq!(store.get_articles_for_feed(feed.id).unwrap().len(), 1);
        let row = feed_row(&db.0, feed.id);
        assert_eq!(row.2.as_deref(), Some("new-etag"));
        assert_eq!(row.3.as_deref(), Some("new-modified"));
    }

    #[test]
    fn a_good_save_stores_all_and_sends_the_updates() {
        let (db, store, feed) = stored_feed("good-save");
        let (tx, mut rx) = tmpsc::unbounded_channel();

        apply_fetch(&feed, answer(&["a", "b"]), &store, &tx);

        let row = feed_row(&db.0, feed.id);
        assert_eq!(row.0.as_deref(), Some("New title"));
        assert_eq!(row.1.as_deref(), Some("https://new.example/"));
        assert_eq!(row.2.as_deref(), Some("new-etag"));
        assert_eq!(row.3.as_deref(), Some("new-modified"));
        assert_ne!(row.4.as_deref(), Some("2020-01-01T00:00:00+00:00"));
        let updates = drain(&mut rx);
        assert!(matches!(
            updates.as_slice(),
            [
                UiUpdate::FeedMetaUpdated { .. },
                UiUpdate::ArticlesAdded { articles, .. },
                UiUpdate::UnreadCountChanged { unread: 2, .. },
            ] if articles.len() == 2
        ));
    }

    #[test]
    fn a_200_with_no_articles_stores_the_new_values() {
        let (db, store, feed) = stored_feed("no-articles");
        fail_article_inserts(&db.0);
        let (tx, mut rx) = tmpsc::unbounded_channel();

        apply_fetch(&feed, answer(&[]), &store, &tx);

        let row = feed_row(&db.0, feed.id);
        assert_eq!(row.0.as_deref(), Some("New title"));
        assert_eq!(row.2.as_deref(), Some("new-etag"));
        assert_eq!(row.3.as_deref(), Some("new-modified"));
        let updates = drain(&mut rx);
        assert!(matches!(
            updates.as_slice(),
            [UiUpdate::FeedMetaUpdated { .. }, UiUpdate::UnreadCountChanged { unread: 0, .. }]
        ));
    }

    #[test]
    fn a_200_with_no_usable_link_keeps_the_stored_site_url() {
        let (db, store, feed) = stored_feed("no-link");
        let (tx, _rx) = tmpsc::unbounded_channel();
        let Ok(FetchResult::Feed { mut parsed, etag, last_modified }) = answer(&["a"]) else { panic!() };
        parsed.site_url = None;

        apply_fetch(&feed, Ok(FetchResult::Feed { parsed, etag, last_modified }), &store, &tx);

        let row = feed_row(&db.0, feed.id);
        assert_eq!(row.0.as_deref(), Some("New title"));
        assert_eq!(row.1.as_deref(), Some("https://old.example/"));
    }

    #[test]
    fn a_304_keeps_the_stored_site_url() {
        let (db, store, feed) = stored_feed("not-modified");
        let before = feed_row(&db.0, feed.id);
        let (tx, mut rx) = tmpsc::unbounded_channel();

        apply_fetch(&feed, Ok(FetchResult::NotModified), &store, &tx);

        assert_eq!(feed_row(&db.0, feed.id), before);
        assert_eq!(before.1.as_deref(), Some("https://old.example/"));
        assert!(drain(&mut rx).is_empty());
    }

    // ── Icon attempts ─────────────────────────────────────────────────────────

    #[derive(Default, Clone, Copy)]
    enum IconMode {
        #[default]
        Found,
        Missing,
        Panic,
    }

    /// A fake icon fetcher.
    /// It records the requests, and takes `delay` per attempt, or the time that `delays` names for the feed URL.
    #[derive(Default)]
    struct FakeIcons {
        mode: IconMode,
        delay: Duration,
        delays: HashMap<String, Duration>,
        requests: Mutex<Vec<IconRequest>>,
        running: AtomicUsize,
        most_running: AtomicUsize,
    }

    /// Counts an attempt as running while it lives, also when the attempt is cut off.
    struct Running<'a>(&'a AtomicUsize);

    impl Drop for Running<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl FakeIcons {
        fn new(mode: IconMode, delay_secs: u64) -> Self {
            Self { mode, delay: Duration::from_secs(delay_secs), ..Self::default() }
        }

        fn delay_for(mut self, feed_url: &str, secs: u64) -> Self {
            self.delays.insert(feed_url.into(), Duration::from_secs(secs));
            self
        }

        fn urls(&self) -> Vec<String> {
            self.requests.lock().unwrap().iter().map(|r| r.feed_url.clone()).collect()
        }
    }

    impl IconFetcher for FakeIcons {
        async fn fetch_icon(&self, request: IconRequest) -> Result<Vec<u8>, IconError> {
            let delay = self.delays.get(&request.feed_url).copied().unwrap_or(self.delay);
            let png = format!("png:{}", request.feed_url).into_bytes();
            self.requests.lock().unwrap().push(request);
            let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_running.fetch_max(now, Ordering::SeqCst);
            let _running = Running(&self.running);
            tokio::time::sleep(delay).await;
            match self.mode {
                IconMode::Found => Ok(png),
                IconMode::Missing => Err(IconError::Status(404)),
                IconMode::Panic => panic!("the icon fetcher panics"),
            }
        }
    }

    #[derive(Default, Clone, Copy)]
    enum Answer {
        #[default]
        NotModified,
        Fresh,
        Fail,
    }

    /// A fake feed fetcher.
    /// The nth call for a URL takes the nth time of `delays` for that URL, and the last time repeats.
    #[derive(Default)]
    struct Feeds {
        answer: Answer,
        delays: HashMap<String, Vec<Duration>>,
        calls: Mutex<HashMap<String, usize>>,
    }

    impl Feeds {
        fn new(answer: Answer) -> Self {
            Self { answer, ..Self::default() }
        }

        fn delays(mut self, url: &str, secs: &[u64]) -> Self {
            self.delays.insert(url.into(), secs.iter().map(|s| Duration::from_secs(*s)).collect());
            self
        }
    }

    impl FeedFetcher for Feeds {
        async fn fetch(&self, url: &str, _: Option<&str>, _: Option<&str>) -> anyhow::Result<FetchResult> {
            let call = {
                let mut calls = self.calls.lock().unwrap();
                let call = calls.entry(url.to_string()).or_insert(0);
                *call += 1;
                *call - 1
            };
            if let Some(delays) = self.delays.get(url) {
                tokio::time::sleep(delays[call.min(delays.len() - 1)]).await;
            }
            match self.answer {
                Answer::NotModified => Ok(FetchResult::NotModified),
                Answer::Fresh => answer(&["a"]),
                Answer::Fail => anyhow::bail!("no network"),
            }
        }
    }

    enum Step {
        Command(SyncCommand),
        /// Something that happens to the database while the loop runs.
        Do(Box<dyn FnOnce()>),
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Runs the loop with each step at its time, and stops it after `run_for`.
    /// Returns each update with the time that it came.
    async fn play<F: FeedFetcher + 'static, I: IconFetcher>(
        store: SqliteStore,
        feeds: F,
        icons: Arc<I>,
        script: Vec<(Duration, Step)>,
        run_for: Duration,
    ) -> Vec<(Duration, UiUpdate)> {
        play_synced(store, feeds, icons, Arc::new(FakeApi::default()), script, run_for).await
    }

    /// `play` with a FreshRSS server.
    async fn play_synced<F: FeedFetcher + 'static, I: IconFetcher>(
        store: SqliteStore,
        feeds: F,
        icons: Arc<I>,
        api: Arc<FakeApi>,
        script: Vec<(Duration, Step)>,
        run_for: Duration,
    ) -> Vec<(Duration, UiUpdate)> {
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_ui, mut rx_ui) = tmpsc::unbounded_channel();
        let start = tokio::time::Instant::now();
        let sync = run_sync(store, Arc::new(feeds), icons, api, rx_cmd, tx_ui);
        let driver = async move {
            for (at, step) in script {
                tokio::time::sleep_until(start + at).await;
                match step {
                    Step::Command(command) => tx_cmd.send(command).unwrap(),
                    Step::Do(action) => action(),
                }
            }
            tokio::time::sleep_until(start + run_for).await;
            drop(tx_cmd);
        };
        let collect = async {
            let mut out = Vec::new();
            while let Some(update) = rx_ui.recv().await {
                out.push((start.elapsed(), update));
            }
            out
        };
        let (_, _, out) = tokio::join!(sync, driver, collect);
        out
    }

    fn kinds(events: &[(Duration, UiUpdate)]) -> Vec<Seen> {
        events.iter().map(|(_, update)| seen_of(update)).collect()
    }

    fn icon_updates(events: &[(Duration, UiUpdate)]) -> Vec<(i64, Vec<u8>)> {
        events
            .iter()
            .filter_map(|(_, update)| match update {
                UiUpdate::FeedIconUpdated { feed_id, png } => Some((*feed_id, png.clone())),
                _ => None,
            })
            .collect()
    }

    /// A database file with `count` feeds, and the id and URL of each.
    fn icon_db(name: &str, count: usize) -> (TempDb, SqliteStore, Vec<(i64, String)>) {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-sync-icons-{name}-{}.db", std::process::id())));
        let store = SqliteStore::open(&db.0).unwrap();
        let feeds = (0..count)
            .map(|i| {
                let url = format!("https://{i}.example/feed");
                (store.insert_feed(&url, None).unwrap(), url)
            })
            .collect();
        (db, store, feeds)
    }

    fn sql(path: &Path, statement: &str) {
        rusqlite::Connection::open(path).unwrap().execute_batch(statement).unwrap();
    }

    fn ago(days: i64) -> String {
        (Utc::now() - TimeDelta::days(days)).to_rfc3339()
    }

    fn seed_attempt(path: &Path, id: i64, time: &str) {
        sql(path, &format!("UPDATE feeds SET icon_attempted_at = '{time}' WHERE id = {id}"));
    }

    /// The stored icon and attempt time of a feed.
    fn icon_row(path: &Path, id: i64) -> (Option<Vec<u8>>, Option<String>) {
        rusqlite::Connection::open(path)
            .unwrap()
            .query_row("SELECT icon, icon_attempted_at FROM feeds WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    }

    fn command(command: SyncCommand) -> Step {
        Step::Command(command)
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_runs_for_a_feed_with_no_time_and_for_one_8_days_old_but_not_for_one_6_days_old() {
        let (db, store, feeds) = icon_db("due", 3);
        seed_attempt(&db.0, feeds[1].0, &ago(6));
        seed_attempt(&db.0, feeds[2].0, &ago(8));
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::default(), icons.clone(), vec![], secs(60)).await;

        let mut urls = icons.urls();
        urls.sort();
        assert_eq!(urls, [feeds[0].1.clone(), feeds[2].1.clone()]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_time_in_the_future_counts_as_due() {
        let (db, store, feeds) = icon_db("future", 1);
        seed_attempt(&db.0, feeds[0].0, &(Utc::now() + TimeDelta::days(30)).to_rfc3339());
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::default(), icons.clone(), vec![], secs(60)).await;

        assert_eq!(icons.urls(), [feeds[0].1.clone()]);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_feed_runs_the_attempt_at_once_though_the_time_is_a_day_old() {
        let (db, store, feeds) = icon_db("force", 1);
        seed_attempt(&db.0, feeds[0].0, &ago(1));
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(5), command(SyncCommand::RefreshFeed(feeds[0].0)))];

        play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls(), [feeds[0].1.clone()]);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_all_the_first_refresh_and_the_timed_refresh_keep_the_7_day_wait() {
        let (db, store, feeds) = icon_db("wait", 1);
        seed_attempt(&db.0, feeds[0].0, &ago(1));
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(5), command(SyncCommand::RefreshAll))];

        // The first refresh runs at 0, the command at 5 s, and the timed refresh at 15 minutes.
        play(store, Feeds::default(), icons.clone(), script, Duration::from_mins(16)).await;

        assert!(icons.urls().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_feed_that_was_added_gets_its_attempt_at_its_first_sync() {
        let (db, store, _) = icon_db("added", 0);
        let path = db.0.clone();
        let script = vec![
            (secs(5), Step::Do(Box::new(move || sql(&path, "INSERT INTO feeds (url) VALUES ('https://new.example/feed')")))),
            (secs(5), command(SyncCommand::AddFeed("https://new.example/feed".into()))),
        ];
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls(), ["https://new.example/feed"]);
    }

    #[tokio::test(start_paused = true)]
    async fn add_feed_keeps_the_7_day_wait() {
        let (db, store, feeds) = icon_db("add-wait", 1);
        seed_attempt(&db.0, feeds[0].0, &ago(1));
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(5), command(SyncCommand::AddFeed(feeds[0].1.clone())))];

        play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert!(icons.urls().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn the_request_holds_the_feed_url_and_the_site_link_after_a_200() {
        let (_db, store, feeds) = icon_db("request", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::new(Answer::Fresh), icons.clone(), vec![], secs(60)).await;

        let requests = icons.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].feed_url, feeds[0].1);
        assert_eq!(requests[0].site_url.as_deref(), Some("https://new.example/"));
        assert_eq!(requests[0].feed_images, ["/logo.png"]);
    }

    #[test]
    fn after_a_200_the_request_holds_the_new_link_else_the_kept_one() {
        let (_db, store, feed) = stored_feed("request-200");
        let (tx, _rx) = tmpsc::unbounded_channel();

        let request = apply_fetch(&feed, answer(&["a"]), &store, &tx).unwrap();
        assert_eq!(request.feed_url, "https://0.example/feed");
        assert_eq!(request.site_url.as_deref(), Some("https://new.example/"));
        assert_eq!(request.feed_images, ["/logo.png"]);

        let Ok(FetchResult::Feed { mut parsed, etag, last_modified }) = answer(&["a"]) else { panic!() };
        parsed.site_url = None;
        let request = apply_fetch(&feed, Ok(FetchResult::Feed { parsed, etag, last_modified }), &store, &tx).unwrap();
        assert_eq!(request.site_url.as_deref(), Some("https://old.example/"));
    }

    #[test]
    fn after_a_304_the_request_holds_the_stored_link_or_none() {
        let (_db, store, mut feed) = stored_feed("request-304");
        let (tx, _rx) = tmpsc::unbounded_channel();

        let request = apply_fetch(&feed, Ok(FetchResult::NotModified), &store, &tx).unwrap();
        assert_eq!(request.site_url.as_deref(), Some("https://old.example/"));
        assert!(request.feed_images.is_empty());

        feed.site_url = None;
        let request = apply_fetch(&feed, Ok(FetchResult::NotModified), &store, &tx).unwrap();
        assert_eq!(request.site_url, None);
    }

    #[test]
    fn a_stored_link_that_is_relative_empty_or_not_http_counts_as_none() {
        let (_db, store, mut feed) = stored_feed("request-unusable");
        let (tx, _rx) = tmpsc::unbounded_channel();
        for link in ["/about", "", "mailto:a@b.example", "javascript:void(0)", "ftp://a.example/"] {
            feed.site_url = Some(link.into());
            let request = apply_fetch(&feed, Ok(FetchResult::NotModified), &store, &tx).unwrap();
            assert_eq!(request.site_url, None, "{link:?}");
        }
        feed.site_url = Some("http://a.example/".into());
        let request = apply_fetch(&feed, Ok(FetchResult::NotModified), &store, &tx).unwrap();
        assert_eq!(request.site_url.as_deref(), Some("http://a.example/"));
    }

    #[test]
    fn a_failed_fetch_and_a_failed_save_give_no_request() {
        let (db, store, feed) = stored_feed("request-failed");
        let (tx, _rx) = tmpsc::unbounded_channel();
        assert!(apply_fetch(&feed, Err(anyhow::anyhow!("no network")), &store, &tx).is_none());

        fail_article_inserts(&db.0);
        assert!(apply_fetch(&feed, answer(&["a"]), &store, &tx).is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_article_fetch_starts_no_attempt_and_stores_no_time_also_for_refresh_feed() {
        let (db, store, feeds) = icon_db("fetch-failed", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(5), command(SyncCommand::RefreshFeed(feeds[0].0)))];

        play(store, Feeds::new(Answer::Fail), icons.clone(), script, secs(60)).await;

        assert!(icons.urls().is_empty());
        assert_eq!(icon_row(&db.0, feeds[0].0), (None, None));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_save_starts_no_attempt_and_stores_no_time() {
        let (db, store, feeds) = icon_db("save-failed", 1);
        fail_article_inserts(&db.0);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(5), command(SyncCommand::RefreshFeed(feeds[0].0)))];

        play(store, Feeds::new(Answer::Fresh), icons.clone(), script, secs(60)).await;

        assert!(icons.urls().is_empty());
        assert_eq!(icon_row(&db.0, feeds[0].0), (None, None));
    }

    #[tokio::test(start_paused = true)]
    async fn a_success_stores_the_png_and_the_time_and_sends_the_update() {
        let (db, store, feeds) = icon_db("success", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        let events = play(store, Feeds::default(), icons, vec![], secs(60)).await;

        let (png, time) = icon_row(&db.0, feeds[0].0);
        assert_eq!(png.as_deref(), Some(format!("png:{}", feeds[0].1).as_bytes()));
        assert!(time.is_some());
        assert_eq!(icon_updates(&events), [(feeds[0].0, format!("png:{}", feeds[0].1).into_bytes())]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_stores_only_the_time_keeps_the_old_icon_and_sends_nothing() {
        let (db, store, feeds) = icon_db("failure", 1);
        sql(&db.0, &format!("UPDATE feeds SET icon = x'0102' WHERE id = {}", feeds[0].0));
        let icons = Arc::new(FakeIcons::new(IconMode::Missing, 1));

        let events = play(store, Feeds::default(), icons.clone(), vec![], secs(60)).await;

        let (png, time) = icon_row(&db.0, feeds[0].0);
        assert_eq!(png, Some(vec![1, 2]));
        assert!(time.is_some());
        assert_eq!(icons.urls().len(), 1);
        assert!(icon_updates(&events).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_one_attempt_runs_for_a_feed_and_refresh_feed_during_it_makes_one_fetch() {
        let (_db, store, feeds) = icon_db("one", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 10));
        let id = feeds[0].0;
        let script = vec![
            (secs(2), command(SyncCommand::RefreshFeed(id))),
            (secs(3), command(SyncCommand::RefreshFeed(id))),
        ];

        let events = play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls().len(), 1);
        assert_eq!(icon_updates(&events).len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_4_attempts_run_at_once_over_10_feeds() {
        let (_db, store, _) = icon_db("four", 10);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 5));

        let events = play(store, Feeds::default(), icons.clone(), vec![], secs(120)).await;

        assert_eq!(icons.urls().len(), 10);
        assert_eq!(icons.most_running.load(Ordering::SeqCst), 4);
        assert_eq!(icon_updates(&events).len(), 10);
    }

    #[tokio::test(start_paused = true)]
    async fn the_60_seconds_start_at_the_slot_and_not_at_the_schedule() {
        let (_db, store, _) = icon_db("slot", 5);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 50));

        let events = play(store, Feeds::default(), icons, vec![], secs(300)).await;

        // The fifth attempt waits 50 s for a slot, then runs 50 s.
        assert_eq!(icon_updates(&events).len(), 5);
    }

    #[tokio::test(start_paused = true)]
    async fn a_run_whose_list_predates_a_settled_attempt_does_not_start_it_again() {
        let (_db, store, feeds) = icon_db("stale", 1);
        let url = feeds[0].1.clone();
        // The first fetch takes 1 s, and the fetch of the second run 20 s.
        let feed_fetcher = Feeds::default().delays(&url, &[1, 20]);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 10));
        let script = vec![(secs(2), command(SyncCommand::RefreshAll))];

        // The attempt of the first run settles at 11 s, inside the second run.
        play(store, feed_fetcher, icons.clone(), script, secs(120)).await;

        assert_eq!(icons.urls(), [url]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_over_60_seconds_counts_as_failed_and_the_retry_waits_7_days() {
        let (db, store, feeds) = icon_db("cut", 1);
        sql(&db.0, &format!("UPDATE feeds SET icon = x'0102' WHERE id = {}", feeds[0].0));
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 70));
        let script = vec![(secs(300), command(SyncCommand::RefreshAll))];

        let events = play(store, Feeds::default(), icons.clone(), script, secs(360)).await;

        let (png, time) = icon_row(&db.0, feeds[0].0);
        assert_eq!(png, Some(vec![1, 2]));
        assert!(time.is_some());
        assert!(icon_updates(&events).is_empty());
        assert_eq!(icons.urls().len(), 1);
        assert_eq!(icons.running.load(Ordering::SeqCst), 0, "the request was dropped");
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_of_50_seconds_does_not_delay_the_article_sync() {
        let (_db, store, _) = icon_db("fifty", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 50));
        let script = vec![(secs(1), command(SyncCommand::RefreshAll))];

        let events = play(store, Feeds::default(), icons, script, secs(120)).await;

        let seen = kinds(&events);
        assert_eq!(runs(&seen).len(), 2);
        let done_times: Vec<_> =
            events.iter().filter(|(_, u)| matches!(u, UiUpdate::SyncDone)).map(|(t, _)| *t).collect();
        assert!(done_times.iter().all(|t| *t < secs(5)), "{done_times:?}");
        assert_eq!(icon_updates(&events).len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn an_icon_reaches_the_ui_before_sync_done_while_a_slow_article_fetch_runs() {
        let (_db, store, feeds) = icon_db("before-done-all", 2);
        let (slow, quick) = (feeds[0].1.clone(), feeds[1].1.clone());
        let feed_fetcher = Feeds::default().delays(&slow, &[100]);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        let events = play(store, feed_fetcher, icons, vec![], secs(300)).await;

        let seen = kinds(&events);
        assert_eq!(seen[..3], [Seen::Started, Seen::Icon, Seen::Done], "{seen:?}");
        assert!(events[1].0 < secs(5));
        assert!(events[2].0 >= secs(100));
        assert_eq!(icon_updates(&events)[0].1, format!("png:{quick}").into_bytes());
        assert_eq!(runs(&seen), [0]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_icon_reaches_the_ui_before_sync_done_in_refresh_feed_too() {
        let (_db, store, feeds) = icon_db("before-done-one", 2);
        let (slow, other) = (feeds[0].1.clone(), feeds[1].1.clone());
        // The first fetch is quick, and the fetch of Refresh Feed takes 100 s.
        let feed_fetcher = Feeds::default().delays(&slow, &[0, 100]);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1).delay_for(&other, 50));
        let script = vec![(secs(10), command(SyncCommand::RefreshFeed(feeds[0].0)))];

        let events = play(store, feed_fetcher, icons, script, secs(600)).await;

        let seen = kinds(&events);
        // The first run, the icon of the slow feed, then the pair of Refresh Feed with the icon of the other feed in it.
        assert_eq!(seen[..6], [Seen::Started, Seen::Done, Seen::Icon, Seen::Started, Seen::Icon, Seen::Done], "{seen:?}");
        assert_eq!(icon_updates(&events)[1].1, format!("png:{other}").into_bytes());
        assert!(events[4].0 >= secs(50) && events[4].0 < secs(100));
        assert!(events[5].0 >= secs(110));
        assert!(runs(&seen).iter().all(|n| *n == 0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_feed_deleted_while_its_attempt_runs_gets_no_write_and_no_update() {
        let (db, store, feeds) = icon_db("deleted", 2);
        let (gone, kept) = (feeds[0].0, feeds[1].0);
        let path = db.0.clone();
        let script = vec![(secs(5), Step::Do(Box::new(move || sql(&path, &format!("DELETE FROM feeds WHERE id = {gone}")))))];
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 10));

        let events = play(store, Feeds::default(), icons, script, secs(60)).await;

        let updated: Vec<i64> = icon_updates(&events).iter().map(|(id, _)| *id).collect();
        assert_eq!(updated, [kept]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_feed_that_takes_the_id_of_a_settled_feed_gets_its_attempt() {
        let (db, store, feeds) = icon_db("reused", 1);
        let id = feeds[0].0;
        let path = db.0.clone();
        let swap = format!(
            "DELETE FROM feeds WHERE id = {id};
             INSERT INTO feeds (id, url) VALUES ({id}, 'https://reused.example/feed');"
        );
        let script = vec![
            (secs(5), Step::Do(Box::new(move || sql(&path, &swap)))),
            (secs(10), command(SyncCommand::RefreshAll)),
        ];
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls(), [feeds[0].1.clone(), "https://reused.example/feed".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_of_a_deleted_feed_does_not_block_or_change_a_new_feed_with_the_same_id() {
        let (db, store, feeds) = icon_db("reused-running", 1);
        let (id, old) = (feeds[0].0, feeds[0].1.clone());
        let new = "https://reused.example/feed".to_string();
        let path = db.0.clone();
        let swap = format!(
            "DELETE FROM feeds WHERE id = {id};
             INSERT INTO feeds (id, url) VALUES ({id}, '{new}');"
        );
        let script = vec![
            (secs(5), Step::Do(Box::new(move || sql(&path, &swap)))),
            (secs(6), command(SyncCommand::AddFeed(new.clone()))),
        ];
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1).delay_for(&old, 10));

        let events = play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls(), [old, new.clone()], "the new feed gets its own attempt");
        let (png, _) = icon_row(&db.0, id);
        assert_eq!(png, Some(format!("png:{new}").into_bytes()));
        assert_eq!(icon_updates(&events), [(id, format!("png:{new}").into_bytes())]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_settled_attempt_shields_a_stale_list_also_when_the_stored_time_is_in_the_future() {
        let (db, store, feeds) = icon_db("stale-future", 1);
        seed_attempt(&db.0, feeds[0].0, &(Utc::now() + TimeDelta::days(30)).to_rfc3339());
        let url = feeds[0].1.clone();
        let feed_fetcher = Feeds::default().delays(&url, &[1, 20]);
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 10));
        let script = vec![(secs(2), command(SyncCommand::RefreshAll))];

        play(store, feed_fetcher, icons.clone(), script, secs(120)).await;

        assert_eq!(icons.urls(), [url]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_fetcher_that_panics_ends_its_attempt_with_a_task_failure() {
        let (_db, store, _) = icon_db("panic-kind", 1);
        let feed = store.get_feeds().unwrap().remove(0);
        let mut icons = IconScheduler::new(Arc::new(FakeIcons::new(IconMode::Panic, 1)), secs(60));
        let request = IconRequest { feed_url: feed.url.clone(), site_url: None, feed_images: Vec::new() };

        icons.schedule(&feed, request, false);
        let done = icons.next_done().await;

        assert_eq!((done.png, done.error), (None, Some(IconError::Task)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_feed_that_is_added_again_with_the_same_id_and_url_gets_a_new_attempt() {
        let (db, store, feeds) = icon_db("readded", 1);
        let (id, url) = (feeds[0].0, feeds[0].1.clone());
        let path = db.0.clone();
        let swap = format!(
            "DELETE FROM feeds WHERE id = {id};
             INSERT INTO feeds (id, url) VALUES ({id}, '{url}');"
        );
        let script = vec![
            (secs(5), Step::Do(Box::new(move || sql(&path, &swap)))),
            (secs(6), command(SyncCommand::AddFeed(url.clone()))),
        ];
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));

        play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls(), [feeds[0].1.clone(), feeds[0].1.clone()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_fetcher_that_panics_frees_its_feed_and_the_time_is_stored() {
        let (db, store, feeds) = icon_db("panic", 1);
        let icons = Arc::new(FakeIcons::new(IconMode::Panic, 1));
        let script = vec![(secs(10), command(SyncCommand::RefreshFeed(feeds[0].0)))];

        let events = play(store, Feeds::default(), icons.clone(), script, secs(60)).await;

        assert_eq!(icons.urls().len(), 2, "the second schedule ran");
        assert!(icon_row(&db.0, feeds[0].0).1.is_some());
        assert!(icon_updates(&events).is_empty());
    }

    // ── The real walker ───────────────────────────────────────────────────────

    use crate::feed::icon::tests::{fast_limits, fetcher, png, Reply, TestServer};
    use crate::feed::icon::Limits;

    /// A database with one feed whose URL is on `server`, with an old icon and an old attempt time.
    fn feed_on(name: &str, server: &TestServer) -> (TempDb, SqliteStore, Feed) {
        let db = TempDb(std::env::temp_dir().join(format!("r2s2-sync-walk-{name}-{}.db", std::process::id())));
        let store = SqliteStore::open(&db.0).unwrap();
        let id = store.insert_feed(&server.url("/feed.xml"), None).unwrap();
        sql(&db.0, &format!("UPDATE feeds SET icon = x'0102', icon_attempted_at = '{}' WHERE id = {id}", ago(30)));
        let feed = store.get_feeds().unwrap().remove(0);
        (db, store, feed)
    }

    fn request_for(feed: &Feed) -> IconRequest {
        IconRequest { feed_url: feed.url.clone(), site_url: None, feed_images: Vec::new() }
    }

    fn links(count: usize) -> String {
        (0..count).map(|i| format!(r#"<link rel="icon" href="/l{i}.png">"#)).collect()
    }

    #[tokio::test]
    async fn the_attempt_bound_cuts_a_slow_home_page() {
        let server = TestServer::start(vec![("/", Reply::stall(links(2).into_bytes()))]);
        let (db, store, feed) = feed_on("slow-home", &server);
        let walker = Arc::new(fetcher(fast_limits()));
        let mut icons = IconScheduler::new(walker, Duration::from_secs(1));
        let (tx, mut rx) = tmpsc::unbounded_channel();

        let started = std::time::Instant::now();
        icons.schedule(&feed, request_for(&feed), true);
        let done = icons.next_done().await;
        icons.settle(done, &store, &tx);

        assert!(started.elapsed() < Duration::from_secs(4));
        assert_eq!(server.seen(), ["/"]);
        let (png, time) = icon_row(&db.0, feed.id);
        assert_eq!(png, Some(vec![1, 2]));
        assert!(time.is_some_and(|time| time.parse::<DateTime<Utc>>().unwrap() > Utc::now() - TimeDelta::minutes(1)));
        assert!(drain(&mut rx).is_empty());
    }

    #[tokio::test]
    async fn the_attempt_bound_cuts_slow_candidates_and_counts_as_failed() {
        let mut routes = vec![("/".to_string(), Reply::html(&links(3)))];
        routes.extend((0..3).map(|i| (format!("/l{i}.png"), Reply::stall(png(16, 16)))));
        let server = TestServer::start(routes.iter().map(|(path, reply)| (path.as_str(), reply.clone())).collect());
        let (db, store, feed) = feed_on("slow-candidates", &server);
        let mut icons = IconScheduler::new(Arc::new(fetcher(Limits { timeout: Duration::from_secs(10), ..fast_limits() })), Duration::from_secs(3));
        let (tx, mut rx) = tmpsc::unbounded_channel();

        let started = std::time::Instant::now();
        icons.schedule(&feed, request_for(&feed), true);
        let done = icons.next_done().await;
        assert_eq!((done.png.is_some(), done.error), (false, Some(IconError::Timeout)));
        icons.settle(done, &store, &tx);

        assert!(started.elapsed() < Duration::from_secs(8));
        assert_eq!(server.seen(), ["/", "/l0.png"], "the walk stopped at the bound");
        let (png, time) = icon_row(&db.0, feed.id);
        assert_eq!(png, Some(vec![1, 2]));
        assert!(time.is_some_and(|time| time.parse::<DateTime<Utc>>().unwrap() > Utc::now() - TimeDelta::minutes(1)));
        assert!(drain(&mut rx).is_empty());
    }

    #[tokio::test]
    async fn the_old_icon_stays_when_every_candidate_fails() {
        let limits = Limits { timeout: Duration::from_secs(1), ..fast_limits() };
        let server = TestServer::start(vec![
            ("/", Reply::html(&links(2))),
            ("/l0.png", Reply::stall(png(16, 16))),
            ("/l1.png", Reply::ok(b"not an image".to_vec())),
        ]);
        let (db, store, feed) = feed_on("all-fail", &server);
        let mut icons = IconScheduler::new(Arc::new(fetcher(limits)), Duration::from_secs(30));
        let (tx, mut rx) = tmpsc::unbounded_channel();

        icons.schedule(&feed, request_for(&feed), true);
        let done = icons.next_done().await;
        assert_eq!(done.error, Some(IconError::Status(404)));
        icons.settle(done, &store, &tx);

        assert_eq!(server.seen(), ["/", "/l0.png", "/l1.png", "/favicon.ico"]);
        let (png, time) = icon_row(&db.0, feed.id);
        assert_eq!(png, Some(vec![1, 2]));
        assert!(time.is_some_and(|time| time.parse::<DateTime<Utc>>().unwrap() > Utc::now() - TimeDelta::minutes(1)));
        assert!(drain(&mut rx).is_empty());
    }

    #[tokio::test]
    async fn a_found_icon_from_the_real_walker_is_stored_and_sent() {
        let server = TestServer::start(vec![("/", Reply::html(&links(1))), ("/l0.png", Reply::ok(png(16, 16)))]);
        let (db, store, feed) = feed_on("found", &server);
        let mut icons = IconScheduler::new(Arc::new(fetcher(fast_limits())), Duration::from_secs(30));
        let (tx, mut rx) = tmpsc::unbounded_channel();

        icons.schedule(&feed, request_for(&feed), true);
        let done = icons.next_done().await;
        icons.settle(done, &store, &tx);

        let (stored, _) = icon_row(&db.0, feed.id);
        let stored = stored.unwrap();
        assert_eq!(image::load_from_memory(&stored).unwrap().width(), 16);
        let updates = drain(&mut rx);
        assert!(matches!(updates.as_slice(), [UiUpdate::FeedIconUpdated { png, .. }] if *png == stored));
    }

    // ── FreshRSS ──────────────────────────────────────────────────────────

    const SERVER_A: &str = "https://a.example/feed";
    const SERVER_B: &str = "https://b.example/feed";

    /// A server with two feeds, where A has a site link and an unread article.
    fn server() -> Arc<FakeApi> {
        Arc::new(FakeApi::with(|f| {
            f.feeds = vec![server_feed(1, SERVER_A, "A", "News"), server_feed(2, SERVER_B, "B", "News")];
            f.feeds[0].site_url = "https://a.example/".into();
            f.unread = vec![1];
            f.items = vec![item(1, 1, "One")];
        }))
    }

    /// A database file with a FreshRSS account.
    fn account_db(name: &str) -> (TempDb, SqliteStore) {
        let (db, store, _) = icon_db(name, 0);
        store.add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        (db, store)
    }

    fn calls_of(api: &FakeApi, name: &str) -> usize {
        api.calls().iter().filter(|call| **call == name).count()
    }

    /// `Started`, `Synced` and `Done`, and `Other` for the rest.
    fn freshrss_events(events: &[(Duration, UiUpdate)]) -> Vec<(u64, &'static str)> {
        events
            .iter()
            .filter_map(|(at, update)| {
                let kind = match update {
                    UiUpdate::SyncStarted => "Started",
                    UiUpdate::SourceSynced => "Synced",
                    UiUpdate::SyncDone => "Done",
                    UiUpdate::FeedIconUpdated { .. } | UiUpdate::FreshRssStatus { .. } => return None,
                    _ => "Other",
                };
                Some((at.as_secs(), kind))
            })
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn a_freshrss_sync_runs_at_each_of_its_times() {
        let (db, store) = account_db("times");
        let api = server();
        // The first sync adds feed 1 with the id 1.
        let script = vec![
            (secs(100), command(SyncCommand::SyncFreshRss)),
            (secs(200), command(SyncCommand::RefreshAll)),
            (secs(300), command(SyncCommand::RefreshFeed(1))),
        ];

        let events = play_synced(store, Feeds::default(), Arc::new(NoIcons), api.clone(), script, secs(1000)).await;

        // The server changes nothing after the first sync.
        let idle = |at| [(at, "Started"), (at, "Done")];
        let first = [(0, "Started"), (0, "Synced"), (0, "Done")];
        let rest = [idle(100), idle(200), idle(300), idle(900)].concat();
        assert_eq!(freshrss_events(&events), [first.to_vec(), rest].concat());
        assert_eq!(calls_of(&api, "feeds"), 5);
        assert_eq!(SqliteStore::open(&db.0).unwrap().get_feeds().unwrap()[0].id, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_does_not_ask_again_for_an_article_that_a_sync_dropped() {
        let (_db, store) = account_db("dropped");
        let api = server();
        // No listed feed has id 9.
        api.set(|f| {
            f.unread.push(9);
            f.items.push(item(9, 9, "Nine"));
        });

        play_synced(store, Feeds::default(), Arc::new(NoIcons), api.clone(), vec![], secs(1000)).await;

        assert_eq!((calls_of(&api, "feeds"), calls_of(&api, "items")), (2, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn the_window_hears_of_the_first_sync_after_a_sign_in_and_of_each_change() {
        let (db, store, _) = icon_db("changes", 0);
        let api = server();
        let path = db.0.clone();
        let sign_in = move || {
            SqliteStore::open(&path).unwrap().add_freshrss_account("https://rss.example.com", "u", "t").unwrap();
        };
        let server_change = {
            let api = api.clone();
            move || api.set(|f| f.feeds[0].title = "New".into())
        };
        let script = vec![
            (secs(10), Step::Do(Box::new(sign_in))),
            (secs(20), command(SyncCommand::SyncFreshRss)),
            (secs(30), command(SyncCommand::SyncFreshRss)),
            (secs(40), Step::Do(Box::new(server_change))),
            (secs(50), command(SyncCommand::SyncFreshRss)),
        ];

        let events = play_synced(store, Feeds::default(), Arc::new(NoIcons), api, script, secs(60)).await;

        let synced: Vec<u64> =
            freshrss_events(&events).into_iter().filter(|(_, kind)| *kind == "Synced").map(|(at, _)| at).collect();
        assert_eq!(synced, [20, 50]);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_all_fetches_the_local_feeds_and_then_syncs() {
        let (_db, store) = account_db("order");
        store.insert_feed("https://local.example/feed", None).unwrap();
        let feeds = Feeds::new(Answer::Fresh).delays("https://local.example/feed", &[5]);

        let events = play_synced(store, feeds, Arc::new(NoIcons), server(), vec![], secs(60)).await;

        let kinds = freshrss_events(&events);
        assert_eq!((kinds.first(), &kinds[kinds.len() - 2..]), (Some(&(0, "Started")), &[(5, "Synced"), (5, "Done")][..]));
        assert_eq!(kinds.iter().filter(|(at, kind)| *at == 0 && *kind == "Synced").count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_mark_goes_out_at_the_next_sync_and_not_at_the_click() {
        let (db, store) = account_db("marks");
        let api = server();
        let (path, seen) = (db.0.clone(), api.clone());
        let mark = move || {
            let store = SqliteStore::open(&path).unwrap();
            let id = store.get_starred_articles(&[1]).unwrap()[0].id;
            store.mark_read(id).unwrap();
        };
        let check = move || assert_eq!(seen.edits(), []);
        let script = vec![(secs(10), Step::Do(Box::new(mark))), (secs(890), Step::Do(Box::new(check)))];

        play_synced(store, Feeds::default(), Arc::new(NoIcons), api.clone(), script, secs(1000)).await;

        assert_eq!(api.edits(), [(Mark::Read(true), vec![1])]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_icons_of_freshrss_feeds_come_from_their_sites() {
        let (db, store) = account_db("icons");
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        let script = vec![(secs(30), command(SyncCommand::RefreshAll)), (secs(60), command(SyncCommand::RefreshFeed(2)))];

        play_synced(store, Feeds::default(), icons.clone(), server(), script, secs(100)).await;

        // One attempt for each feed, and one more for the refreshed one.
        assert_eq!(icons.urls(), [SERVER_A, SERVER_B, SERVER_B]);
        let requests = icons.requests.lock().unwrap();
        assert_eq!(requests[0].site_url.as_deref(), Some("https://a.example/"));
        assert_eq!(requests[1].site_url, None);
        assert!(requests.iter().all(|r| r.feed_images.is_empty()));
        assert!(icon_row(&db.0, 1).1.is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_freshrss_sync_reports_no_change_and_starts_no_icon() {
        let (db, store) = account_db("failed");
        let api = server();
        let icons = Arc::new(FakeIcons::new(IconMode::Found, 1));
        // The feeds come from an earlier sync, with no attempt time.
        sync(&store, &*api, &mut Dropped::default(), Utc::now()).await.unwrap();
        api.set(|f| f.fail = Some(("unread", FreshRssError::Unreachable)));

        let events = play_synced(store, Feeds::default(), icons.clone(), api, vec![], secs(60)).await;

        assert_eq!(freshrss_events(&events), [(0, "Started"), (0, "Done")]);
        assert_eq!(icons.urls(), Vec::<String>::new());
        assert_eq!(icon_row(&db.0, 1), (None, None));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_store_write_sends_no_status() {
        let (db, store) = account_db("status-store");
        sql(&db.0, "CREATE TRIGGER no_articles BEFORE INSERT ON articles BEGIN SELECT RAISE(ABORT, 'disk full'); END;");

        let events = play_synced(store, Feeds::default(), Arc::new(NoIcons), server(), vec![], secs(10)).await;

        assert!(events.iter().any(|(_, update)| matches!(update, UiUpdate::SyncDone)));
        assert!(!events.iter().any(|(_, update)| matches!(update, UiUpdate::FreshRssStatus { .. })));
    }

    #[tokio::test(start_paused = true)]
    async fn a_local_feed_that_cannot_move_yet_still_fetches() {
        let (db, store) = account_db("no-move");
        // Server feed B has no article.
        let local = store.insert_feed(SERVER_B, None).unwrap();
        let feeds = Feeds::new(Answer::Fresh);

        play_synced(store, feeds, Arc::new(NoIcons), server(), vec![], secs(1000)).await;

        let store = SqliteStore::open(&db.0).unwrap();
        assert_eq!(store.get_local_feeds().unwrap().into_iter().map(|f| f.id).collect::<Vec<_>>(), [local]);
        assert_eq!(store.get_articles_for_feed(local).unwrap().len(), 1, "the Local fetch brings its article");
    }

    #[tokio::test(start_paused = true)]
    async fn each_freshrss_sync_tells_how_it_ended() {
        let (db, store) = account_db("status");
        let source_id = store.get_freshrss_account().unwrap().unwrap().source_id;
        let api = server();
        let fail = |error: Option<FreshRssError>| {
            let api = api.clone();
            Step::Do(Box::new(move || api.set(|f| f.fail = error.map(|e| ("unread", e)))))
        };
        let script = vec![
            (secs(10), fail(Some(FreshRssError::ServerStatus(500)))),
            (secs(20), command(SyncCommand::SyncFreshRss)),
            (secs(30), fail(None)),
            (secs(40), command(SyncCommand::SyncFreshRss)),
            (secs(50), fail(Some(FreshRssError::Certificate))),
            (secs(60), command(SyncCommand::RefreshFeed(1))),
        ];

        let events = play_synced(store, Feeds::default(), Arc::new(NoIcons), api.clone(), script, secs(100)).await;

        let told: Vec<_> = events
            .iter()
            .filter_map(|(at, update)| match update {
                UiUpdate::FreshRssStatus { source_id, error } => Some((at.as_secs(), *source_id, *error)),
                _ => None,
            })
            .collect();
        assert_eq!(
            told,
            [
                (0, source_id, None),
                (20, source_id, Some(FreshRssError::ServerStatus(500))),
                (40, source_id, None),
                (60, source_id, Some(FreshRssError::Certificate)),
            ]
        );
        // It goes out inside the run, before the event that ends it.
        let at_20: Vec<_> = events
            .iter()
            .filter(|(at, _)| at.as_secs() == 20)
            .map(|(_, update)| matches!(update, UiUpdate::SyncDone))
            .collect();
        assert_eq!(at_20, [false, false, true]);
        drop(db);
    }
}

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::mpsc as tmpsc;
use tokio::task::JoinSet;

use crate::db::SqliteStore;
use crate::model::{Article, Feed};
use crate::store::{FeedFetcher, FeedMetaUpdate, FetchResult};

// ── Public types ──────────────────────────────────────────────────────────────

/// Commands the UI sends to the sync loop.
pub enum SyncCommand {
    /// A feed has just been inserted in the DB; fetch it immediately.
    AddFeed(String),
    /// Refresh a single feed by its DB id.
    RefreshFeed(i64),
    /// Refresh every feed.
    RefreshAll,
}

/// Events the sync loop sends back to the UI.
pub enum UiUpdate {
    ArticlesAdded { feed_id: i64, articles: Vec<Article> },
    FeedMetaUpdated { feed_id: i64, title: String, site_url: Option<String> },
    UnreadCountChanged { feed_id: i64, unread: i32 },
    SyncError { feed_id: i64, message: String },
    /// A fetch run starts.
    /// Each one is followed by exactly one `SyncDone`.
    SyncStarted,
    /// The fetch run that `SyncStarted` announced is over.
    SyncDone,
}

const SYNC_INTERVAL: Duration = Duration::from_mins(15);

/// The number of feeds that a refresh fetches at the same time.
const PARALLEL_FETCHES: usize = 8;

// ── Entry point ───────────────────────────────────────────────────────────────

/// Spawn the background sync loop on a dedicated OS thread.
///
/// Returns the receiver for UI updates.
/// Its `recv()` needs no tokio runtime, so a GUI event loop can await it.
///
/// The loop shuts down cleanly when `rx_cmd` is dropped (channel closed).
pub fn spawn_sync_loop<F: FeedFetcher + 'static>(
    db_path: PathBuf,
    fetcher: Arc<F>,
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

        rt.block_on(run_sync(store, fetcher, rx_cmd, tx_ui));
    });

    rx_ui
}

// ── Async core ────────────────────────────────────────────────────────────────

async fn run_sync<F: FeedFetcher + 'static>(
    store: SqliteStore,
    fetcher: Arc<F>,
    mut rx_cmd: tmpsc::UnboundedReceiver<SyncCommand>,
    tx_ui: tmpsc::UnboundedSender<UiUpdate>,
) {
    // Unlike `interval()`, the first tick doesn't fire at once,
    // so the initial sync below doesn't run twice.
    let mut interval =
        tokio::time::interval_at(tokio::time::Instant::now() + SYNC_INTERVAL, SYNC_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Kick off an initial sync immediately.
    synced(&tx_ui, refresh_all(&store, &fetcher, &tx_ui)).await;

    loop {
        tokio::select! {
            _ = interval.tick() => {
                synced(&tx_ui, refresh_all(&store, &fetcher, &tx_ui)).await;
            }
            cmd = rx_cmd.recv() => {
                match cmd {
                    Some(SyncCommand::RefreshAll) => {
                        synced(&tx_ui, refresh_all(&store, &fetcher, &tx_ui)).await;
                    }
                    Some(SyncCommand::RefreshFeed(id)) => {
                        synced(&tx_ui, async {
                            match store.get_feeds() {
                                Ok(feeds) => match feeds.into_iter().find(|f| f.id == id) {
                                    Some(feed) => refresh_feed(&feed, &store, &*fetcher, &tx_ui).await,
                                    None => log::warn!("sync: RefreshFeed: no feed found with id {id}"),
                                },
                                Err(e) => log::error!("sync: RefreshFeed: get_feeds failed: {e}"),
                            }
                        })
                        .await;
                    }
                    Some(SyncCommand::AddFeed(url)) => {
                        synced(&tx_ui, async {
                            match store.get_feeds() {
                                Ok(feeds) => {
                                    if let Some(feed) = feeds.into_iter().find(|f| f.url == url) {
                                        refresh_feed(&feed, &store, &*fetcher, &tx_ui).await;
                                    } else {
                                        log::warn!("sync: AddFeed: no feed found with url {url}");
                                    }
                                }
                                Err(e) => log::error!("sync: AddFeed: get_feeds failed: {e}"),
                            }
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

/// Fetch every feed, up to `PARALLEL_FETCHES` at the same time.
/// The results go to the store one by one, as the fetches finish.
async fn refresh_all<F: FeedFetcher + 'static>(
    store: &SqliteStore,
    fetcher: &Arc<F>,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let Ok(feeds) = store
        .get_feeds()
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
        match fetches.join_next().await {
            Some(Ok((feed, result))) => apply_fetch(&feed, result, store, tx_ui),
            Some(Err(e)) => log::error!("sync: fetch task failed: {e}"),
            None => break,
        }
    }
}

async fn refresh_feed(
    feed: &Feed,
    store: &SqliteStore,
    fetcher: &impl FeedFetcher,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let result = fetch(feed, fetcher).await;
    apply_fetch(feed, result, store, tx_ui);
}

async fn fetch(feed: &Feed, fetcher: &impl FeedFetcher) -> anyhow::Result<FetchResult> {
    log::debug!("sync: fetching feed {} ({})", feed.id, feed.url);
    fetcher.fetch(&feed.url, feed.etag.as_deref(), feed.last_modified.as_deref()).await
}

/// Store the result of a fetch, and tell the UI what changed.
fn apply_fetch(
    feed: &Feed,
    result: anyhow::Result<FetchResult>,
    store: &SqliteStore,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let feed_id = feed.id;
    match result {
        Ok(FetchResult::NotModified) => {
            log::debug!("sync: feed {feed_id} not modified");
        }
        Ok(FetchResult::Feed { mut parsed, etag, last_modified }) => {
            let now = Utc::now().to_rfc3339();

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
                return;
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
        }
        Err(e) => {
            log::warn!("sync: fetch failed for feed {feed_id}: {e}");
            send_or_log(tx_ui, UiUpdate::SyncError { feed_id, message: e.to_string() });
        }
    }
}

/// Send a UI update, logging if the receiver has been dropped.
fn send_or_log(tx: &tmpsc::UnboundedSender<UiUpdate>, update: UiUpdate) {
    if let Err(_e) = tx.send(update) {
        log::debug!("sync: UI update channel closed");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::feed::parser::ParsedFeed;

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
            let parsed = ParsedFeed { articles: Vec::new(), title: Some(url.into()), site_url: None, links: Vec::new() };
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

        let sync = run_sync(store, fetcher.clone(), rx_cmd, tx_ui);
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

    /// What the UI sees of a run: the two sync events, and any other update.
    #[derive(Debug, PartialEq)]
    enum Seen {
        Started,
        Done,
        Other,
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
        let sync = run_sync(store, Arc::new(fetcher), rx_cmd, tx_ui);
        let stop = async move {
            tokio::time::sleep(Duration::from_mins(minutes)).await;
            drop(tx_cmd);
        };
        tokio::join!(sync, stop);

        let mut seen = Vec::new();
        while let Ok(update) = rx_ui.try_recv() {
            seen.push(match update {
                UiUpdate::SyncStarted => Seen::Started,
                UiUpdate::SyncDone => Seen::Done,
                _ => Seen::Other,
            });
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
    /// It fails when the events do not form whole pairs that never nest.
    fn runs(seen: &[Seen]) -> Vec<usize> {
        let mut runs = Vec::new();
        let mut open: Option<usize> = None;
        for event in seen {
            match (event, &mut open) {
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
}

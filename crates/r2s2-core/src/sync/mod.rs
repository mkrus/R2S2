use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::mpsc as tmpsc;

use crate::db::SqliteStore;
use crate::feedly::auth::oauth_connect;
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
    /// Run the Feedly OAuth2 flow and add the resulting source.
    ConnectFeedly { client_id: String, client_secret: String },
}

/// Events the sync loop sends back to the UI.
pub enum UiUpdate {
    ArticlesAdded { feed_id: i64, articles: Vec<Article> },
    FeedMetaUpdated { feed_id: i64, title: String, site_url: Option<String> },
    UnreadCountChanged { feed_id: i64, unread: i32 },
    SyncError { feed_id: i64, message: String },
    /// A new subscription source was added; sidebar should reload.
    SourceAdded { source_id: i64 },
}

const SYNC_INTERVAL: Duration = Duration::from_mins(15);

// ── Entry point ───────────────────────────────────────────────────────────────

/// Spawn the background sync loop on a dedicated OS thread.
///
/// Returns the receiver for UI updates.
/// Its `recv()` needs no tokio runtime, so a GUI event loop can await it.
///
/// The loop shuts down cleanly when `rx_cmd` is dropped (channel closed).
pub fn spawn_sync_loop(
    db_path: PathBuf,
    fetcher: Arc<dyn FeedFetcher>,
    rx_cmd: tmpsc::UnboundedReceiver<SyncCommand>,
) -> tmpsc::UnboundedReceiver<UiUpdate> {
    let (tx_ui, rx_ui) = tmpsc::unbounded_channel::<UiUpdate>();

    std::thread::spawn(move || {
        let store = match SqliteStore::open(&db_path) {
            Ok(s) => s,
            Err(e) => {
                log::error!("sync: failed to open DB: {e}");
                return;
            }
        };

        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => { log::error!("sync: failed to build tokio runtime: {e}"); return; }
        };

        rt.block_on(run_sync(store, fetcher, rx_cmd, tx_ui));
    });

    rx_ui
}

// ── Async core ────────────────────────────────────────────────────────────────

async fn run_sync(
    store: SqliteStore,
    fetcher: Arc<dyn FeedFetcher>,
    mut rx_cmd: tmpsc::UnboundedReceiver<SyncCommand>,
    tx_ui: tmpsc::UnboundedSender<UiUpdate>,
) {
    // Unlike `interval()`, the first tick doesn't fire at once,
    // so the initial sync below doesn't run twice.
    let mut interval =
        tokio::time::interval_at(tokio::time::Instant::now() + SYNC_INTERVAL, SYNC_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Kick off an initial sync immediately.
    refresh_all(&store, &*fetcher, &tx_ui).await;

    loop {
        tokio::select! {
            _ = interval.tick() => {
                refresh_all(&store, &*fetcher, &tx_ui).await;
            }
            cmd = rx_cmd.recv() => {
                match cmd {
                    Some(SyncCommand::RefreshAll) => {
                        refresh_all(&store, &*fetcher, &tx_ui).await;
                    }
                    Some(SyncCommand::RefreshFeed(id)) => {
                        match store.get_feeds() {
                            Ok(feeds) => match feeds.into_iter().find(|f| f.id == id) {
                                Some(feed) => refresh_feed(&feed, &store, &*fetcher, &tx_ui).await,
                                None => log::warn!("sync: RefreshFeed: no feed found with id {id}"),
                            },
                            Err(e) => log::error!("sync: RefreshFeed: get_feeds failed: {e}"),
                        }
                    }
                    Some(SyncCommand::AddFeed(url)) => {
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
                    }
                    Some(SyncCommand::ConnectFeedly { client_id, client_secret }) => {
                        connect_feedly(&store, &client_id, &client_secret, &tx_ui).await;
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

async fn refresh_all(
    store: &SqliteStore,
    fetcher: &dyn FeedFetcher,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let feeds = match store.get_feeds() {
        Ok(f) => f,
        Err(e) => {
            log::error!("sync: get_feeds failed: {e}");
            return;
        }
    };
    for feed in feeds {
        refresh_feed(&feed, store, fetcher, tx_ui).await;
    }
}

async fn refresh_feed(
    feed: &Feed,
    store: &SqliteStore,
    fetcher: &dyn FeedFetcher,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    let feed_id = feed.id;
    log::debug!("sync: fetching feed {} ({})", feed.id, feed.url);

    let result = fetcher
        .fetch(&feed.url, feed.etag.as_deref(), feed.last_modified.as_deref())
        .await;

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

            if let Err(e) = store.update_feed_meta(feed_id, meta_update) {
                log::warn!("sync: update_feed_meta for feed {feed_id}: {e}");
            }

            // Notify UI if feed title/site_url was set for the first time.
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
                if let Err(e) = store.upsert_articles(&parsed.articles) {
                    log::error!("sync: upsert_articles for feed {feed_id}: {e}");
                    send_or_log(
                        tx_ui,
                        UiUpdate::SyncError { feed_id, message: e.to_string() },
                    );
                    return;
                }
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

async fn connect_feedly(
    store: &SqliteStore,
    client_id: &str,
    client_secret: &str,
    tx_ui: &tmpsc::UnboundedSender<UiUpdate>,
) {
    log::info!("sync: starting Feedly OAuth2 flow");
    match oauth_connect(client_id, client_secret).await {
        Ok((creds, name)) => {
            log::info!("sync: Feedly OAuth succeeded for '{name}'");
            match store.insert_feedly_source(&name, &creds) {
                Ok(source_id) => {
                    log::info!("sync: inserted Feedly source id={source_id}");
                    send_or_log(tx_ui, UiUpdate::SourceAdded { source_id });
                }
                Err(e) => {
                    log::error!("sync: insert_feedly_source: {e}");
                    send_or_log(tx_ui, UiUpdate::SyncError { feed_id: 0, message: e.to_string() });
                }
            }
        }
        Err(e) => {
            log::error!("sync: Feedly OAuth failed: {e}");
            send_or_log(tx_ui, UiUpdate::SyncError { feed_id: 0, message: format!("Feedly auth failed: {e}") });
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[derive(Default)]
    struct CountingFetcher {
        fetches: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl FeedFetcher for CountingFetcher {
        async fn fetch(
            &self,
            _url: &str,
            _etag: Option<&str>,
            _last_modified: Option<&str>,
        ) -> anyhow::Result<FetchResult> {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            Ok(FetchResult::NotModified)
        }
    }

    /// Runs the sync loop for `minutes` of paused tokio time, and returns the number of fetches.
    async fn fetches_after(minutes: u64) -> usize {
        let store = SqliteStore::open_in_memory().unwrap();
        store.insert_feed("https://a.example/feed", None).unwrap();
        let fetcher = Arc::new(CountingFetcher::default());
        let (tx_cmd, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_ui, _rx_ui) = tmpsc::unbounded_channel();

        let sync = run_sync(store, fetcher.clone(), rx_cmd, tx_ui);
        let stop = async move {
            tokio::time::sleep(Duration::from_mins(minutes)).await;
            drop(tx_cmd);
        };
        tokio::join!(sync, stop);
        fetcher.fetches.load(Ordering::SeqCst)
    }

    #[tokio::test(start_paused = true)]
    async fn fetches_each_feed_once_at_startup() {
        assert_eq!(fetches_after(1).await, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn fetches_again_after_the_interval() {
        assert_eq!(fetches_after(16).await, 2);
    }
}

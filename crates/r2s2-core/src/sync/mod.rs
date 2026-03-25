use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use chrono::Utc;
use tokio::sync::mpsc as tmpsc;

use crate::db::SqliteStore;
use crate::model::Article;
use crate::store::{FeedFetcher, FetchResult};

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
}

const SYNC_INTERVAL_SECS: u64 = 15 * 60;

// ── Entry point ───────────────────────────────────────────────────────────────

/// Spawn the background sync loop on a dedicated OS thread.
///
/// Returns a `Receiver<UiUpdate>` the caller polls (e.g. via a watcher thread
/// that calls `slint::invoke_from_event_loop` on each message).
///
/// The loop shuts down cleanly when `rx_cmd` is dropped (channel closed).
pub fn spawn_sync_loop(
    db_path: PathBuf,
    fetcher: Arc<dyn FeedFetcher>,
    rx_cmd: tmpsc::Receiver<SyncCommand>,
) -> mpsc::Receiver<UiUpdate> {
    let (tx_ui, rx_ui) = mpsc::channel::<UiUpdate>();

    std::thread::spawn(move || {
        let store = match SqliteStore::open(&db_path) {
            Ok(s) => s,
            Err(e) => {
                log::error!("sync: failed to open DB: {e}");
                return;
            }
        };

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime");

        rt.block_on(run_sync(store, fetcher, rx_cmd, tx_ui));
    });

    rx_ui
}

// ── Async core ────────────────────────────────────────────────────────────────

async fn run_sync(
    store: SqliteStore,
    fetcher: Arc<dyn FeedFetcher>,
    mut rx_cmd: tmpsc::Receiver<SyncCommand>,
    tx_ui: mpsc::Sender<UiUpdate>,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(SYNC_INTERVAL_SECS));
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
                        refresh_feed(id, &store, &*fetcher, &tx_ui).await;
                    }
                    Some(SyncCommand::AddFeed(url)) => {
                        if let Ok(feeds) = store.get_feeds() {
                            if let Some(feed) = feeds.into_iter().find(|f| f.url == url) {
                                refresh_feed(feed.id, &store, &*fetcher, &tx_ui).await;
                            }
                        }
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
    tx_ui: &mpsc::Sender<UiUpdate>,
) {
    let feeds = match store.get_feeds() {
        Ok(f) => f,
        Err(e) => {
            log::error!("sync: get_feeds failed: {e}");
            return;
        }
    };
    for feed in feeds {
        refresh_feed(feed.id, store, fetcher, tx_ui).await;
    }
}

async fn refresh_feed(
    feed_id: i64,
    store: &SqliteStore,
    fetcher: &dyn FeedFetcher,
    tx_ui: &mpsc::Sender<UiUpdate>,
) {
    let feeds = match store.get_feeds() {
        Ok(f) => f,
        Err(e) => {
            log::error!("sync: get_feeds for refresh failed: {e}");
            return;
        }
    };
    let feed = match feeds.into_iter().find(|f| f.id == feed_id) {
        Some(f) => f,
        None => {
            log::warn!("sync: feed {feed_id} not found");
            return;
        }
    };

    log::debug!("sync: fetching feed {} ({})", feed_id, feed.url);

    let result = fetcher
        .fetch(&feed.url, feed.etag.as_deref(), feed.last_modified.as_deref())
        .await;

    match result {
        Ok(FetchResult::NotModified) => {
            log::debug!("sync: feed {feed_id} not modified");
        }
        Ok(FetchResult::Articles { mut articles, etag, last_modified }) => {
            let now = Utc::now().to_rfc3339();

            // Stamp articles with the correct feed_id (fetcher sets it to 0).
            for a in &mut articles {
                a.feed_id = feed_id;
            }

            // Extract title/site_url from first article's feed metadata.
            // feed-rs surfaces feed-level metadata via the feed struct, but we
            // only have articles here. Title update is done via update_feed_meta.
            let _ = store.update_feed_meta(
                feed_id,
                None, // title updated separately if changed
                None,
                etag.as_deref(),
                last_modified.as_deref(),
                Some(&now),
            );

            if !articles.is_empty() {
                if let Err(e) = store.upsert_articles(&articles) {
                    log::error!("sync: upsert_articles for feed {feed_id}: {e}");
                    let _ = tx_ui.send(UiUpdate::SyncError {
                        feed_id,
                        message: e.to_string(),
                    });
                    return;
                }

                let _ = tx_ui.send(UiUpdate::ArticlesAdded {
                    feed_id,
                    articles,
                });
            }

            if let Ok(unread) = store.unread_count_for_feed(feed_id) {
                let _ = tx_ui.send(UiUpdate::UnreadCountChanged { feed_id, unread });
            }
        }
        Err(e) => {
            log::warn!("sync: fetch failed for feed {feed_id}: {e}");
            let _ = tx_ui.send(UiUpdate::SyncError {
                feed_id,
                message: e.to_string(),
            });
        }
    }
}

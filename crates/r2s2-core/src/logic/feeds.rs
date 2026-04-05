use crate::model::{Feed, Folder, FolderState, Source, SourceState, UNFILED_FOLDER_ID};
use crate::store::FeedStore;

/// Validate a URL string minimally (must have http/https scheme).
pub fn validate_feed_url(url: &str) -> anyhow::Result<String> {
    let trimmed = url.trim().to_string();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Ok(trimmed)
    } else {
        anyhow::bail!("URL must start with http:// or https://: {url}")
    }
}

/// Insert a new feed into the store and return its ID.
/// The caller is responsible for queuing a sync command afterwards.
pub fn add_feed(
    url: &str,
    folder_id: Option<i64>,
    store: &dyn FeedStore,
) -> anyhow::Result<i64> {
    let url = validate_feed_url(url)?;
    store.insert_feed(&url, folder_id)
}

/// Build the in-memory sidebar representation from raw DB rows.
///
/// Feeds without a folder_id are collected into a synthetic "Unfiled" folder
/// at the end if any exist. Folder expand state is loaded from the store.
pub fn build_folder_states(
    folders: Vec<Folder>,
    feeds: Vec<Feed>,
    store: &dyn FeedStore,
) -> anyhow::Result<Vec<FolderState>> {
    // Group feeds by folder_id without cloning.
    let mut feeds_by_folder: std::collections::HashMap<Option<i64>, Vec<Feed>> =
        feeds.into_iter().fold(std::collections::HashMap::new(), |mut map, feed| {
            map.entry(feed.folder_id).or_default().push(feed);
            map
        });

    let mut states: Vec<FolderState> = folders
        .into_iter()
        .map(|folder| {
            let expanded = store.get_folder_expanded(folder.id).unwrap_or(true);
            let folder_feeds = feeds_by_folder.remove(&Some(folder.id)).unwrap_or_default();
            FolderState {
                folder,
                feeds: folder_feeds,
                expanded,
                unread_count: 0,
            }
        })
        .collect();

    // Unfiled feeds (no folder) get a synthetic folder.
    let unfiled = feeds_by_folder.remove(&None).unwrap_or_default();
    if !unfiled.is_empty() {
        states.push(FolderState {
            folder: Folder {
                id: UNFILED_FOLDER_ID,
                source_id: 1,
                name: "Unfiled".to_string(),
                position: i32::MAX,
            },
            feeds: unfiled,
            expanded: true,
            unread_count: 0,
        });
    }

    Ok(states)
}

/// Build the full in-memory tree from raw DB rows.
pub fn build_source_states(
    sources: Vec<Source>,
    folders: Vec<Folder>,
    feeds: Vec<Feed>,
    store: &dyn FeedStore,
) -> anyhow::Result<Vec<SourceState>> {
    // Partition folders and feeds by source_id (no clones).
    let mut folders_by_source: std::collections::HashMap<i64, Vec<Folder>> =
        folders.into_iter().fold(std::collections::HashMap::new(), |mut map, f| {
            map.entry(f.source_id).or_default().push(f);
            map
        });
    let mut feeds_by_source: std::collections::HashMap<i64, Vec<Feed>> =
        feeds.into_iter().fold(std::collections::HashMap::new(), |mut map, f| {
            map.entry(f.source_id).or_default().push(f);
            map
        });

    let mut result = Vec::new();
    for source in sources {
        let src_folders = folders_by_source.remove(&source.id).unwrap_or_default();
        let src_feeds = feeds_by_source.remove(&source.id).unwrap_or_default();
        let folder_states = build_folder_states(src_folders, src_feeds, store)?;
        let total_unread: i32 = folder_states
            .iter()
            .flat_map(|fs| &fs.feeds)
            .map(|f| store.get_folder_expanded(f.id).map(|_| 0).unwrap_or(0))
            .sum();
        result.push(SourceState { source, folder_states, total_unread });
    }
    Ok(result)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_accepts_http() {
        assert!(validate_feed_url("http://example.com/rss").is_ok());
    }

    #[test]
    fn validate_accepts_https() {
        assert!(validate_feed_url("https://example.com/rss").is_ok());
    }

    #[test]
    fn validate_trims_whitespace() {
        let url = validate_feed_url("  https://example.com/rss  ").unwrap();
        assert_eq!(url, "https://example.com/rss");
    }

    #[test]
    fn validate_rejects_bare_domain() {
        let err = validate_feed_url("example.com/rss").unwrap_err();
        assert!(err.to_string().contains("http"));
    }

    #[test]
    fn validate_rejects_ftp() {
        assert!(validate_feed_url("ftp://example.com/rss").is_err());
    }

    // ── FakeStore ─────────────────────────────────────────────────────────────

    #[derive(Default)]
    struct FakeStore {
        inserted_feeds: std::sync::Mutex<Vec<(String, Option<i64>)>>,
    }

    impl FeedStore for FakeStore {
        fn get_folders(&self) -> anyhow::Result<Vec<Folder>> {
            Ok(vec![])
        }
        fn get_feeds(&self) -> anyhow::Result<Vec<Feed>> {
            Ok(vec![])
        }
        fn insert_folder(&self, _: &str) -> anyhow::Result<i64> {
            Ok(1)
        }
        fn insert_folder_in_source(&self, name: &str, _source_id: i64) -> anyhow::Result<i64> {
            self.insert_folder(name)
        }
        fn delete_folder(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn insert_feed(&self, url: &str, folder_id: Option<i64>) -> anyhow::Result<i64> {
            self.inserted_feeds.lock().unwrap().push((url.to_string(), folder_id));
            Ok(1)
        }
        fn insert_feed_in_source(&self, url: &str, folder_id: Option<i64>, _source_id: i64) -> anyhow::Result<i64> {
            self.insert_feed(url, folder_id)
        }
        fn delete_feed(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn update_feed_meta(&self, _: i64, _: crate::store::FeedMetaUpdate) -> anyhow::Result<()> {
            Ok(())
        }
        fn get_folder_expanded(&self, _: i64) -> anyhow::Result<bool> {
            Ok(true)
        }
        fn set_folder_expanded(&self, _: i64, _: bool) -> anyhow::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn add_feed_inserts_valid_url() {
        let store = FakeStore::default();
        let id = add_feed("https://example.com/rss", None, &store).unwrap();
        assert_eq!(id, 1);
        let inserted = store.inserted_feeds.lock().unwrap();
        assert_eq!(inserted[0].0, "https://example.com/rss");
    }

    #[test]
    fn add_feed_rejects_invalid_url() {
        let store = FakeStore::default();
        assert!(add_feed("not-a-url", None, &store).is_err());
    }

    #[test]
    fn build_folder_states_groups_feeds() {
        let store = FakeStore::default();
        let folders = vec![
            Folder { id: 1, source_id: 1, name: "Tech".into(), position: 0 },
        ];
        let feeds = vec![
            Feed { id: 10, source_id: 1, folder_id: Some(1), url: "https://a.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None,
                   feedly_id: None, position: 0 },
            Feed { id: 20, source_id: 1, folder_id: None, url: "https://b.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None,
                   feedly_id: None, position: 0 },
        ];
        let states = build_folder_states(folders, feeds, &store).unwrap();
        assert_eq!(states.len(), 2); // Tech + Unfiled
        assert_eq!(states[0].feeds.len(), 1);
        assert_eq!(states[0].feeds[0].id, 10);
        assert_eq!(states[1].folder.name, "Unfiled");
        assert_eq!(states[1].feeds[0].id, 20);
    }

    #[test]
    fn build_folder_states_no_unfiled_when_all_assigned() {
        let store = FakeStore::default();
        let folders = vec![Folder { id: 1, source_id: 1, name: "Tech".into(), position: 0 }];
        let feeds = vec![
            Feed { id: 10, source_id: 1, folder_id: Some(1), url: "https://a.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None,
                   feedly_id: None, position: 0 },
        ];
        let states = build_folder_states(folders, feeds, &store).unwrap();
        assert_eq!(states.len(), 1);
        assert_ne!(states[0].folder.name, "Unfiled");
    }
}

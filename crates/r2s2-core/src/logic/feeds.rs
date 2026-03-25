use crate::model::{Feed, Folder, FolderState};
use crate::store::FeedStore;

/// Validate a URL string minimally (must have http/https scheme).
pub fn validate_feed_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim().to_string();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Ok(trimmed)
    } else {
        Err(format!("URL must start with http:// or https://: {url}"))
    }
}

/// Insert a new feed into the store and return its ID.
/// The caller is responsible for queuing a sync command afterwards.
pub fn add_feed(
    url: &str,
    folder_id: Option<i64>,
    store: &dyn FeedStore,
) -> anyhow::Result<i64> {
    let url = validate_feed_url(url).map_err(|e| anyhow::anyhow!(e))?;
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
    let mut states: Vec<FolderState> = folders
        .iter()
        .map(|folder| {
            let expanded = store.get_folder_expanded(folder.id).unwrap_or(true);
            let folder_feeds: Vec<Feed> = feeds
                .iter()
                .filter(|f| f.folder_id == Some(folder.id))
                .cloned()
                .collect();
            FolderState {
                folder: folder.clone(),
                feeds: folder_feeds,
                expanded,
                unread_count: 0, // caller fills this in from unread counts
            }
        })
        .collect();

    // Unfiled feeds (no folder) get a synthetic folder so the sidebar always
    // has a flat list of FolderState items to iterate.
    let unfiled: Vec<Feed> = feeds.iter().filter(|f| f.folder_id.is_none()).cloned().collect();
    if !unfiled.is_empty() {
        states.push(FolderState {
            folder: Folder { id: -1, name: "Unfiled".to_string(), position: i32::MAX },
            feeds: unfiled,
            expanded: true,
            unread_count: 0,
        });
    }

    Ok(states)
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
        assert!(validate_feed_url("example.com/rss").is_err());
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
        fn delete_folder(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn insert_feed(&self, url: &str, folder_id: Option<i64>) -> anyhow::Result<i64> {
            self.inserted_feeds.lock().unwrap().push((url.to_string(), folder_id));
            Ok(1)
        }
        fn delete_feed(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn update_feed_meta(&self, _: i64, _: Option<&str>, _: Option<&str>, _: Option<&str>, _: Option<&str>, _: Option<&str>) -> anyhow::Result<()> {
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
            Folder { id: 1, name: "Tech".into(), position: 0 },
        ];
        let feeds = vec![
            Feed { id: 10, folder_id: Some(1), url: "https://a.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None,
                   feedly_id: None, position: 0 },
            Feed { id: 20, folder_id: None, url: "https://b.com/rss".into(),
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
        let folders = vec![Folder { id: 1, name: "Tech".into(), position: 0 }];
        let feeds = vec![
            Feed { id: 10, folder_id: Some(1), url: "https://a.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None,
                   feedly_id: None, position: 0 },
        ];
        let states = build_folder_states(folders, feeds, &store).unwrap();
        assert_eq!(states.len(), 1);
        assert_ne!(states[0].folder.name, "Unfiled");
    }
}

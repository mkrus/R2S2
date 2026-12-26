use crate::feed::parser::redacted;
use crate::model::{Feed, Folder, FolderState, Source, SourceState, UNFILED_FOLDER_ID};
use crate::store::FeedStore;

/// Validate a URL string minimally (must have http/https scheme).
pub fn validate_feed_url(url: &str) -> anyhow::Result<String> {
    let trimmed = url.trim().to_string();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Ok(trimmed)
    } else {
        anyhow::bail!("URL must start with http:// or https://: {}", redacted(url))
    }
}

/// The text of a feed URL, apart from the parts that do not tell one feed from another.
/// Those are `http` or `https`, the letter case of the scheme and host, a leading `www.`,
/// and a slash at the end of the path.
/// It works on the text, so that nothing else changes, such as percent encoding or a default port.
/// A text with no `http` or `https` scheme is its own key.
pub fn url_key(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return url.to_string();
    }
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (user_info, host) = authority.split_at(authority.rfind('@').map_or(0, |at| at + 1));
    let host = host.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let (path, query) = tail.split_at(tail.find(['?', '#']).unwrap_or(tail.len()));
    let path = path.strip_suffix('/').unwrap_or(path);
    format!("https://{user_info}{host}{path}{query}")
}

/// The entry of `stored` for the feed that the address names.
/// That is the one with the same URL text, else the first one with the same [`url_key`].
pub fn find_by_url<'a, T>(address: &str, stored: &'a [T], url: impl Fn(&T) -> &str) -> Option<&'a T> {
    stored.iter().find(|entry| url(entry) == address).or_else(|| {
        let key = url_key(address);
        stored.iter().find(|entry| url_key(url(entry)) == key)
    })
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
/// at the end if any exist.
/// It belongs to `source_id`.
/// Folder expand state is loaded from the store.
pub fn build_folder_states(
    source_id: i64,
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
            }
        })
        .collect();

    // Unfiled feeds (no folder) get a synthetic folder.
    let unfiled = feeds_by_folder.remove(&None).unwrap_or_default();
    if !unfiled.is_empty() {
        states.push(FolderState {
            folder: Folder {
                id: UNFILED_FOLDER_ID,
                source_id,
                name: "Unfiled".to_string(),
                position: i32::MAX,
            },
            feeds: unfiled,
            expanded: true,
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
        let folder_states = build_folder_states(source.id, src_folders, src_feeds, store)?;
        result.push(SourceState { source, folder_states });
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
    fn validate_error_hides_the_user_info() {
        let err = validate_feed_url("ftp://u:secret@example.com/rss").unwrap_err().to_string();
        assert!(err.contains("example.com"), "{err}");
        assert!(!err.contains("secret"), "{err}");
    }

    #[test]
    fn validate_rejects_bare_domain() {
        let err = validate_feed_url("example.com/rss").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("http"));
        assert!(message.contains("example.com/rss"), "{message}");
    }

    #[test]
    fn validate_rejects_ftp() {
        assert!(validate_feed_url("ftp://example.com/rss").is_err());
    }

    #[test]
    fn url_key_ignores_the_scheme_www_a_last_slash_and_the_case_of_scheme_and_host() {
        let key = url_key("https://example.com/feed");
        for near in [
            "http://example.com/feed",
            "https://www.example.com/feed",
            "https://example.com/feed/",
            "HTTP://WWW.Example.COM/feed/",
        ] {
            assert_eq!(url_key(near), key, "{near}");
        }
        assert_eq!(url_key("https://example.com"), url_key("http://www.example.com/"));
        assert_eq!(url_key("https://example.com/feed/?a=1"), url_key("https://example.com/feed?a=1"));
    }

    #[test]
    fn url_key_keeps_everything_else() {
        let key = url_key("https://example.com/feed?q=a");
        for other in [
            "https://example.com/Feed?q=a",
            "https://example.com/feed?q=A",
            "https://example.com/feed?q=a/",
            "https://example.com/feed",
            "https://example.com/feed?q=a#top",
            "https://example.com:443/feed?q=a",
            "https://user@example.com/feed?q=a",
            "https://example.com/feed//?q=a",
            "https://www.www.example.com/feed?q=a",
            "https://example.com/f%65ed?q=a",
        ] {
            assert_ne!(url_key(other), key, "{other}");
        }
        assert_ne!(url_key("https://User@example.com/f"), url_key("https://user@example.com/f"));
        for text in ["ftp://www.Example.com/f/", "example.com/f/"] {
            assert_eq!(url_key(text), text);
        }
    }

    #[test]
    fn find_by_url_takes_the_same_text_and_else_the_first_near_one() {
        let stored = ["http://example.com/f", "https://example.com/f"];
        let find = |address| find_by_url(address, &stored, |url| url).copied();
        assert_eq!(find("https://example.com/f"), Some(stored[1]));
        assert_eq!(find("https://www.example.com/f"), Some(stored[0]));
        assert_eq!(find("https://example.com/g"), None);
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
                   title: None, site_url: None, etag: None, last_modified: None, icon_attempted_at: None,
                   position: 0 },
            Feed { id: 20, source_id: 1, folder_id: None, url: "https://b.com/rss".into(),
                   title: None, site_url: None, etag: None, last_modified: None, icon_attempted_at: None,
                   position: 0 },
        ];
        let states = build_folder_states(1, folders, feeds, &store).unwrap();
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
                   title: None, site_url: None, etag: None, last_modified: None, icon_attempted_at: None,
                   position: 0 },
        ];
        let states = build_folder_states(1, folders, feeds, &store).unwrap();
        assert_eq!(states.len(), 1);
        assert_ne!(states[0].folder.name, "Unfiled");
    }

    fn unfiled_feed(id: i64, source_id: i64) -> Feed {
        Feed { id, source_id, folder_id: None, url: format!("https://{id}.example/rss"),
               title: None, site_url: None, etag: None, last_modified: None, icon_attempted_at: None,
               position: 0 }
    }

    #[test]
    fn the_unfiled_folder_belongs_to_the_source_that_lists_it() {
        let store = FakeStore::default();
        let states = build_folder_states(2, Vec::new(), vec![unfiled_feed(10, 2)], &store).unwrap();
        assert_eq!(states[0].folder.id, UNFILED_FOLDER_ID);
        assert_eq!(states[0].folder.source_id, 2);
    }

    #[test]
    fn each_source_gets_its_own_unfiled_folder() {
        let store = FakeStore::default();
        let source = |id| Source {
            id,
            kind: crate::model::SourceKind::Local,
            name: format!("Source {id}"),
            expanded: true,
        };
        let feeds = vec![unfiled_feed(10, 1), unfiled_feed(20, 2)];
        let states = build_source_states(vec![source(1), source(2)], Vec::new(), feeds, &store).unwrap();
        let unfiled: Vec<_> = states
            .iter()
            .map(|ss| (ss.folder_states[0].folder.source_id, ss.folder_states[0].feeds[0].id))
            .collect();
        assert_eq!(unfiled, [(1, 10), (2, 20)]);
    }
}

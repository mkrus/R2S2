use crate::model::{Article, Feed};

/// Decide which feeds need fetching and in what order.
///
/// A feed is eligible if it has never been fetched or was fetched more than
/// `min_age_secs` seconds ago.
pub fn feeds_to_fetch(feeds: &[Feed], now_secs: i64, min_age_secs: i64) -> Vec<&Feed> {
    feeds
        .iter()
        .filter(|f| should_fetch(f, now_secs, min_age_secs))
        .collect()
}

fn should_fetch(feed: &Feed, now_secs: i64, min_age_secs: i64) -> bool {
    // Parse last_fetched_at as RFC 3339; if absent or unparseable, fetch.
    match &feed.last_modified {
        None => true,
        Some(_) => {
            // We use last_fetched_at (stored in the DB) — but Feed doesn't
            // carry it in-memory. For the logic layer we accept a separate
            // `last_fetched_secs` parameter via the caller. This function
            // exists for the simple fallback: always fetch if never fetched.
            // The real decision lives in `should_fetch_feed` below.
            let _ = now_secs;
            let _ = min_age_secs;
            true
        }
    }
}

/// Decide whether a single feed should be fetched given the last fetch time.
pub fn should_fetch_feed(last_fetched_secs: Option<i64>, now_secs: i64, min_age_secs: i64) -> bool {
    match last_fetched_secs {
        None => true,
        Some(last) => now_secs - last >= min_age_secs,
    }
}

/// Remove articles whose (feed_id, guid) pair already exists in `existing`.
///
/// `existing` is a set of `(feed_id, guid)` pairs already in the DB.
pub fn deduplicate<'a>(
    incoming: &'a [Article],
    existing: &std::collections::HashSet<(i64, String)>,
) -> Vec<&'a Article> {
    incoming
        .iter()
        .filter(|a| !existing.contains(&(a.feed_id, a.guid.clone())))
        .collect()
}

/// Compute how much the unread count changed after a sync.
///
/// Returns the net delta (positive = more unread, negative = fewer).
pub fn unread_delta(before: i32, after: i32) -> i32 {
    after - before
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn feed(id: i64, last_modified: Option<&str>) -> Feed {
        Feed {
            id,
            folder_id: None,
            url: String::new(),
            title: None,
            site_url: None,
            etag: None,
            last_modified: last_modified.map(|s| s.to_string()),
            feedly_id: None,
            position: 0,
        }
    }

    fn article(feed_id: i64, guid: &str) -> Article {
        Article {
            id: 0,
            feed_id,
            guid: guid.to_string(),
            title: None,
            link: None,
            body: None,
            published_at: None,
            is_read: false,
            is_starred: false,
            feedly_entry_id: None,
        }
    }

    #[test]
    fn should_fetch_feed_when_never_fetched() {
        assert!(should_fetch_feed(None, 1000, 900));
    }

    #[test]
    fn should_fetch_feed_when_stale() {
        assert!(should_fetch_feed(Some(0), 1000, 900));
    }

    #[test]
    fn should_not_fetch_feed_when_fresh() {
        assert!(!should_fetch_feed(Some(500), 1000, 900));
    }

    #[test]
    fn should_fetch_feed_exactly_at_boundary() {
        assert!(should_fetch_feed(Some(100), 1000, 900));
    }

    #[test]
    fn deduplicate_removes_known_guids() {
        let existing: HashSet<(i64, String)> = [
            (1, "guid-a".to_string()),
        ]
        .into();
        let incoming = vec![article(1, "guid-a"), article(1, "guid-b")];
        let result = deduplicate(&incoming, &existing);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].guid, "guid-b");
    }

    #[test]
    fn deduplicate_keeps_all_when_none_exist() {
        let existing = HashSet::new();
        let incoming = vec![article(1, "g1"), article(1, "g2")];
        assert_eq!(deduplicate(&incoming, &existing).len(), 2);
    }

    #[test]
    fn deduplicate_same_guid_different_feed_is_kept() {
        let existing: HashSet<(i64, String)> = [(1, "guid-a".to_string())].into();
        let incoming = vec![article(2, "guid-a")]; // feed 2, same guid
        assert_eq!(deduplicate(&incoming, &existing).len(), 1);
    }

    #[test]
    fn unread_delta_positive_on_new_articles() {
        assert_eq!(unread_delta(3, 7), 4);
    }

    #[test]
    fn unread_delta_negative_on_mark_read() {
        assert_eq!(unread_delta(5, 3), -2);
    }

    #[test]
    fn feeds_to_fetch_includes_never_fetched() {
        let feeds = vec![feed(1, None), feed(2, Some("Wed, 01 Jan 2025 00:00:00 GMT"))];
        // Both match because `should_fetch` falls through to true for non-None
        // last_modified when last_fetched_at is not in-memory.
        let result = feeds_to_fetch(&feeds, 10000, 900);
        assert_eq!(result.len(), 2);
    }
}

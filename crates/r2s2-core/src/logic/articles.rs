use crate::model::{Article, FolderState, NavigateTo, Selection};
use crate::store::ArticleStore;

/// Returns the articles to display for the current selection.
pub fn articles_for_selection(
    selection: &Selection,
    store: &dyn ArticleStore,
) -> anyhow::Result<Vec<Article>> {
    match selection {
        Selection::Feed(id) => store.get_articles_for_feed(*id),
        Selection::Folder { folder_id, source_id } => store.get_articles_for_folder(*folder_id, *source_id),
        Selection::None | Selection::Source(_) | Selection::Starred => Ok(vec![]),
    }
}

/// Advance to the next unread article, crossing feed boundaries if needed.
///
/// Search order:
/// 1. Remaining unread articles after `current_article_id` in the current feed/folder.
/// 2. Subsequent feeds in sidebar order (feed selection) or remaining feeds in
///    the folder (folder selection).
/// 3. Returns `None` when everything is read.
pub fn next_unread(
    current_article_id: i64,
    selection: &Selection,
    articles: &[Article],
    folders: &[FolderState],
    store: &dyn ArticleStore,
) -> anyhow::Result<Option<NavigateTo>> {
    // Look for an unread article after current within the current list.
    let after_current = articles
        .iter()
        .skip_while(|a| a.id != current_article_id)
        .skip(1)
        .find(|a| !a.is_read);

    if let Some(a) = after_current {
        return Ok(Some(NavigateTo {
            feed_id: a.feed_id,
            article_id: a.id,
        }));
    }

    // Exhausted current scope — search subsequent feeds in sidebar order.
    let feed_order = feed_ids_in_order(folders);
    let current_feed_id = match selection {
        Selection::Feed(id) => *id,
        // For folder selection, use the feed_id of the current article.
        Selection::Folder { .. } => articles
            .iter()
            .find(|a| a.id == current_article_id)
            .map(|a| a.feed_id)
            .unwrap_or(-1),
        Selection::None | Selection::Source(_) | Selection::Starred => return Ok(None),
    };

    let start = feed_order
        .iter()
        .position(|&id| id == current_feed_id)
        .map(|p| p + 1)
        .unwrap_or(0);

    for &feed_id in &feed_order[start..] {
        if let Some(article_id) = store.first_unread_article(feed_id)? {
            return Ok(Some(NavigateTo { feed_id, article_id }));
        }
    }

    Ok(None)
}

/// Move to the previous unread article within the current list (no cross-feed).
pub fn prev_unread(
    current_article_id: i64,
    articles: &[Article],
) -> Option<NavigateTo> {
    articles
        .iter()
        .take_while(|a| a.id != current_article_id)
        .filter(|a| !a.is_read)
        .last()
        .map(|a| NavigateTo {
            feed_id: a.feed_id,
            article_id: a.id,
        })
}

/// Mark an article read and return its updated unread count for its feed.
pub fn apply_mark_read(
    article_id: i64,
    feed_id: i64,
    store: &dyn ArticleStore,
) -> anyhow::Result<i32> {
    store.mark_read(article_id)?;
    store.unread_count_for_feed(feed_id)
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn feed_ids_in_order(folders: &[FolderState]) -> Vec<i64> {
    folders
        .iter()
        .flat_map(|fs| fs.feeds.iter().map(|f| f.id))
        .collect()
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Feed, Folder};

    // ── Fake store ────────────────────────────────────────────────────────────

    #[derive(Default)]
    struct FakeStore {
        /// feed_id → unread article id (None = all read)
        first_unread: std::collections::HashMap<i64, Option<i64>>,
    }

    impl FakeStore {
        fn with_first_unread(mut self, feed_id: i64, article_id: i64) -> Self {
            self.first_unread.insert(feed_id, Some(article_id));
            self
        }
        fn with_all_read(mut self, feed_id: i64) -> Self {
            self.first_unread.insert(feed_id, None);
            self
        }
    }

    impl ArticleStore for FakeStore {
        fn get_articles_for_feed(&self, _: i64) -> anyhow::Result<Vec<Article>> {
            Ok(vec![])
        }
        fn get_articles_for_folder(&self, _: i64, _: i64) -> anyhow::Result<Vec<Article>> {
            Ok(vec![])
        }
        fn get_articles_for_source(&self, _: i64) -> anyhow::Result<Vec<Article>> {
            Ok(vec![])
        }
        fn first_unread_article(&self, feed_id: i64) -> anyhow::Result<Option<i64>> {
            Ok(*self.first_unread.get(&feed_id).unwrap_or(&None))
        }
        fn unread_count_for_feed(&self, _: i64) -> anyhow::Result<i32> {
            Ok(0)
        }
        fn mark_read(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn mark_all_read_feed(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn mark_all_read_folder(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn mark_all_read_unfiled_for_source(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn mark_all_read_source(&self, _: i64) -> anyhow::Result<()> {
            Ok(())
        }
        fn upsert_articles(&self, _: &[Article]) -> anyhow::Result<()> {
            Ok(())
        }
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn article(id: i64, feed_id: i64, is_read: bool) -> Article {
        Article {
            id,
            feed_id,
            guid: id.to_string(),
            title: None,
            link: None,
            body: None,
            published_at: None,
            is_read,
            is_starred: false,
        }
    }

    fn folder_state(folder_id: i64, feed_ids: &[i64]) -> FolderState {
        FolderState {
            folder: Folder { id: folder_id, source_id: 1, name: String::new(), position: 0 },
            feeds: feed_ids
                .iter()
                .map(|&id| Feed {
                    id,
                    source_id: 1,
                    folder_id: Some(folder_id),
                    url: String::new(),
                    title: None,
                    site_url: None,
                    etag: None,
                    last_modified: None,
                    icon_attempted_at: None,
                    position: 0,
                })
                .collect(),
            expanded: true,
        }
    }

    // ── next_unread tests ─────────────────────────────────────────────────────

    #[test]
    fn next_unread_stays_in_feed_when_unread_remain() {
        let articles = vec![
            article(1, 10, false),
            article(2, 10, false),
            article(3, 10, false),
        ];
        let store = FakeStore::default();
        let result = next_unread(1, &Selection::Feed(10), &articles, &[], &store).unwrap();
        assert_eq!(result, Some(NavigateTo { feed_id: 10, article_id: 2 }));
    }

    #[test]
    fn next_unread_skips_read_articles() {
        let articles = vec![
            article(1, 10, false),
            article(2, 10, true),  // read — should be skipped
            article(3, 10, false),
        ];
        let store = FakeStore::default();
        let result = next_unread(1, &Selection::Feed(10), &articles, &[], &store).unwrap();
        assert_eq!(result, Some(NavigateTo { feed_id: 10, article_id: 3 }));
    }

    #[test]
    fn next_unread_crosses_to_next_feed_when_exhausted() {
        let articles = vec![article(1, 10, false), article(2, 10, false)];
        let folders = vec![folder_state(1, &[10, 20])];
        let store = FakeStore::default().with_first_unread(20, 99);

        let result = next_unread(2, &Selection::Feed(10), &articles, &folders, &store).unwrap();
        assert_eq!(result, Some(NavigateTo { feed_id: 20, article_id: 99 }));
    }

    #[test]
    fn next_unread_returns_none_when_all_read() {
        let articles = vec![article(1, 10, false)];
        let folders = vec![folder_state(1, &[10, 20])];
        let store = FakeStore::default().with_all_read(20);

        let result = next_unread(1, &Selection::Feed(10), &articles, &folders, &store).unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn next_unread_folder_selection_crosses_feed_boundary() {
        // Two feeds in a folder; current article is last unread in feed 10.
        let articles = vec![article(1, 10, false), article(2, 20, false)];
        let folders = vec![folder_state(1, &[10, 20])];
        let store = FakeStore::default().with_first_unread(20, 2);

        let result =
            next_unread(1, &Selection::Folder { source_id: 1, folder_id: 1 }, &articles, &folders, &store).unwrap();
        assert_eq!(result, Some(NavigateTo { feed_id: 20, article_id: 2 }));
    }

    // ── prev_unread tests ─────────────────────────────────────────────────────

    #[test]
    fn prev_unread_returns_previous_unread() {
        let articles = vec![
            article(1, 10, false),
            article(2, 10, false),
            article(3, 10, false),
        ];
        assert_eq!(
            prev_unread(3, &articles),
            Some(NavigateTo { feed_id: 10, article_id: 2 })
        );
    }

    #[test]
    fn prev_unread_skips_read_articles() {
        let articles = vec![
            article(1, 10, false),
            article(2, 10, true),  // read — should be skipped
            article(3, 10, false),
        ];
        assert_eq!(
            prev_unread(3, &articles),
            Some(NavigateTo { feed_id: 10, article_id: 1 })
        );
    }

    #[test]
    fn prev_unread_returns_none_at_beginning() {
        let articles = vec![article(1, 10, false), article(2, 10, false)];
        assert_eq!(prev_unread(1, &articles), None);
    }
}

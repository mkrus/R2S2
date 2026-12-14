use crate::model::{Article, Feed, FeedlyCredentials, Folder, Source};

// ── Article store ─────────────────────────────────────────────────────────────

pub trait ArticleStore {
    fn get_articles_for_feed(&self, feed_id: i64) -> anyhow::Result<Vec<Article>>;
    fn get_articles_for_folder(&self, folder_id: i64, source_id: i64) -> anyhow::Result<Vec<Article>>;
    fn get_articles_for_source(&self, source_id: i64) -> anyhow::Result<Vec<Article>>;
    fn first_unread_article(&self, feed_id: i64) -> anyhow::Result<Option<i64>>;
    fn unread_count_for_feed(&self, feed_id: i64) -> anyhow::Result<i32>;
    fn mark_read(&self, article_id: i64) -> anyhow::Result<()>;
    fn mark_all_read_feed(&self, feed_id: i64) -> anyhow::Result<()>;
    fn mark_all_read_folder(&self, folder_id: i64) -> anyhow::Result<()>;
    fn mark_all_read_unfiled_for_source(&self, source_id: i64) -> anyhow::Result<()>;
    fn mark_all_read_source(&self, source_id: i64) -> anyhow::Result<()>;
    fn upsert_articles(&self, articles: &[Article]) -> anyhow::Result<()>;
}

// ── Feed store ────────────────────────────────────────────────────────────────

/// Owned update payload for `FeedStore::update_feed_meta`.
///
/// All fields are optional; `None` means "leave the existing value unchanged".
#[derive(Debug, Default)]
pub struct FeedMetaUpdate {
    pub title: Option<String>,
    pub site_url: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub last_fetched_at: Option<String>,
}

pub trait FeedStore {
    fn get_folders(&self) -> anyhow::Result<Vec<Folder>>;
    fn get_feeds(&self) -> anyhow::Result<Vec<Feed>>;
    fn insert_folder(&self, name: &str) -> anyhow::Result<i64>;
    fn insert_folder_in_source(&self, name: &str, source_id: i64) -> anyhow::Result<i64>;
    fn delete_folder(&self, folder_id: i64) -> anyhow::Result<()>;
    fn insert_feed(&self, url: &str, folder_id: Option<i64>) -> anyhow::Result<i64>;
    fn insert_feed_in_source(&self, url: &str, folder_id: Option<i64>, source_id: i64) -> anyhow::Result<i64>;
    fn delete_feed(&self, feed_id: i64) -> anyhow::Result<()>;
    fn update_feed_meta(&self, feed_id: i64, update: FeedMetaUpdate) -> anyhow::Result<()>;
    fn get_folder_expanded(&self, folder_id: i64) -> anyhow::Result<bool>;
    fn set_folder_expanded(&self, folder_id: i64, expanded: bool) -> anyhow::Result<()>;
}

// ── Source store ──────────────────────────────────────────────────────────────

pub trait SourceStore {
    fn get_sources(&self) -> anyhow::Result<Vec<Source>>;
    fn insert_feedly_source(&self, name: &str, creds: &FeedlyCredentials) -> anyhow::Result<i64>;
    fn update_feedly_credentials(&self, source_id: i64, creds: &FeedlyCredentials) -> anyhow::Result<()>;
    fn delete_source(&self, source_id: i64) -> anyhow::Result<()>;
    fn set_source_expanded(&self, source_id: i64, expanded: bool) -> anyhow::Result<()>;
}

// ── Feed fetcher ──────────────────────────────────────────────────────────────

/// Result of attempting to fetch a feed URL.
pub enum FetchResult {
    /// Server returned 304 Not Modified; no new content.
    NotModified,
    /// New content returned, along with updated caching headers.
    Feed {
        parsed: crate::feed::parser::ParsedFeed,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

pub trait FeedFetcher: Send + Sync {
    fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> impl Future<Output = anyhow::Result<FetchResult>> + Send;
}

// ── SqliteStore impls ─────────────────────────────────────────────────────────

use crate::db::SqliteStore;

impl ArticleStore for SqliteStore {
    fn get_articles_for_feed(&self, feed_id: i64) -> anyhow::Result<Vec<Article>> {
        self.get_articles_for_feed(feed_id)
    }
    fn get_articles_for_folder(&self, folder_id: i64, source_id: i64) -> anyhow::Result<Vec<Article>> {
        self.get_articles_for_folder(folder_id, source_id)
    }
    fn get_articles_for_source(&self, source_id: i64) -> anyhow::Result<Vec<Article>> {
        self.get_articles_for_source(source_id)
    }
    fn first_unread_article(&self, feed_id: i64) -> anyhow::Result<Option<i64>> {
        self.first_unread_article(feed_id)
    }
    fn unread_count_for_feed(&self, feed_id: i64) -> anyhow::Result<i32> {
        self.unread_count_for_feed(feed_id)
    }
    fn mark_read(&self, article_id: i64) -> anyhow::Result<()> {
        self.mark_read(article_id)
    }
    fn mark_all_read_feed(&self, feed_id: i64) -> anyhow::Result<()> {
        self.mark_all_read_feed(feed_id)
    }
    fn mark_all_read_folder(&self, folder_id: i64) -> anyhow::Result<()> {
        self.mark_all_read_folder(folder_id)
    }
    fn mark_all_read_unfiled_for_source(&self, source_id: i64) -> anyhow::Result<()> {
        self.mark_all_read_unfiled_for_source(source_id)
    }
    fn mark_all_read_source(&self, source_id: i64) -> anyhow::Result<()> {
        self.mark_all_read_source(source_id)
    }
    fn upsert_articles(&self, articles: &[Article]) -> anyhow::Result<()> {
        self.upsert_articles(articles)
    }
}

impl FeedStore for SqliteStore {
    fn get_folders(&self) -> anyhow::Result<Vec<Folder>> {
        self.get_folders()
    }
    fn get_feeds(&self) -> anyhow::Result<Vec<Feed>> {
        self.get_feeds()
    }
    fn insert_folder(&self, name: &str) -> anyhow::Result<i64> {
        self.insert_folder(name)
    }
    fn insert_folder_in_source(&self, name: &str, source_id: i64) -> anyhow::Result<i64> {
        self.insert_folder_in_source(name, source_id)
    }
    fn delete_folder(&self, folder_id: i64) -> anyhow::Result<()> {
        self.delete_folder(folder_id)
    }
    fn insert_feed(&self, url: &str, folder_id: Option<i64>) -> anyhow::Result<i64> {
        self.insert_feed(url, folder_id)
    }
    fn insert_feed_in_source(&self, url: &str, folder_id: Option<i64>, source_id: i64) -> anyhow::Result<i64> {
        self.insert_feed_in_source(url, folder_id, source_id)
    }
    fn delete_feed(&self, feed_id: i64) -> anyhow::Result<()> {
        self.delete_feed(feed_id)
    }
    fn update_feed_meta(&self, feed_id: i64, update: FeedMetaUpdate) -> anyhow::Result<()> {
        self.update_feed_meta(feed_id, update)
    }
    fn get_folder_expanded(&self, folder_id: i64) -> anyhow::Result<bool> {
        self.get_folder_expanded(folder_id)
    }
    fn set_folder_expanded(&self, folder_id: i64, expanded: bool) -> anyhow::Result<()> {
        self.set_folder_expanded(folder_id, expanded)
    }
}

impl SourceStore for SqliteStore {
    fn get_sources(&self) -> anyhow::Result<Vec<Source>> {
        self.get_sources()
    }
    fn insert_feedly_source(&self, name: &str, creds: &FeedlyCredentials) -> anyhow::Result<i64> {
        self.insert_feedly_source(name, creds)
    }
    fn update_feedly_credentials(&self, source_id: i64, creds: &FeedlyCredentials) -> anyhow::Result<()> {
        self.update_feedly_credentials(source_id, creds)
    }
    fn delete_source(&self, source_id: i64) -> anyhow::Result<()> {
        self.delete_source(source_id)
    }
    fn set_source_expanded(&self, source_id: i64, expanded: bool) -> anyhow::Result<()> {
        self.set_source_expanded(source_id, expanded)
    }
}

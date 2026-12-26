pub mod queries;
pub mod schema;
pub mod session;

use std::path::Path;

use anyhow::Context;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::freshrss::api::Mark;
use crate::model::{Article, Feed, Folder, FreshRssAccount, Source, SourceKind};
use crate::store::FeedMetaUpdate;

/// Wraps a SQLite connection and exposes all persistence operations.
pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path).context("open SQLite database")?;
        schema::run_migrations(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        let conn = Connection::open_in_memory().context("open in-memory SQLite")?;
        schema::run_migrations(&conn)?;
        Ok(Self { conn })
    }

    /// Run `work` in one transaction that takes the write lock at once.
    /// An error of `work` rolls every write back.
    pub(crate) fn immediate<T>(&self, work: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate).context("begin immediate")?;
        let out = work(&tx)?;
        tx.commit().context("commit immediate")?;
        Ok(out)
    }

    /// The connection, for a single read or write.
    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }

    // ── Sources ───────────────────────────────────────────────────────────────

    pub fn get_sources(&self) -> anyhow::Result<Vec<Source>> {
        queries::get_sources(&self.conn)
    }

    pub fn insert_source(&self, kind: SourceKind, name: &str) -> anyhow::Result<i64> {
        queries::insert_source(&self.conn, kind, name)
    }

    /// Delete a source with its login, feeds, folders and articles, all or nothing.
    pub fn delete_source(&self, source_id: i64) -> anyhow::Result<()> {
        let tx = self.conn.unchecked_transaction().context("begin delete_source")?;
        queries::delete_source(&tx, source_id)?;
        tx.commit().context("commit delete_source")
    }

    /// Delete a source as `delete_source` does, but only while no mark is pending.
    /// Returns the pending marks, and deletes nothing when there are some.
    /// The check and the delete are one transaction, so that no mark gets in between.
    pub fn delete_source_unless_pending(&self, source_id: i64) -> anyhow::Result<Vec<(Mark, i64, i64)>> {
        self.immediate(|conn| {
            let marks = queries::pending_marks(conn)?;
            if marks.is_empty() {
                queries::delete_source(conn, source_id)?;
            }
            Ok(marks)
        })
    }

    /// Each pending mark, as the mark, the article id and the server id.
    pub fn pending_marks(&self) -> anyhow::Result<Vec<(Mark, i64, i64)>> {
        queries::pending_marks(&self.conn)
    }

    /// Clear the pending flag of the marks that the server took.
    pub fn clear_pending_marks(&self, mark: Mark, article_ids: &[i64]) -> anyhow::Result<()> {
        self.immediate(|conn| article_ids.iter().try_for_each(|&id| queries::clear_pending(conn, mark, id)))
    }

    /// Say whether a removal of the FreshRSS source is open.
    pub fn set_removing(&self, source_id: i64, removing: bool) -> anyhow::Result<()> {
        queries::set_removing(&self.conn, source_id, removing)
    }

    /// End each open removal.
    pub fn clear_removing(&self) -> anyhow::Result<()> {
        queries::clear_removing(&self.conn)
    }

    pub fn set_source_expanded(&self, source_id: i64, expanded: bool) -> anyhow::Result<()> {
        queries::set_source_expanded(&self.conn, source_id, expanded)
    }

    // ── FreshRSS account ─────────────────────────────────────────────────────

    /// Add the FreshRSS source and its login in one transaction.
    pub fn add_freshrss_account(&self, server_url: &str, username: &str, auth_token: &str) -> anyhow::Result<i64> {
        let tx = self.conn.unchecked_transaction().context("begin add_freshrss_account")?;
        let source_id = queries::insert_freshrss_account(&tx, server_url, username, auth_token)?;
        tx.commit().context("commit add_freshrss_account")?;
        Ok(source_id)
    }

    pub fn get_freshrss_account(&self) -> anyhow::Result<Option<FreshRssAccount>> {
        queries::get_freshrss_account(&self.conn)
    }

    pub fn set_freshrss_token(&self, source_id: i64, auth_token: &str) -> anyhow::Result<bool> {
        queries::set_freshrss_token(&self.conn, source_id, auth_token)
    }

    // ── Folders ───────────────────────────────────────────────────────────────

    pub fn get_folders(&self) -> anyhow::Result<Vec<Folder>> {
        queries::get_folders(&self.conn)
    }

    pub fn insert_folder(&self, name: &str) -> anyhow::Result<i64> {
        queries::insert_folder(&self.conn, name)
    }

    pub fn insert_folder_in_source(&self, name: &str, source_id: i64) -> anyhow::Result<i64> {
        queries::insert_folder_in_source(&self.conn, name, source_id)
    }

    pub fn delete_folder(&self, folder_id: i64) -> anyhow::Result<()> {
        queries::delete_folder(&self.conn, folder_id)
    }

    pub fn rename_folder(&self, folder_id: i64, name: &str) -> anyhow::Result<()> {
        queries::rename_folder(&self.conn, folder_id, name)
    }

    // ── Feeds ─────────────────────────────────────────────────────────────────

    /// Delete a feed while a Local source holds it.
    /// Returns false when the feed is gone, or in another source.
    pub fn delete_local_feed(&self, feed_id: i64) -> anyhow::Result<bool> {
        queries::delete_local_feed(&self.conn, feed_id)
    }

    pub fn get_feeds(&self) -> anyhow::Result<Vec<Feed>> {
        queries::get_feeds(&self.conn)
    }

    pub fn get_local_feeds(&self) -> anyhow::Result<Vec<Feed>> {
        queries::get_local_feeds(&self.conn)
    }

    pub fn get_feed_icons(&self) -> anyhow::Result<Vec<(i64, Vec<u8>)>> {
        queries::get_feed_icons(&self.conn)
    }

    pub fn set_feed_icon(
        &self,
        feed_id: i64,
        feed_url: &str,
        png: Option<&[u8]>,
        attempted_at: DateTime<Utc>,
    ) -> anyhow::Result<bool> {
        queries::set_feed_icon(&self.conn, feed_id, feed_url, png, attempted_at)
    }

    pub fn insert_feed(&self, url: &str, folder_id: Option<i64>) -> anyhow::Result<i64> {
        queries::insert_feed(&self.conn, url, folder_id)
    }

    pub fn insert_feed_in_source(&self, url: &str, folder_id: Option<i64>, source_id: i64) -> anyhow::Result<i64> {
        queries::insert_feed_in_source(&self.conn, url, folder_id, source_id)
    }

    pub fn set_feed_folder(&self, feed_id: i64, folder_id: Option<i64>) -> anyhow::Result<()> {
        queries::set_feed_folder(&self.conn, feed_id, folder_id)
    }

    pub fn delete_feed(&self, feed_id: i64) -> anyhow::Result<()> {
        queries::delete_feed(&self.conn, feed_id)
    }

    pub fn update_feed_meta(&self, feed_id: i64, update: FeedMetaUpdate) -> anyhow::Result<()> {
        queries::update_feed_meta(&self.conn, feed_id, &update)
    }

    /// Store the feed values and the articles of one fetch, all or nothing.
    pub fn save_fetch(&self, feed_id: i64, update: FeedMetaUpdate, articles: &[Article]) -> anyhow::Result<()> {
        let tx = self.conn.unchecked_transaction().context("begin save_fetch")?;
        queries::update_feed_meta(&tx, feed_id, &update)?;
        queries::upsert_articles(&tx, articles)?;
        tx.commit().context("commit save_fetch")
    }

    // ── Articles ──────────────────────────────────────────────────────────────

    pub fn get_articles_for_feed(&self, feed_id: i64) -> anyhow::Result<Vec<Article>> {
        queries::get_articles_for_feed(&self.conn, feed_id)
    }

    pub fn get_articles_for_folder(&self, folder_id: i64, source_id: i64) -> anyhow::Result<Vec<Article>> {
        queries::get_articles_for_folder(&self.conn, folder_id, source_id)
    }

    pub fn get_articles_for_source(&self, source_id: i64) -> anyhow::Result<Vec<Article>> {
        queries::get_articles_for_source(&self.conn, source_id)
    }

    pub fn get_starred_articles(&self, also: &[i64]) -> anyhow::Result<Vec<Article>> {
        queries::get_starred_articles(&self.conn, also)
    }

    pub fn upsert_articles(&self, articles: &[Article]) -> anyhow::Result<()> {
        queries::upsert_articles(&self.conn, articles)
    }

    pub fn mark_read(&self, article_id: i64) -> anyhow::Result<()> {
        queries::mark_read(&self.conn, article_id)
    }

    /// Mark the articles with these ids read, in one transaction.
    pub fn mark_read_ids(&self, ids: &[i64]) -> anyhow::Result<()> {
        queries::mark_read_ids(&self.conn, ids)
    }

    pub fn mark_unread(&self, article_id: i64) -> anyhow::Result<()> {
        queries::mark_unread(&self.conn, article_id)
    }

    pub fn set_starred(&self, article_id: i64, starred: bool) -> anyhow::Result<()> {
        queries::set_starred(&self.conn, article_id, starred)
    }

    pub fn mark_all_read_feed(&self, feed_id: i64) -> anyhow::Result<()> {
        queries::mark_all_read_feed(&self.conn, feed_id)
    }

    pub fn mark_all_read_folder(&self, folder_id: i64) -> anyhow::Result<()> {
        queries::mark_all_read_folder(&self.conn, folder_id)
    }

    pub fn mark_all_read_source(&self, source_id: i64) -> anyhow::Result<()> {
        queries::mark_all_read_source(&self.conn, source_id)
    }

    pub fn mark_all_read_unfiled(&self) -> anyhow::Result<()> {
        queries::mark_all_read_unfiled(&self.conn)
    }

    pub fn mark_all_read_unfiled_for_source(&self, source_id: i64) -> anyhow::Result<()> {
        queries::mark_all_read_unfiled_for_source(&self.conn, source_id)
    }

    pub fn mark_all_read_starred(&self, also: &[i64]) -> anyhow::Result<()> {
        queries::mark_all_read_starred(&self.conn, also)
    }

    pub fn first_unread_article(&self, feed_id: i64) -> anyhow::Result<Option<i64>> {
        queries::first_unread_article(&self.conn, feed_id)
    }

    pub fn unread_count_for_feed(&self, feed_id: i64) -> anyhow::Result<i32> {
        queries::unread_count_for_feed(&self.conn, feed_id)
    }

    pub fn unread_count_starred(&self) -> anyhow::Result<i32> {
        queries::unread_count_starred(&self.conn)
    }

    pub fn starred_count_for_feed(&self, feed_id: i64) -> anyhow::Result<i64> {
        queries::starred_count_for_feed(&self.conn, feed_id)
    }

    pub fn starred_count_for_source(&self, source_id: i64) -> anyhow::Result<i64> {
        queries::starred_count_for_source(&self.conn, source_id)
    }

    // ── Folder expand state ───────────────────────────────────────────────────

    pub fn get_folder_expanded(&self, folder_id: i64) -> anyhow::Result<bool> {
        queries::get_folder_expanded(&self.conn, folder_id)
    }

    pub fn set_folder_expanded(&self, folder_id: i64, expanded: bool) -> anyhow::Result<()> {
        queries::set_folder_expanded(&self.conn, folder_id, expanded)
    }

    // ── Session state ─────────────────────────────────────────────────────────

    pub fn session_save(&self, key: &str, value: &str) -> anyhow::Result<()> {
        session::save(&self.conn, key, value)
    }

    pub fn session_load(&self, key: &str) -> anyhow::Result<Option<String>> {
        session::load(&self.conn, key)
    }
}

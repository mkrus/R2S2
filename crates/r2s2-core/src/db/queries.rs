use anyhow::Context;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::model::{Article, Feed, Folder, FreshRssAccount, Source, SourceKind, UNFILED_FOLDER_ID};
use crate::store::FeedMetaUpdate;

// ── Sources ───────────────────────────────────────────────────────────────────

pub fn get_sources(conn: &Connection) -> anyhow::Result<Vec<Source>> {
    let mut stmt = conn.prepare("SELECT id, kind, name, expanded FROM sources ORDER BY id")?;
    let sources = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .map(|r| {
            let (id, kind_str, name, expanded) = r?;
            let kind = kind_str.parse::<SourceKind>()?;
            Ok(Source { id, kind, name, expanded: expanded != 0 })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(sources)
}

pub fn insert_source(conn: &Connection, kind: SourceKind, name: &str) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO sources (kind, name) VALUES (?1, ?2)",
        rusqlite::params![kind.as_str(), name],
    )
    .context("insert_source")?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_source(conn: &Connection, source_id: i64) -> anyhow::Result<()> {
    // Manually cascade: delete feeds (articles cascade via FK from v1),
    // then folders, then the source. Guard against deleting the Local source.
    conn.execute(
        "DELETE FROM feeds WHERE source_id = ?1",
        rusqlite::params![source_id],
    )
    .context("delete_source: delete feeds")?;
    conn.execute(
        "DELETE FROM folders WHERE source_id = ?1",
        rusqlite::params![source_id],
    )
    .context("delete_source: delete folders")?;
    conn.execute(
        "DELETE FROM sources WHERE id = ?1 AND id != 1",
        rusqlite::params![source_id],
    )
    .context("delete_source")?;
    Ok(())
}

pub fn set_source_expanded(conn: &Connection, source_id: i64, expanded: bool) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE sources SET expanded = ?1 WHERE id = ?2",
        rusqlite::params![expanded as i64, source_id],
    )
    .context("set_source_expanded")?;
    Ok(())
}

// ── FreshRSS account ─────────────────────────────────────────────────────────

/// The source name of a FreshRSS account.
const FRESHRSS_NAME: &str = "FreshRSS";

/// Add the FreshRSS source and its login, and return the source id.
/// The caller holds a transaction, so that no source stays without its login.
pub fn insert_freshrss_account(
    conn: &Connection,
    server_url: &str,
    username: &str,
    auth_token: &str,
) -> anyhow::Result<i64> {
    let source_id = insert_source(conn, SourceKind::FreshRss, FRESHRSS_NAME)?;
    conn.execute(
        "INSERT INTO freshrss_accounts (source_id, server_url, username, auth_token) VALUES (?1, ?2, ?3, ?4)",
        params![source_id, server_url, username, auth_token],
    )
    .context("insert_freshrss_account")?;
    Ok(source_id)
}

pub fn get_freshrss_account(conn: &Connection) -> anyhow::Result<Option<FreshRssAccount>> {
    conn.query_row(
        "SELECT source_id, server_url, username, auth_token FROM freshrss_accounts",
        [],
        |r| {
            Ok(FreshRssAccount {
                source_id: r.get(0)?,
                server_url: r.get(1)?,
                username: r.get(2)?,
                auth_token: r.get(3)?,
            })
        },
    )
    .optional()
    .context("get_freshrss_account")
}

/// Store the token of a new sign-in.
/// Returns false when the account is gone.
pub fn set_freshrss_token(conn: &Connection, source_id: i64, auth_token: &str) -> anyhow::Result<bool> {
    let changed = conn
        .execute(
            "UPDATE freshrss_accounts SET auth_token = ?2 WHERE source_id = ?1",
            params![source_id, auth_token],
        )
        .context("set_freshrss_token")?;
    Ok(changed == 1)
}

// ── Folders ──────────────────────────────────────────────────────────────────

pub fn get_folders(conn: &Connection) -> anyhow::Result<Vec<Folder>> {
    let mut stmt = conn
        .prepare("SELECT id, source_id, name, position FROM folders ORDER BY position, id")
        .context("prepare get_folders")?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                source_id: r.get(1)?,
                name: r.get(2)?,
                position: r.get(3)?,
            })
        })
        .context("query get_folders")?;
    rows.collect::<Result<_, _>>().context("collect folders")
}

pub fn insert_folder_in_source(conn: &Connection, name: &str, source_id: i64) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO folders (name, source_id) VALUES (?1, ?2)",
        rusqlite::params![name, source_id],
    )
    .context("insert_folder_in_source")?;
    Ok(conn.last_insert_rowid())
}

pub fn insert_folder(conn: &Connection, name: &str) -> anyhow::Result<i64> {
    insert_folder_in_source(conn, name, 1)
}

pub fn delete_folder(conn: &Connection, folder_id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM folders WHERE id = ?1", params![folder_id])
        .context("delete_folder")?;
    Ok(())
}

pub fn rename_folder(conn: &Connection, folder_id: i64, name: &str) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE folders SET name = ?1 WHERE id = ?2",
        params![name, folder_id],
    )
    .context("rename_folder")?;
    Ok(())
}

// ── Feeds ─────────────────────────────────────────────────────────────────────

pub fn get_feeds(conn: &Connection) -> anyhow::Result<Vec<Feed>> {
    feeds_where(conn, "1")
}

/// The feeds that the app fetches from their sites: those of the Local sources.
pub fn get_local_feeds(conn: &Connection) -> anyhow::Result<Vec<Feed>> {
    feeds_where(conn, "source_id IN (SELECT id FROM sources WHERE kind = 'local')")
}

fn feeds_where(conn: &Connection, condition: &str) -> anyhow::Result<Vec<Feed>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT id, source_id, folder_id, url, title, site_url, etag, last_modified, position,
                    icon_attempted_at
             FROM feeds WHERE {condition} ORDER BY position, id"
        ))
        .context("prepare get_feeds")?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Feed {
                id: r.get(0)?,
                source_id: r.get(1)?,
                folder_id: r.get(2)?,
                url: r.get(3)?,
                title: r.get(4)?,
                site_url: r.get(5)?,
                etag: r.get(6)?,
                last_modified: r.get(7)?,
                icon_attempted_at: r
                    .get::<_, Option<String>>(9)?
                    .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
                    .map(|dt| dt.with_timezone(&Utc)),
                position: r.get(8)?,
            })
        })
        .context("query get_feeds")?;
    rows.collect::<Result<_, _>>().context("collect feeds")
}

pub fn insert_feed_in_source(
    conn: &Connection,
    url: &str,
    folder_id: Option<i64>,
    source_id: i64,
) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO feeds (url, folder_id, source_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(url) DO NOTHING",
        rusqlite::params![url, folder_id, source_id],
    )
    .context("insert_feed_in_source")?;
    let id: i64 = conn
        .query_row("SELECT id FROM feeds WHERE url = ?1", rusqlite::params![url], |r| r.get(0))
        .context("insert_feed_in_source: get id")?;
    Ok(id)
}

pub fn insert_feed(
    conn: &Connection,
    url: &str,
    folder_id: Option<i64>,
) -> anyhow::Result<i64> {
    insert_feed_in_source(conn, url, folder_id, 1)
}

/// Put a feed in a folder of its own source, or in no folder with `None`.
/// It writes no other column.
/// An unknown feed, an unknown folder, or a folder of another source is an error and changes nothing.
pub fn set_feed_folder(conn: &Connection, feed_id: i64, folder_id: Option<i64>) -> anyhow::Result<()> {
    let changed = match folder_id {
        None => conn.execute("UPDATE feeds SET folder_id = NULL WHERE id = ?1", params![feed_id]),
        Some(folder) => conn.execute(
            "UPDATE feeds SET folder_id = ?2
             WHERE id = ?1 AND source_id = (SELECT source_id FROM folders WHERE id = ?2)",
            params![feed_id, folder],
        ),
    }
    .context("set_feed_folder")?;
    anyhow::ensure!(changed == 1, "set_feed_folder: no feed {feed_id} that can move to folder {folder_id:?}");
    Ok(())
}

/// The stored icon of each feed that has one.
/// A row whose icon cannot be read as bytes is logged and skipped.
pub fn get_feed_icons(conn: &Connection) -> anyhow::Result<Vec<(i64, Vec<u8>)>> {
    let mut stmt = conn
        .prepare("SELECT id, icon FROM feeds WHERE icon IS NOT NULL ORDER BY id")
        .context("prepare get_feed_icons")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .context("query get_feed_icons")?;
    Ok(rows
        .filter_map(|row| row.inspect_err(|e| log::warn!("get_feed_icons: skip a row: {e}")).ok())
        .collect())
}

/// Store the result of an icon attempt for the feed with this id and URL.
/// With a PNG, it replaces the icon.
/// With none, only the time changes, so a failed attempt keeps the old icon.
/// Returns false when no row has both the id and the URL.
pub fn set_feed_icon(
    conn: &Connection,
    feed_id: i64,
    feed_url: &str,
    png: Option<&[u8]>,
    attempted_at: DateTime<Utc>,
) -> anyhow::Result<bool> {
    let changed = conn
        .execute(
            "UPDATE feeds SET icon = COALESCE(?3, icon), icon_attempted_at = ?4
             WHERE id = ?1 AND url = ?2",
            params![feed_id, feed_url, png, attempted_at.to_rfc3339()],
        )
        .context("set_feed_icon")?;
    Ok(changed > 0)
}

pub fn delete_feed(conn: &Connection, feed_id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM feeds WHERE id = ?1", params![feed_id])
        .context("delete_feed")?;
    Ok(())
}

pub fn update_feed_meta(
    conn: &Connection,
    feed_id: i64,
    u: &FeedMetaUpdate,
) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE feeds
         SET title = COALESCE(?2, title),
             site_url = COALESCE(?3, site_url),
             etag = ?4,
             last_modified = ?5,
             last_fetched_at = ?6
         WHERE id = ?1",
        params![feed_id, u.title, u.site_url, u.etag, u.last_modified, u.last_fetched_at],
    )
    .context("update_feed_meta")?;
    Ok(())
}

// ── Articles ──────────────────────────────────────────────────────────────────

fn row_to_article(r: &rusqlite::Row<'_>) -> rusqlite::Result<Article> {
    let published_at = r
        .get::<_, Option<String>>(6)?
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));
    Ok(Article {
        id: r.get(0)?,
        feed_id: r.get(1)?,
        guid: r.get(2)?,
        title: r.get(3)?,
        link: r.get(4)?,
        body: r.get(5)?,
        published_at,
        is_read: r.get::<_, i32>(7)? != 0,
        is_starred: r.get::<_, i32>(8)? != 0,
    })
}

const ARTICLE_COLUMNS: &str =
    "id, feed_id, guid, title, link, summary, published_at, is_read, is_starred";

pub fn get_articles_for_feed(
    conn: &Connection,
    feed_id: i64,
) -> anyhow::Result<Vec<Article>> {
    let sql = format!(
        "SELECT {ARTICLE_COLUMNS} FROM articles
         WHERE feed_id = ?1
         ORDER BY is_read ASC, published_at DESC"
    );
    let mut stmt = conn.prepare(&sql).context("prepare get_articles_for_feed")?;
    let rows = stmt
        .query_map(params![feed_id], row_to_article)
        .context("query articles for feed")?;
    rows.collect::<Result<_, _>>().context("collect articles")
}

pub fn get_articles_for_folder(
    conn: &Connection,
    folder_id: i64,
    source_id: i64,
) -> anyhow::Result<Vec<Article>> {
    // The synthetic "Unfiled" folder uses UNFILED_FOLDER_ID; its feeds have folder_id IS NULL.
    if folder_id == UNFILED_FOLDER_ID {
        let sql = format!(
            "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
             JOIN feeds f ON f.id = a.feed_id
             WHERE f.folder_id IS NULL AND f.source_id = ?1
             ORDER BY a.is_read ASC, a.published_at DESC"
        );
        let mut stmt = conn.prepare(&sql).context("prepare get_articles_for_folder (unfiled)")?;
        let rows = stmt
            .query_map(params![source_id], row_to_article)
            .context("query articles for folder")?;
        rows.collect::<Result<_, _>>().context("collect articles")
    } else {
        let sql = format!(
            "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
             JOIN feeds f ON f.id = a.feed_id
             WHERE f.folder_id = ?1
             ORDER BY a.is_read ASC, a.published_at DESC"
        );
        let mut stmt = conn.prepare(&sql).context("prepare get_articles_for_folder")?;
        let rows = stmt
            .query_map(params![folder_id], row_to_article)
            .context("query articles for folder")?;
        rows.collect::<Result<_, _>>().context("collect articles")
    }
}

const ARTICLE_COLUMNS_PREFIXED: &str =
    "a.id, a.feed_id, a.guid, a.title, a.link, a.summary, a.published_at, a.is_read, a.is_starred";

pub fn get_articles_for_source(
    conn: &Connection,
    source_id: i64,
) -> anyhow::Result<Vec<Article>> {
    let sql = format!(
        "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
         JOIN feeds f ON f.id = a.feed_id
         WHERE f.source_id = ?1
         ORDER BY a.is_read ASC, a.published_at DESC"
    );
    let mut stmt = conn.prepare(&sql).context("prepare get_articles_for_source")?;
    let rows = stmt
        .query_map(params![source_id], row_to_article)
        .context("query articles for source")?;
    rows.collect::<Result<_, _>>().context("collect articles")
}

/// The starred articles of every feed, and the articles of `also`.
/// Unread articles come first, then the newest.
pub fn get_starred_articles(conn: &Connection, also: &[i64]) -> anyhow::Result<Vec<Article>> {
    let marks = vec!["?"; also.len()].join(", ");
    let sql = format!(
        "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
         JOIN feeds f ON f.id = a.feed_id
         WHERE a.is_starred = 1 OR a.id IN ({marks})
         ORDER BY a.is_read ASC, a.published_at DESC"
    );
    let mut stmt = conn.prepare(&sql).context("prepare get_starred_articles")?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(also), row_to_article)
        .context("query starred articles")?;
    rows.collect::<Result<_, _>>().context("collect articles")
}

pub fn upsert_articles(conn: &Connection, articles: &[Article]) -> anyhow::Result<()> {
    let mut insert = conn
        .prepare(
            "INSERT INTO articles (feed_id, guid, title, link, summary, published_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(feed_id, guid) DO UPDATE SET
                 title        = excluded.title,
                 link         = excluded.link,
                 summary      = excluded.summary,
                 published_at = excluded.published_at",
        )
        .context("prepare upsert_articles")?;

    for a in articles {
        let published = a.published_at.map(|dt| dt.to_rfc3339());
        insert
            .execute(params![a.feed_id, a.guid, a.title, a.link, a.body, published])
            .context("upsert article")?;
    }
    Ok(())
}

pub fn mark_read(conn: &Connection, article_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1 WHERE id = ?1",
        params![article_id],
    )
    .context("mark_read")?;
    Ok(())
}

/// Mark the articles with these ids read, all or nothing.
pub fn mark_read_ids(conn: &Connection, ids: &[i64]) -> anyhow::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction().context("begin mark_read_ids")?;
    {
        let mut update = tx.prepare("UPDATE articles SET is_read = 1 WHERE id = ?1").context("prepare mark_read_ids")?;
        for id in ids {
            update.execute(params![id]).context("mark_read_ids")?;
        }
    }
    tx.commit().context("commit mark_read_ids")
}

pub fn mark_unread(conn: &Connection, article_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 0 WHERE id = ?1",
        params![article_id],
    )
    .context("mark_unread")?;
    Ok(())
}

pub fn set_starred(conn: &Connection, article_id: i64, starred: bool) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_starred = ?2 WHERE id = ?1",
        params![article_id, starred],
    )
    .context("set_starred")?;
    Ok(())
}

pub fn mark_all_read_feed(conn: &Connection, feed_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1 WHERE feed_id = ?1",
        params![feed_id],
    )
    .context("mark_all_read_feed")?;
    Ok(())
}

pub fn mark_all_read_folder(conn: &Connection, folder_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1
         WHERE feed_id IN (SELECT id FROM feeds WHERE folder_id = ?1)",
        params![folder_id],
    )
    .context("mark_all_read_folder")?;
    Ok(())
}

pub fn mark_all_read_unfiled(conn: &Connection) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1
         WHERE feed_id IN (SELECT id FROM feeds WHERE folder_id IS NULL)",
        [],
    )
    .context("mark_all_read_unfiled")?;
    Ok(())
}

pub fn mark_all_read_unfiled_for_source(conn: &Connection, source_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1
         WHERE feed_id IN (SELECT id FROM feeds WHERE folder_id IS NULL AND source_id = ?1)",
        rusqlite::params![source_id],
    )
    .context("mark_all_read_unfiled_for_source")?;
    Ok(())
}

pub fn mark_all_read_source(conn: &Connection, source_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE articles SET is_read = 1
         WHERE feed_id IN (SELECT id FROM feeds WHERE source_id = ?1)",
        params![source_id],
    )
    .context("mark_all_read_source")?;
    Ok(())
}

/// Marks the starred articles and the articles of `also` as read.
pub fn mark_all_read_starred(conn: &Connection, also: &[i64]) -> anyhow::Result<()> {
    let marks = vec!["?"; also.len()].join(", ");
    let sql = format!("UPDATE articles SET is_read = 1 WHERE is_starred = 1 OR id IN ({marks})");
    conn.execute(&sql, rusqlite::params_from_iter(also)).context("mark_all_read_starred")?;
    Ok(())
}

pub fn first_unread_article(
    conn: &Connection,
    feed_id: i64,
) -> anyhow::Result<Option<i64>> {
    conn.query_row(
        "SELECT id FROM articles
         WHERE feed_id = ?1 AND is_read = 0
         ORDER BY published_at DESC
         LIMIT 1",
        params![feed_id],
        |r| r.get(0),
    )
    .optional()
    .context("query first_unread_article")
}

pub fn unread_count_for_feed(conn: &Connection, feed_id: i64) -> anyhow::Result<i32> {
    conn.query_row(
        "SELECT COUNT(*) FROM articles WHERE feed_id = ?1 AND is_read = 0",
        params![feed_id],
        |r| r.get(0),
    )
    .context("unread_count_for_feed")
}

/// The unread starred articles of every feed.
pub fn unread_count_starred(conn: &Connection) -> anyhow::Result<i32> {
    conn.query_row(
        "SELECT COUNT(*) FROM articles WHERE is_starred = 1 AND is_read = 0",
        [],
        |r| r.get(0),
    )
    .context("unread_count_starred")
}

pub fn starred_count_for_feed(conn: &Connection, feed_id: i64) -> anyhow::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM articles WHERE feed_id = ?1 AND is_starred = 1",
        params![feed_id],
        |r| r.get(0),
    )
    .context("starred_count_for_feed")
}

pub fn starred_count_for_source(conn: &Connection, source_id: i64) -> anyhow::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM articles a JOIN feeds f ON f.id = a.feed_id \
         WHERE f.source_id = ?1 AND a.is_starred = 1",
        params![source_id],
        |r| r.get(0),
    )
    .context("starred_count_for_source")
}

// ── Folder expand state ───────────────────────────────────────────────────────

pub fn get_folder_expanded(conn: &Connection, folder_id: i64) -> anyhow::Result<bool> {
    let result = conn.query_row(
        "SELECT expanded FROM folder_expand_state WHERE folder_id = ?1",
        params![folder_id],
        |r| r.get::<_, i32>(0),
    );
    match result {
        Ok(v) => Ok(v != 0),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(true), // default expanded
        Err(e) => Err(e).context("get_folder_expanded"),
    }
}

pub fn set_folder_expanded(
    conn: &Connection,
    folder_id: i64,
    expanded: bool,
) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO folder_expand_state (folder_id, expanded) VALUES (?1, ?2)
         ON CONFLICT(folder_id) DO UPDATE SET expanded = excluded.expanded",
        params![folder_id, expanded as i32],
    )
    .context("set_folder_expanded")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::run_migrations;

    fn test_db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        run_migrations(&db).unwrap();
        db
    }

    fn make_article(feed_id: i64, guid: &str, is_read: bool) -> Article {
        Article {
            id: 0,
            feed_id,
            guid: guid.to_string(),
            title: Some(format!("Title {guid}")),
            link: None,
            body: None,
            published_at: None,
            is_read,
            is_starred: false,
        }
    }

    #[test]
    fn insert_and_get_folder() {
        let db = test_db();
        let id = insert_folder(&db, "Tech").unwrap();
        let folders = get_folders(&db).unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].id, id);
        assert_eq!(folders[0].name, "Tech");
        assert_eq!(folders[0].source_id, 1);
    }

    #[test]
    fn insert_and_get_feed() {
        let db = test_db();
        let folder_id = insert_folder(&db, "Tech").unwrap();
        let feed_id = insert_feed(&db, "https://example.com/rss", Some(folder_id)).unwrap();
        let feeds = get_feeds(&db).unwrap();
        assert_eq!(feeds.len(), 1);
        assert_eq!(feeds[0].id, feed_id);
        assert_eq!(feeds[0].url, "https://example.com/rss");
        assert_eq!(feeds[0].folder_id, Some(folder_id));
        assert_eq!(feeds[0].source_id, 1);
    }

    fn at(rfc3339: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(rfc3339).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn set_feed_icon_stores_the_png_and_the_time() {
        let db = test_db();
        let id = insert_feed(&db, "https://a.example/rss", None).unwrap();

        let matched = set_feed_icon(&db, id, "https://a.example/rss", Some(&[1, 2, 3]), at("2026-06-10T12:00:00Z")).unwrap();

        assert!(matched);
        assert_eq!(get_feed_icons(&db).unwrap(), vec![(id, vec![1u8, 2, 3])]);
        assert_eq!(get_feeds(&db).unwrap()[0].icon_attempted_at, Some(at("2026-06-10T12:00:00Z")));
    }

    #[test]
    fn set_feed_icon_with_no_png_stores_only_the_time_and_keeps_the_icon() {
        let db = test_db();
        let id = insert_feed(&db, "https://a.example/rss", None).unwrap();
        set_feed_icon(&db, id, "https://a.example/rss", Some(&[1, 2, 3]), at("2026-06-10T12:00:00Z")).unwrap();

        let matched = set_feed_icon(&db, id, "https://a.example/rss", None, at("2026-06-20T12:00:00Z")).unwrap();

        assert!(matched);
        assert_eq!(get_feed_icons(&db).unwrap(), vec![(id, vec![1u8, 2, 3])]);
        assert_eq!(get_feeds(&db).unwrap()[0].icon_attempted_at, Some(at("2026-06-20T12:00:00Z")));
    }

    #[test]
    fn set_feed_icon_with_a_wrong_url_or_id_changes_nothing() {
        let db = test_db();
        let id = insert_feed(&db, "https://a.example/rss", None).unwrap();

        let wrong_url = set_feed_icon(&db, id, "https://b.example/rss", Some(&[1]), at("2026-06-10T12:00:00Z")).unwrap();
        let wrong_id = set_feed_icon(&db, id + 1, "https://a.example/rss", Some(&[1]), at("2026-06-10T12:00:00Z")).unwrap();

        assert!(!wrong_url);
        assert!(!wrong_id);
        assert!(get_feed_icons(&db).unwrap().is_empty());
        assert_eq!(get_feeds(&db).unwrap()[0].icon_attempted_at, None);
    }

    #[test]
    fn get_feeds_reads_the_attempt_time_and_a_text_that_is_not_a_time_gives_none() {
        let db = test_db();
        let timed = insert_feed(&db, "https://a.example/rss", None).unwrap();
        let broken = insert_feed(&db, "https://b.example/rss", None).unwrap();
        let fresh = insert_feed(&db, "https://c.example/rss", None).unwrap();
        db.execute("UPDATE feeds SET icon_attempted_at = '2026-01-02T03:04:05+02:00' WHERE id = ?1", params![timed]).unwrap();
        db.execute("UPDATE feeds SET icon_attempted_at = 'yesterday' WHERE id = ?1", params![broken]).unwrap();

        let times: Vec<_> = get_feeds(&db).unwrap().into_iter().map(|f| (f.id, f.icon_attempted_at)).collect();

        assert_eq!(times, [(timed, Some(at("2026-01-02T01:04:05Z"))), (broken, None), (fresh, None)]);
    }

    #[test]
    fn get_feed_icons_lists_only_feeds_with_an_icon() {
        let db = test_db();
        let with = insert_feed(&db, "https://a.example/rss", None).unwrap();
        let _without = insert_feed(&db, "https://b.example/rss", None).unwrap();
        let other = insert_feed(&db, "https://c.example/rss", None).unwrap();
        db.execute("UPDATE feeds SET icon = ?1 WHERE id = ?2", params![vec![1u8, 2, 3], with]).unwrap();
        db.execute("UPDATE feeds SET icon = ?1 WHERE id = ?2", params![vec![9u8], other]).unwrap();
        assert_eq!(
            get_feed_icons(&db).unwrap(),
            vec![(with, vec![1u8, 2, 3]), (other, vec![9u8])]
        );
    }

    #[test]
    fn get_feed_icons_skips_a_value_that_is_not_bytes() {
        let db = test_db();
        let bad = insert_feed(&db, "https://a.example/rss", None).unwrap();
        let good = insert_feed(&db, "https://b.example/rss", None).unwrap();
        db.execute("UPDATE feeds SET icon = 'text' WHERE id = ?1", params![bad]).unwrap();
        db.execute("UPDATE feeds SET icon = ?1 WHERE id = ?2", params![vec![7u8], good]).unwrap();
        assert_eq!(get_feed_icons(&db).unwrap(), vec![(good, vec![7u8])]);
    }

    #[test]
    fn deleting_a_feed_removes_its_icon() {
        let db = test_db();
        let id = insert_feed(&db, "https://a.example/rss", None).unwrap();
        db.execute("UPDATE feeds SET icon = ?1 WHERE id = ?2", params![vec![1u8], id]).unwrap();
        delete_feed(&db, id).unwrap();
        assert!(get_feed_icons(&db).unwrap().is_empty());
    }

    #[test]
    fn delete_feed_cascades_articles() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        let arts = vec![make_article(feed_id, "g1", false)];
        upsert_articles(&db, &arts).unwrap();
        assert_eq!(get_articles_for_feed(&db, feed_id).unwrap().len(), 1);

        delete_feed(&db, feed_id).unwrap();
        assert_eq!(get_articles_for_feed(&db, feed_id).unwrap().len(), 0);
    }

    #[test]
    fn articles_for_feed_unread_first() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        // upsert always inserts as unread; mark one read explicitly afterwards
        let arts = vec![
            make_article(feed_id, "a", false),
            make_article(feed_id, "b", false),
            make_article(feed_id, "c", false),
        ];
        upsert_articles(&db, &arts).unwrap();
        let all = get_articles_for_feed(&db, feed_id).unwrap();
        mark_read(&db, all[0].id).unwrap(); // mark first one read

        let result = get_articles_for_feed(&db, feed_id).unwrap();
        assert!(!result[0].is_read, "unread articles should come first");
        assert!(result[result.len() - 1].is_read, "read article should be last");
    }

    #[test]
    fn upsert_deduplicates_by_guid() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        let arts = vec![make_article(feed_id, "g1", false)];
        upsert_articles(&db, &arts).unwrap();
        upsert_articles(&db, &arts).unwrap(); // second upsert same guid
        assert_eq!(get_articles_for_feed(&db, feed_id).unwrap().len(), 1);
    }

    #[test]
    fn mark_read_works() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false)]).unwrap();
        let article_id = get_articles_for_feed(&db, feed_id).unwrap()[0].id;

        mark_read(&db, article_id).unwrap();
        let updated = get_articles_for_feed(&db, feed_id).unwrap();
        assert!(updated[0].is_read);
    }

    #[test]
    fn mark_unread_sets_the_flag_and_keeps_is_starred() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false), make_article(feed_id, "g2", false)]).unwrap();
        let all = get_articles_for_feed(&db, feed_id).unwrap();
        let (one, two) = (all[0].id, all[1].id);
        mark_read(&db, one).unwrap();
        mark_read(&db, two).unwrap();
        set_starred(&db, one, true).unwrap();

        mark_unread(&db, one).unwrap();

        let by_id = |id: i64| {
            get_articles_for_feed(&db, feed_id).unwrap().into_iter().find(|a| a.id == id).unwrap()
        };
        assert!(!by_id(one).is_read);
        assert!(by_id(one).is_starred, "the update keeps the star");
        assert!(by_id(two).is_read, "the other article is untouched");
    }

    #[test]
    fn set_starred_sets_and_clears_the_flag_and_keeps_is_read() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false), make_article(feed_id, "g2", false)]).unwrap();
        let all = get_articles_for_feed(&db, feed_id).unwrap();
        let (one, two) = (all[0].id, all[1].id);
        mark_read(&db, one).unwrap();

        set_starred(&db, one, true).unwrap();
        let by_id = |id: i64| {
            get_articles_for_feed(&db, feed_id).unwrap().into_iter().find(|a| a.id == id).unwrap()
        };
        assert!(by_id(one).is_starred);
        assert!(by_id(one).is_read, "the star keeps the read flag");
        assert!(!by_id(two).is_starred, "the other article is untouched");
        assert!(!by_id(two).is_read);

        set_starred(&db, one, false).unwrap();
        assert!(!by_id(one).is_starred);
        assert!(by_id(one).is_read);
    }

    #[test]
    fn a_sync_upsert_keeps_is_read_and_is_starred() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false)]).unwrap();
        let id = get_articles_for_feed(&db, feed_id).unwrap()[0].id;
        mark_read(&db, id).unwrap();
        set_starred(&db, id, true).unwrap();

        let changed = Article { title: Some("New title".into()), ..make_article(feed_id, "g1", false) };
        upsert_articles(&db, &[changed]).unwrap();

        let stored = &get_articles_for_feed(&db, feed_id).unwrap()[0];
        assert_eq!(stored.title.as_deref(), Some("New title"), "the upsert did update the row");
        assert!(stored.is_read);
        assert!(stored.is_starred);
    }

    #[test]
    fn a_new_article_is_unread_and_unstarred() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        let flagged = Article { is_starred: true, ..make_article(feed_id, "g1", true) };

        upsert_articles(&db, &[flagged]).unwrap();

        let stored = &get_articles_for_feed(&db, feed_id).unwrap()[0];
        assert!(!stored.is_read);
        assert!(!stored.is_starred);
    }

    fn unread_ids(db: &Connection, feed_id: i64) -> Vec<i64> {
        get_articles_for_feed(db, feed_id).unwrap().into_iter().filter(|a| !a.is_read).map(|a| a.id).collect()
    }

    fn feed_with_articles(db: &Connection, count: usize) -> (i64, Vec<i64>) {
        let feed_id = insert_feed(db, "https://example.com/rss", None).unwrap();
        let articles: Vec<Article> = (0..count).map(|i| make_article(feed_id, &format!("g{i}"), false)).collect();
        upsert_articles(db, &articles).unwrap();
        let mut ids: Vec<i64> = get_articles_for_feed(db, feed_id).unwrap().into_iter().map(|a| a.id).collect();
        ids.sort();
        (feed_id, ids)
    }

    #[test]
    fn mark_read_ids_marks_the_ids_in_one_transaction_and_no_other_row() {
        let db = test_db();
        let (feed_id, ids) = feed_with_articles(&db, 4);
        let other = insert_feed(&db, "https://other.example/rss", None).unwrap();
        upsert_articles(&db, &[make_article(other, "o1", false)]).unwrap();

        mark_read_ids(&db, &[ids[1], ids[3]]).unwrap();

        assert_eq!(unread_ids(&db, feed_id), [ids[0], ids[2]]);
        assert_eq!(unread_ids(&db, other).len(), 1, "another feed is untouched");
    }

    #[test]
    fn mark_read_ids_rolls_back_the_whole_set_on_an_error() {
        let db = test_db();
        let (feed_id, ids) = feed_with_articles(&db, 3);
        db.execute_batch(&format!(
            "CREATE TRIGGER fail_last BEFORE UPDATE ON articles WHEN NEW.id = {} BEGIN SELECT RAISE(ABORT, 'x'); END;",
            ids[2]
        ))
        .unwrap();

        assert!(mark_read_ids(&db, &ids).is_err());

        assert_eq!(unread_ids(&db, feed_id), ids, "the earlier ids stay unread");
    }

    #[test]
    fn mark_read_ids_with_an_empty_list_changes_nothing() {
        let db = test_db();
        let (feed_id, ids) = feed_with_articles(&db, 2);

        mark_read_ids(&db, &[]).unwrap();

        assert_eq!(unread_ids(&db, feed_id), ids);
    }

    #[test]
    fn mark_read_ids_takes_a_set_longer_than_the_variable_limit() {
        let db = test_db();
        let (feed_id, mut ids) = feed_with_articles(&db, 40_000);
        let kept = ids.pop().unwrap();

        mark_read_ids(&db, &ids).unwrap();

        assert_eq!(unread_ids(&db, feed_id), [kept]);
    }

    #[test]
    fn mark_all_read_feed() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        let arts = vec![
            make_article(feed_id, "g1", false),
            make_article(feed_id, "g2", false),
        ];
        upsert_articles(&db, &arts).unwrap();
        super::mark_all_read_feed(&db, feed_id).unwrap();
        assert!(get_articles_for_feed(&db, feed_id)
            .unwrap()
            .iter()
            .all(|a| a.is_read));
    }

    #[test]
    fn mark_all_read_folder() {
        let db = test_db();
        let folder_id = insert_folder(&db, "Tech").unwrap();
        let feed1 = insert_feed(&db, "https://a.com/rss", Some(folder_id)).unwrap();
        let feed2 = insert_feed(&db, "https://b.com/rss", Some(folder_id)).unwrap();
        upsert_articles(&db, &[make_article(feed1, "a1", false)]).unwrap();
        upsert_articles(&db, &[make_article(feed2, "b1", false)]).unwrap();

        super::mark_all_read_folder(&db, folder_id).unwrap();
        assert!(get_articles_for_folder(&db, folder_id, 1)
            .unwrap()
            .iter()
            .all(|a| a.is_read));
    }

    /// The local source with a foldered and an unfiled feed, and a second source with one feed.
    /// Returns the second source id and the two feed ids in the local source.
    fn two_sources(db: &Connection) -> (i64, i64, i64) {
        let second = insert_source(db, SourceKind::Local, "Second").unwrap();
        let folder_id = insert_folder(db, "Tech").unwrap();
        let foldered = insert_feed(db, "https://a.com/rss", Some(folder_id)).unwrap();
        let unfiled = insert_feed(db, "https://b.com/rss", None).unwrap();
        let other = insert_feed_in_source(db, "https://c.com/rss", None, second).unwrap();
        upsert_articles(db, &[make_article(foldered, "a1", false)]).unwrap();
        upsert_articles(db, &[make_article(unfiled, "b1", false)]).unwrap();
        upsert_articles(db, &[make_article(other, "c1", false)]).unwrap();
        (second, foldered, unfiled)
    }

    #[test]
    fn removing_a_feed_deletes_its_articles_starred_ones_included() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false), make_article(feed_id, "g2", false)]).unwrap();
        let first = get_articles_for_feed(&db, feed_id).unwrap()[0].id;
        set_starred(&db, first, true).unwrap();

        delete_feed(&db, feed_id).unwrap();

        let left: i64 = db.query_row("SELECT COUNT(*) FROM articles", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn removing_a_source_deletes_its_feeds_and_their_starred_articles() {
        let db = test_db();
        let (second, foldered, _) = two_sources(&db);
        let other = get_articles_for_source(&db, second).unwrap()[0].id;
        set_starred(&db, other, true).unwrap();

        delete_source(&db, second).unwrap();

        let left: i64 = db
            .query_row("SELECT COUNT(*) FROM articles WHERE id = ?1", params![other], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(get_articles_for_feed(&db, foldered).unwrap().len(), 1, "the local source is untouched");
    }

    #[test]
    fn starred_count_for_feed_and_for_source_count_only_starred_articles() {
        let db = test_db();
        let (second, foldered, unfiled) = two_sources(&db);
        upsert_articles(&db, &[make_article(foldered, "a2", false), make_article(foldered, "a3", true)]).unwrap();
        for a in get_articles_for_feed(&db, foldered).unwrap() {
            if a.guid != "a2" {
                set_starred(&db, a.id, true).unwrap();
            }
        }
        let other = get_articles_for_source(&db, second).unwrap()[0].id;
        set_starred(&db, other, true).unwrap();
        let in_unfiled = get_articles_for_feed(&db, unfiled).unwrap()[0].id;
        set_starred(&db, in_unfiled, true).unwrap();

        assert_eq!(starred_count_for_feed(&db, foldered).unwrap(), 2);
        assert_eq!(starred_count_for_feed(&db, unfiled).unwrap(), 1);
        assert_eq!(starred_count_for_source(&db, 1).unwrap(), 3);
        assert_eq!(starred_count_for_source(&db, second).unwrap(), 1);
    }

    /// Two feeds with four articles: `a` is read and starred, `b` unread and starred, `c` unread and `d` read.
    /// Returns the feeds and the ids in that order.
    fn starred_fixture(db: &Connection) -> (i64, i64, [i64; 4]) {
        let one = insert_feed(db, "https://one.example/rss", None).unwrap();
        let two = insert_feed(db, "https://two.example/rss", None).unwrap();
        let dated = |feed, guid: &str, day: &str, read| Article {
            published_at: Some(at(&format!("2026-06-{day}T10:00:00Z"))),
            ..make_article(feed, guid, read)
        };
        upsert_articles(db, &[dated(one, "a", "09", false), dated(one, "c", "10", false)]).unwrap();
        upsert_articles(db, &[dated(two, "b", "08", false), dated(two, "d", "11", false)]).unwrap();
        let id = |feed, guid: &str| {
            get_articles_for_feed(db, feed).unwrap().into_iter().find(|a| a.guid == guid).unwrap().id
        };
        let ids = [id(one, "a"), id(two, "b"), id(one, "c"), id(two, "d")];
        mark_read(db, ids[0]).unwrap();
        mark_read(db, ids[3]).unwrap();
        set_starred(db, ids[0], true).unwrap();
        set_starred(db, ids[1], true).unwrap();
        (one, two, ids)
    }

    #[test]
    fn starred_articles_are_listed_unread_first_then_by_date_from_every_feed() {
        let db = test_db();
        let (_, _, [a, b, ..]) = starred_fixture(&db);

        let listed: Vec<i64> = get_starred_articles(&db, &[]).unwrap().iter().map(|x| x.id).collect();

        assert_eq!(listed, [b, a], "the unread one first, from the other feed, then the read one");
    }

    #[test]
    fn get_starred_articles_with_extra_ids_returns_starred_and_those_articles_in_one_order() {
        let db = test_db();
        let (_, _, [a, b, c, d]) = starred_fixture(&db);

        let listed: Vec<i64> = get_starred_articles(&db, &[d, a, c]).unwrap().iter().map(|x| x.id).collect();

        assert_eq!(listed, [c, b, d, a], "unread by date, then read by date, and `a` once");
    }

    #[test]
    fn unread_count_starred_counts_unread_starred_articles_only() {
        let db = test_db();
        let (_, _, [a, b, c, _]) = starred_fixture(&db);
        assert_eq!(unread_count_starred(&db).unwrap(), 1, "only `b`: `a` is read and `c` is unstarred");

        set_starred(&db, c, true).unwrap();
        assert_eq!(unread_count_starred(&db).unwrap(), 2);
        mark_read(&db, b).unwrap();
        mark_read(&db, c).unwrap();
        assert_eq!(unread_count_starred(&db).unwrap(), 0);
        set_starred(&db, a, false).unwrap();
        assert_eq!(unread_count_starred(&db).unwrap(), 0);
    }

    #[test]
    fn mark_all_read_starred_marks_the_starred_articles_and_those_of_also_only() {
        let db = test_db();
        let (one, two, [_, b, c, d]) = starred_fixture(&db);
        let other = insert_feed(&db, "https://three.example/rss", None).unwrap();
        upsert_articles(&db, &[make_article(other, "e", false)]).unwrap();
        let e = get_articles_for_feed(&db, other).unwrap()[0].id;
        db.execute("UPDATE articles SET is_read = 0 WHERE id = ?1", params![d]).unwrap();

        mark_all_read_starred(&db, &[c]).unwrap();

        let read = |feed, id| get_articles_for_feed(&db, feed).unwrap().into_iter().find(|a| a.id == id).unwrap().is_read;
        assert!(read(two, b), "starred");
        assert!(read(one, c), "in also");
        assert!(!read(two, d), "unstarred and not in also");
        assert!(!read(other, e), "another feed, unstarred");
    }

    #[test]
    fn articles_for_source_lists_every_feed_of_the_source() {
        let db = test_db();
        let (second, foldered, unfiled) = two_sources(&db);

        let local = get_articles_for_source(&db, 1).unwrap();
        let mut feeds: Vec<i64> = local.iter().map(|a| a.feed_id).collect();
        feeds.sort();
        assert_eq!(feeds, [foldered, unfiled]);
        assert_eq!(get_articles_for_source(&db, second).unwrap().len(), 1);
    }

    #[test]
    fn articles_for_source_lists_unread_first() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://a.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "a", false), make_article(feed_id, "b", false)])
            .unwrap();
        let first = get_articles_for_source(&db, 1).unwrap()[0].id;
        mark_read(&db, first).unwrap();

        let result = get_articles_for_source(&db, 1).unwrap();
        assert!(!result[0].is_read);
        assert!(result[1].is_read);
    }

    #[test]
    fn mark_all_read_source_stays_in_its_source() {
        let db = test_db();
        let (second, _, _) = two_sources(&db);

        super::mark_all_read_source(&db, 1).unwrap();

        assert!(get_articles_for_source(&db, 1).unwrap().iter().all(|a| a.is_read));
        assert!(get_articles_for_source(&db, second).unwrap().iter().all(|a| !a.is_read));
    }

    #[test]
    fn first_unread_article_returns_none_when_all_read() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        upsert_articles(&db, &[make_article(feed_id, "g1", false)]).unwrap();
        let article_id = get_articles_for_feed(&db, feed_id).unwrap()[0].id;
        mark_read(&db, article_id).unwrap();
        assert_eq!(first_unread_article(&db, feed_id).unwrap(), None);
    }

    #[test]
    fn unread_count_accurate() {
        let db = test_db();
        let feed_id = insert_feed(&db, "https://example.com/rss", None).unwrap();
        let arts = vec![
            make_article(feed_id, "g1", false),
            make_article(feed_id, "g2", false),
            make_article(feed_id, "g3", false),
        ];
        upsert_articles(&db, &arts).unwrap();
        let article_id = get_articles_for_feed(&db, feed_id).unwrap()[0].id;
        mark_read(&db, article_id).unwrap(); // mark one read
        assert_eq!(unread_count_for_feed(&db, feed_id).unwrap(), 2);
    }

    #[test]
    fn folder_expand_state_defaults_to_true() {
        let db = test_db();
        let folder_id = insert_folder(&db, "Tech").unwrap();
        assert!(get_folder_expanded(&db, folder_id).unwrap());
    }

    #[test]
    fn folder_expand_state_persists() {
        let db = test_db();
        let folder_id = insert_folder(&db, "Tech").unwrap();
        set_folder_expanded(&db, folder_id, false).unwrap();
        assert!(!get_folder_expanded(&db, folder_id).unwrap());
        set_folder_expanded(&db, folder_id, true).unwrap();
        assert!(get_folder_expanded(&db, folder_id).unwrap());
    }

    fn folder_of(db: &Connection, feed_id: i64) -> Option<i64> {
        get_feeds(db).unwrap().into_iter().find(|f| f.id == feed_id).unwrap().folder_id
    }

    #[test]
    fn set_feed_folder_moves_a_feed_into_a_folder_and_out_to_none() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let tech = insert_folder(&db, "Tech").unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();

        set_feed_folder(&db, feed, Some(tech)).unwrap();
        assert_eq!(folder_of(&db, feed), Some(tech));
        set_feed_folder(&db, feed, None).unwrap();
        assert_eq!(folder_of(&db, feed), None);
        set_feed_folder(&db, feed, Some(news)).unwrap();
        assert_eq!(folder_of(&db, feed), Some(news));
    }

    #[test]
    fn set_feed_folder_writes_no_other_column() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let tech = insert_folder(&db, "Tech").unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();
        update_feed_meta(
            &db,
            feed,
            &FeedMetaUpdate {
                title: Some("A".into()),
                site_url: Some("https://a.example".into()),
                etag: Some("e".into()),
                last_modified: Some("m".into()),
                last_fetched_at: Some("2026-06-10T12:00:00+00:00".into()),
            },
        )
        .unwrap();
        db.execute("UPDATE feeds SET position = 4 WHERE id = ?1", params![feed]).unwrap();
        set_feed_icon(&db, feed, "https://a.example/rss", Some(&[1, 2, 3]), at("2026-06-10T12:00:00Z")).unwrap();
        upsert_articles(&db, &[make_article(feed, "g1", false), make_article(feed, "g2", true)]).unwrap();
        let articles = get_articles_for_feed(&db, feed).unwrap();
        type Columns = (Vec<Feed>, Option<String>, Vec<(i64, Vec<u8>)>);
        let columns = |db: &Connection| -> Columns {
            let fetched = db
                .query_row("SELECT last_fetched_at FROM feeds WHERE id = ?1", params![feed], |r| r.get(0))
                .unwrap();
            let mut feeds = get_feeds(db).unwrap();
            feeds[0].folder_id = None;
            (feeds, fetched, get_feed_icons(db).unwrap())
        };
        let before = columns(&db);

        set_feed_folder(&db, feed, Some(tech)).unwrap();

        assert_eq!(columns(&db), before);
        assert_eq!(get_articles_for_feed(&db, feed).unwrap(), articles);
    }

    #[test]
    fn set_feed_folder_refuses_a_folder_of_another_source_and_changes_nothing() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let second = insert_source(&db, SourceKind::Local, "Second").unwrap();
        let foreign = insert_folder_in_source(&db, "Other", second).unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();

        assert!(set_feed_folder(&db, feed, Some(foreign)).is_err());

        assert_eq!(folder_of(&db, feed), Some(news));
    }

    #[test]
    fn set_feed_folder_with_an_unknown_feed_or_folder_is_an_error_and_changes_nothing() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();

        assert!(set_feed_folder(&db, feed, Some(news + 100)).is_err());
        assert_eq!(folder_of(&db, feed), Some(news));
        assert!(set_feed_folder(&db, feed + 100, Some(news)).is_err());
        assert!(set_feed_folder(&db, feed + 100, None).is_err());
        assert_eq!(get_feeds(&db).unwrap().len(), 1);
        assert_eq!(folder_of(&db, feed), Some(news));
    }

    #[test]
    fn an_import_of_a_stored_url_does_not_undo_a_move() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let tech = insert_folder(&db, "Tech").unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();
        set_feed_folder(&db, feed, Some(tech)).unwrap();

        let again = insert_feed_in_source(&db, "https://a.example/rss", Some(news), 1).unwrap();

        assert_eq!(again, feed);
        assert_eq!(folder_of(&db, feed), Some(tech));
    }

    #[test]
    fn a_feed_meta_update_from_a_sync_keeps_the_folder() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let tech = insert_folder(&db, "Tech").unwrap();
        let feed = insert_feed(&db, "https://a.example/rss", Some(news)).unwrap();
        set_feed_folder(&db, feed, Some(tech)).unwrap();

        update_feed_meta(&db, feed, &FeedMetaUpdate { title: Some("A".into()), ..Default::default() }).unwrap();

        assert_eq!(folder_of(&db, feed), Some(tech));
    }

    #[test]
    fn a_moved_feed_sits_by_position_then_id_among_the_feeds_of_its_new_folder() {
        let db = test_db();
        let news = insert_folder(&db, "News").unwrap();
        let tech = insert_folder(&db, "Tech").unwrap();
        let ids: Vec<i64> = (0..3)
            .map(|i| insert_feed(&db, &format!("https://{i}.example/rss"), Some(tech)).unwrap())
            .collect();
        let moved = insert_feed(&db, "https://m.example/rss", Some(news)).unwrap();
        assert!(ids[0] < ids[1] && ids[1] < ids[2] && ids[2] < moved);
        db.execute("UPDATE feeds SET position = 1 WHERE id = ?1", params![ids[2]]).unwrap();

        set_feed_folder(&db, moved, Some(tech)).unwrap();

        let in_tech: Vec<i64> =
            get_feeds(&db).unwrap().into_iter().filter(|f| f.folder_id == Some(tech)).map(|f| f.id).collect();
        assert_eq!(in_tech, [ids[0], ids[1], moved, ids[2]]);
    }

    /// A store with a Local feed, and a FreshRSS account with a folder, a feed and an article.
    fn store_with_account() -> (crate::db::SqliteStore, i64) {
        let store = crate::db::SqliteStore::open_in_memory().unwrap();
        store.insert_feed("https://local.example/feed", None).unwrap();
        let source = store.add_freshrss_account("https://rss.example.com", "user", "token").unwrap();
        let folder = store.insert_folder_in_source("News", source).unwrap();
        let feed = store.insert_feed_in_source("https://remote.example/feed", Some(folder), source).unwrap();
        store
            .upsert_articles(&[Article {
                id: 0,
                feed_id: feed,
                guid: "g".into(),
                title: None,
                link: None,
                body: None,
                published_at: None,
                is_read: false,
                is_starred: true,
            }])
            .unwrap();
        (store, source)
    }

    fn urls(feeds: Vec<Feed>) -> Vec<String> {
        feeds.into_iter().map(|f| f.url).collect()
    }

    #[test]
    fn an_account_is_a_freshrss_source_with_its_login() {
        let (store, source) = store_with_account();
        let sources = store.get_sources().unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!((sources[1].id, &sources[1].kind, sources[1].name.as_str()), (source, &SourceKind::FreshRss, "FreshRSS"));
        let account = store.get_freshrss_account().unwrap().expect("an account");
        assert_eq!(account.source_id, source);
        assert_eq!(account.server_url, "https://rss.example.com");
        assert_eq!((account.username.as_str(), account.auth_token.as_str()), ("user", "token"));

        assert!(store.add_freshrss_account("https://other.example.com", "u", "t").is_err());
        assert_eq!(store.get_sources().unwrap().len(), 2, "no source stays without a login");

        assert!(store.set_freshrss_token(source, "new").unwrap());
        assert_eq!(store.get_freshrss_account().unwrap().unwrap().auth_token, "new");
        assert!(!store.set_freshrss_token(source + 1, "lost").unwrap());
    }

    #[test]
    fn the_local_feeds_leave_out_the_freshrss_feeds() {
        let (store, _) = store_with_account();
        assert_eq!(urls(store.get_local_feeds().unwrap()), ["https://local.example/feed"]);
        assert_eq!(store.get_feeds().unwrap().len(), 2);
    }

    #[test]
    fn delete_source_removes_the_data_and_the_login_of_the_source() {
        let (store, source) = store_with_account();

        store.delete_source(source).unwrap();

        assert!(store.get_freshrss_account().unwrap().is_none());
        assert_eq!(urls(store.get_feeds().unwrap()), ["https://local.example/feed"]);
        assert!(store.get_folders().unwrap().is_empty());
        assert!(store.get_starred_articles(&[]).unwrap().is_empty());
        assert_eq!(store.get_sources().unwrap().len(), 1);
    }

    #[test]
    fn an_account_that_cannot_be_saved_leaves_no_source() {
        let store = crate::db::SqliteStore::open_in_memory().unwrap();
        store
            .conn
            .execute_batch(
                "CREATE TRIGGER fail BEFORE INSERT ON freshrss_accounts BEGIN SELECT RAISE(ABORT, 'no'); END;",
            )
            .unwrap();

        assert!(store.add_freshrss_account("https://rss.example.com", "u", "t").is_err());

        assert_eq!(store.get_sources().unwrap().len(), 1);
    }

    #[test]
    fn a_source_that_cannot_be_deleted_keeps_its_data() {
        let (store, source) = store_with_account();
        let before = (urls(store.get_feeds().unwrap()), store.get_folders().unwrap().len());
        store
            .conn
            .execute_batch("CREATE TRIGGER fail BEFORE DELETE ON sources BEGIN SELECT RAISE(ABORT, 'no'); END;")
            .unwrap();

        assert!(store.delete_source(source).is_err());

        assert_eq!((urls(store.get_feeds().unwrap()), store.get_folders().unwrap().len()), before);
    }
}

use anyhow::Context;
use rusqlite::{params, Connection};

use crate::model::{Article, Feed, Folder, UNFILED_FOLDER_ID};
use crate::store::FeedMetaUpdate;

// ── Folders ──────────────────────────────────────────────────────────────────

pub fn get_folders(conn: &Connection) -> anyhow::Result<Vec<Folder>> {
    let mut stmt = conn
        .prepare("SELECT id, name, position FROM folders ORDER BY position, id")
        .context("prepare get_folders")?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                name: r.get(1)?,
                position: r.get(2)?,
            })
        })
        .context("query get_folders")?;
    rows.collect::<Result<_, _>>().context("collect folders")
}

pub fn insert_folder(conn: &Connection, name: &str) -> anyhow::Result<i64> {
    conn.execute("INSERT INTO folders (name) VALUES (?1)", params![name])
        .context("insert_folder")?;
    Ok(conn.last_insert_rowid())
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
    let mut stmt = conn
        .prepare(
            "SELECT id, folder_id, url, title, site_url, etag, last_modified, feedly_id, position
             FROM feeds ORDER BY position, id",
        )
        .context("prepare get_feeds")?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Feed {
                id: r.get(0)?,
                folder_id: r.get(1)?,
                url: r.get(2)?,
                title: r.get(3)?,
                site_url: r.get(4)?,
                etag: r.get(5)?,
                last_modified: r.get(6)?,
                feedly_id: r.get(7)?,
                position: r.get(8)?,
            })
        })
        .context("query get_feeds")?;
    rows.collect::<Result<_, _>>().context("collect feeds")
}

pub fn insert_feed(
    conn: &Connection,
    url: &str,
    folder_id: Option<i64>,
) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO feeds (url, folder_id) VALUES (?1, ?2)",
        params![url, folder_id],
    )
    .context("insert_feed")?;
    Ok(conn.last_insert_rowid())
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
    use chrono::DateTime;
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
        feedly_entry_id: None,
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
) -> anyhow::Result<Vec<Article>> {
    // The synthetic "Unfiled" folder uses UNFILED_FOLDER_ID; its feeds have folder_id IS NULL.
    let sql = if folder_id == UNFILED_FOLDER_ID {
        format!(
            "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
             JOIN feeds f ON f.id = a.feed_id
             WHERE f.folder_id IS NULL
             ORDER BY a.is_read ASC, a.published_at DESC"
        )
    } else {
        format!(
            "SELECT {ARTICLE_COLUMNS_PREFIXED} FROM articles a
             JOIN feeds f ON f.id = a.feed_id
             WHERE f.folder_id = ?1
             ORDER BY a.is_read ASC, a.published_at DESC"
        )
    };
    let mut stmt = conn
        .prepare(&sql)
        .context("prepare get_articles_for_folder")?;
    let rows = if folder_id == UNFILED_FOLDER_ID {
        stmt.query_map([], row_to_article)
    } else {
        stmt.query_map(params![folder_id], row_to_article)
    }
    .context("query articles for folder")?;
    rows.collect::<Result<_, _>>().context("collect articles")
}

const ARTICLE_COLUMNS_PREFIXED: &str =
    "a.id, a.feed_id, a.guid, a.title, a.link, a.summary, a.published_at, a.is_read, a.is_starred";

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

pub fn first_unread_article(
    conn: &Connection,
    feed_id: i64,
) -> anyhow::Result<Option<i64>> {
    let mut stmt = conn
        .prepare(
            "SELECT id FROM articles
             WHERE feed_id = ?1 AND is_read = 0
             ORDER BY published_at DESC
             LIMIT 1",
        )
        .context("prepare first_unread_article")?;
    let mut rows = stmt
        .query_map(params![feed_id], |r| r.get(0))
        .context("query first_unread_article")?;
    Ok(rows.next().transpose().context("read first_unread_article row")?)
}

pub fn unread_count_for_feed(conn: &Connection, feed_id: i64) -> anyhow::Result<i32> {
    conn.query_row(
        "SELECT COUNT(*) FROM articles WHERE feed_id = ?1 AND is_read = 0",
        params![feed_id],
        |r| r.get(0),
    )
    .context("unread_count_for_feed")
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
            feedly_entry_id: None,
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
        assert!(get_articles_for_folder(&db, folder_id)
            .unwrap()
            .iter()
            .all(|a| a.is_read));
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
}

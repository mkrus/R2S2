use anyhow::Context;
use rusqlite::Connection;

pub fn run_migrations(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys = ON;")
        .context("enable WAL and foreign keys")?;

    let version: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .context("read user_version")?;

    if version < 1 {
        migrate_v1(conn)?;
    }
    if version < 2 {
        migrate_v2(conn)?;
    }
    if version < 3 {
        migrate_v3(conn)?;
    }
    if version < 4 {
        migrate_v4(conn)?;
    }

    Ok(())
}

fn migrate_v1(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE folders (
            id       INTEGER PRIMARY KEY,
            name     TEXT    NOT NULL,
            position INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE feeds (
            id              INTEGER PRIMARY KEY,
            folder_id       INTEGER REFERENCES folders(id) ON DELETE SET NULL,
            url             TEXT    NOT NULL UNIQUE,
            title           TEXT,
            site_url        TEXT,
            etag            TEXT,
            last_modified   TEXT,
            last_fetched_at TEXT,
            feedly_id       TEXT,
            position        INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE articles (
            id           INTEGER PRIMARY KEY,
            feed_id      INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
            guid         TEXT    NOT NULL,
            title        TEXT,
            link         TEXT,
            summary      TEXT,
            published_at TEXT,
            is_read      INTEGER NOT NULL DEFAULT 0,
            is_starred   INTEGER NOT NULL DEFAULT 0,
            UNIQUE(feed_id, guid)
        );

        CREATE TABLE folder_expand_state (
            folder_id INTEGER PRIMARY KEY REFERENCES folders(id) ON DELETE CASCADE,
            expanded  INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE ui_state (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        ",
    )
    .context("create v1 schema")?;

    conn.execute_batch("PRAGMA user_version = 1;")
        .context("set user_version")?;

    Ok(())
}

fn migrate_v2(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS sources (
            id               INTEGER PRIMARY KEY,
            kind             TEXT    NOT NULL CHECK (kind IN ('local', 'feedly')),
            name             TEXT    NOT NULL,
            access_token     TEXT,
            refresh_token    TEXT,
            token_expires_at TEXT,
            feedly_user_id   TEXT,
            expanded         INTEGER NOT NULL DEFAULT 1
        );

        INSERT OR IGNORE INTO sources (id, kind, name) VALUES (1, 'local', 'Local');
        ",
    )
    .context("create v2 schema: sources table")?;

    // ALTER TABLE ADD COLUMN is not idempotent in SQLite; check first.
    let folders_has_source_id: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('folders') WHERE name='source_id'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        > 0;
    if !folders_has_source_id {
        conn.execute_batch(
            "ALTER TABLE folders ADD COLUMN source_id INTEGER NOT NULL DEFAULT 1;",
        )
        .context("create v2 schema: folders.source_id")?;
    }

    let feeds_has_source_id: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('feeds') WHERE name='source_id'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        > 0;
    if !feeds_has_source_id {
        conn.execute_batch(
            "ALTER TABLE feeds ADD COLUMN source_id INTEGER NOT NULL DEFAULT 1;",
        )
        .context("create v2 schema: feeds.source_id")?;
    }

    conn.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_folders_source_id ON folders(source_id);
        CREATE INDEX IF NOT EXISTS idx_feeds_source_id   ON feeds(source_id);
        ",
    )
    .context("create v2 schema: indexes")?;

    conn.execute_batch("PRAGMA user_version = 2;")
        .context("set user_version")?;

    Ok(())
}

/// Delete the Feedly sources with their folders and feeds, and drop the Feedly columns.
/// The articles and the folder expand states go through their foreign key cascades.
/// `sources` is built again, because a CHECK constraint changes only that way.
fn migrate_v3(conn: &Connection) -> anyhow::Result<()> {
    let tx = conn.unchecked_transaction().context("begin v3")?;
    tx.execute_batch(
        "
        DELETE FROM feeds   WHERE source_id IN (SELECT id FROM sources WHERE kind = 'feedly');
        DELETE FROM folders WHERE source_id IN (SELECT id FROM sources WHERE kind = 'feedly');

        CREATE TABLE sources_v3 (
            id       INTEGER PRIMARY KEY,
            kind     TEXT    NOT NULL CHECK (kind IN ('local')),
            name     TEXT    NOT NULL,
            expanded INTEGER NOT NULL DEFAULT 1
        );
        INSERT INTO sources_v3 (id, kind, name, expanded)
            SELECT id, kind, name, expanded FROM sources WHERE kind = 'local';
        DROP TABLE sources;
        ALTER TABLE sources_v3 RENAME TO sources;

        ALTER TABLE feeds DROP COLUMN feedly_id;

        PRAGMA user_version = 3;
        ",
    )
    .context("migrate to v3: remove the Feedly sources and columns")?;
    tx.commit().context("commit v3")
}

/// Add the feed icon and the time of its last attempt.
/// Both columns are `NULL` on an existing feed, and no other value changes.
fn migrate_v4(conn: &Connection) -> anyhow::Result<()> {
    let tx = conn.unchecked_transaction().context("begin v4")?;
    tx.execute_batch(
        "
        ALTER TABLE feeds ADD COLUMN icon BLOB;
        ALTER TABLE feeds ADD COLUMN icon_attempted_at TEXT;

        PRAGMA user_version = 4;
        ",
    )
    .context("migrate to v4: add the feed icon columns")?;
    tx.commit().context("commit v4")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        run_migrations(&db).unwrap();
        db
    }

    #[test]
    fn migration_creates_all_tables() {
        let db = open();
        let tables: Vec<String> = {
            let mut stmt = db
                .prepare(
                    "SELECT name FROM sqlite_master WHERE type='table' ORDER BY name",
                )
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert!(tables.contains(&"folders".to_string()));
        assert!(tables.contains(&"feeds".to_string()));
        assert!(tables.contains(&"articles".to_string()));
        assert!(tables.contains(&"folder_expand_state".to_string()));
        assert!(tables.contains(&"ui_state".to_string()));
    }

    #[test]
    fn migration_is_idempotent() {
        let db = Connection::open_in_memory().unwrap();
        run_migrations(&db).unwrap();
        run_migrations(&db).unwrap(); // second run must not fail
    }

    #[test]
    fn foreign_keys_are_enabled() {
        let db = open();
        let fk: i32 = db
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
    }

    #[test]
    fn migration_v2_creates_sources_table() {
        let db = open();
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM sources WHERE id = 1 AND kind = 'local'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn existing_folders_and_feeds_get_source_id_1() {
        let db = open();
        // Insert a folder and feed
        db.execute("INSERT INTO folders (name) VALUES ('Test')", []).unwrap();
        let folder_id: i64 = db.query_row("SELECT id FROM folders WHERE name='Test'", [], |r| r.get(0)).unwrap();
        db.execute("INSERT INTO feeds (folder_id, url) VALUES (?1, 'https://example.com/rss')", [folder_id]).unwrap();
        // Verify source_id was set by default
        let src: i64 = db.query_row("SELECT source_id FROM folders WHERE name='Test'", [], |r| r.get(0)).unwrap();
        assert_eq!(src, 1);
        let src: i64 = db.query_row("SELECT source_id FROM feeds WHERE url='https://example.com/rss'", [], |r| r.get(0)).unwrap();
        assert_eq!(src, 1);
    }

    fn version(db: &Connection) -> u32 {
        db.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn ids(db: &Connection, sql: &str) -> Vec<i64> {
        let mut stmt = db.prepare(sql).unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    fn columns(db: &Connection, table: &str) -> Vec<String> {
        let mut stmt = db
            .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap();
        stmt.query_map([table], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    /// A version 2 database with a local folder, feed and article,
    /// and a Feedly source with its tokens and a folder, feed and article of its own.
    fn v2_with_a_feedly_source() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_v1(&db).unwrap();
        migrate_v2(&db).unwrap();
        db.execute_batch(
            "
            INSERT INTO sources (id, kind, name, access_token, refresh_token, token_expires_at, feedly_user_id)
                VALUES (2, 'feedly', 'Feedly', 'access', 'refresh', '2026-01-01T00:00:00Z', 'user');
            INSERT INTO folders (id, name, source_id) VALUES (10, 'Local', 1), (20, 'Feedly', 2);
            INSERT INTO folder_expand_state (folder_id, expanded) VALUES (10, 0), (20, 0);
            INSERT INTO feeds (id, folder_id, url, source_id, feedly_id) VALUES
                (100, 10, 'https://a.example/feed', 1, NULL),
                (200, 20, 'https://b.example/feed', 2, 'feed/b');
            INSERT INTO articles (feed_id, guid) VALUES (100, 'a1'), (200, 'b1');
            ",
        )
        .unwrap();
        db
    }

    #[test]
    fn each_step_sets_its_own_version() {
        let db = Connection::open_in_memory().unwrap();
        migrate_v1(&db).unwrap();
        assert_eq!(version(&db), 1);
        migrate_v2(&db).unwrap();
        assert_eq!(version(&db), 2);
        migrate_v3(&db).unwrap();
        assert_eq!(version(&db), 3);
        migrate_v4(&db).unwrap();
        assert_eq!(version(&db), 4);
    }

    #[test]
    fn v3_deletes_each_feedly_source_with_its_data() {
        let db = v2_with_a_feedly_source();
        run_migrations(&db).unwrap();
        assert_eq!(ids(&db, "SELECT id FROM sources ORDER BY id"), [1]);
        assert_eq!(ids(&db, "SELECT id FROM folders ORDER BY id"), [10]);
        assert_eq!(
            ids(
                &db,
                "SELECT folder_id FROM folder_expand_state ORDER BY folder_id"
            ),
            [10]
        );
        assert_eq!(ids(&db, "SELECT id FROM feeds ORDER BY id"), [100]);
        assert_eq!(
            ids(&db, "SELECT feed_id FROM articles ORDER BY feed_id"),
            [100]
        );
        let local: (String, String, i64) = db
            .query_row("SELECT kind, name, expanded FROM sources", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(local, ("local".to_string(), "Local".to_string(), 1));
    }

    #[test]
    fn no_database_keeps_a_feedly_column_or_source() {
        for db in [
            v2_with_a_feedly_source(),
            Connection::open_in_memory().unwrap(),
        ] {
            run_migrations(&db).unwrap();
            assert_eq!(version(&db), 4);
            assert_eq!(columns(&db, "sources"), ["id", "kind", "name", "expanded"]);
            assert!(!columns(&db, "feeds").iter().any(|c| c == "feedly_id"));
            assert!(
                db.execute(
                    "INSERT INTO sources (kind, name) VALUES ('feedly', 'F')",
                    []
                )
                .is_err()
            );
        }
    }

    #[test]
    fn a_failed_v3_changes_nothing() {
        let db = v2_with_a_feedly_source();
        // An index on the column makes its drop fail, after the deletes.
        db.execute_batch("CREATE INDEX feeds_feedly_id ON feeds(feedly_id);")
            .unwrap();
        assert!(run_migrations(&db).is_err());
        assert_eq!(version(&db), 2);
        assert_eq!(ids(&db, "SELECT id FROM sources ORDER BY id"), [1, 2]);
        assert_eq!(ids(&db, "SELECT id FROM feeds ORDER BY id"), [100, 200]);
        assert!(columns(&db, "sources").iter().any(|c| c == "access_token"));
    }

    /// A version 3 database with two feeds that hold every kind of value.
    fn v3_with_feeds() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_v1(&db).unwrap();
        migrate_v2(&db).unwrap();
        migrate_v3(&db).unwrap();
        db.execute_batch(
            "
            INSERT INTO folders (id, name, source_id) VALUES (10, 'Tech', 1);
            INSERT INTO feeds (id, folder_id, url, title, site_url, etag, last_modified, last_fetched_at, position)
                VALUES (100, 10, 'https://a.example/feed', 'A', 'https://a.example/', 'e1', 'lm1', '2026-12-01T00:00:00+00:00', 3),
                       (200, NULL, 'https://b.example/feed', NULL, NULL, NULL, NULL, NULL, 0);
            INSERT INTO articles (feed_id, guid, title) VALUES (100, 'a1', 'T');
            ",
        )
        .unwrap();
        db
    }

    type FeedValues = (i64, Option<i64>, String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i64);

    fn feed_values(db: &Connection) -> Vec<FeedValues> {
        let mut stmt = db
            .prepare(
                "SELECT id, folder_id, url, title, site_url, etag, last_modified, last_fetched_at, position
                 FROM feeds ORDER BY id",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
            ))
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    #[test]
    fn v4_adds_the_icon_columns_and_keeps_every_value() {
        let db = v3_with_feeds();
        let before = feed_values(&db);
        run_migrations(&db).unwrap();
        assert_eq!(version(&db), 4);
        let cols = columns(&db, "feeds");
        assert!(cols.iter().any(|c| c == "icon"));
        assert!(cols.iter().any(|c| c == "icon_attempted_at"));
        assert_eq!(feed_values(&db), before);
        let nulls: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM feeds WHERE icon IS NULL AND icon_attempted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nulls, 2);
        assert_eq!(ids(&db, "SELECT feed_id FROM articles"), [100]);
    }

    #[test]
    fn a_failed_v4_leaves_version_3_and_no_icon_column() {
        let db = v3_with_feeds();
        // The second column exists, so the first ALTER passes and the second fails.
        db.execute_batch("ALTER TABLE feeds ADD COLUMN icon_attempted_at TEXT;")
            .unwrap();
        assert!(run_migrations(&db).is_err());
        assert_eq!(version(&db), 3);
        assert!(!columns(&db, "feeds").iter().any(|c| c == "icon"));
    }

    #[test]
    fn a_second_run_changes_nothing_and_a_new_database_reaches_version_4() {
        let db = v3_with_feeds();
        run_migrations(&db).unwrap();
        let before = feed_values(&db);
        run_migrations(&db).unwrap();
        assert_eq!(version(&db), 4);
        assert_eq!(feed_values(&db), before);
        assert_eq!(columns(&db, "feeds").iter().filter(|c| *c == "icon").count(), 1);

        let fresh = open();
        assert_eq!(version(&fresh), 4);
    }
}

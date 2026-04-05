use anyhow::Context;
use rusqlite::Connection;

const CURRENT_VERSION: u32 = 2;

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

    conn.execute_batch(&format!("PRAGMA user_version = {CURRENT_VERSION};"))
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

    conn.execute_batch(&format!("PRAGMA user_version = {CURRENT_VERSION};"))
        .context("set user_version")?;

    Ok(())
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
}

use anyhow::Context;
use rusqlite::{params, Connection};

pub fn save(conn: &Connection, key: &str, value: &str) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .context("session::save")?;
    Ok(())
}

pub fn load(conn: &Connection, key: &str) -> anyhow::Result<Option<String>> {
    let result = conn.query_row(
        "SELECT value FROM ui_state WHERE key = ?1",
        params![key],
        |r| r.get(0),
    );
    match result {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e).context("session::load"),
    }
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

    #[test]
    fn save_and_load() {
        let db = test_db();
        save(&db, "active_feed", "42").unwrap();
        assert_eq!(load(&db, "active_feed").unwrap(), Some("42".to_string()));
    }

    #[test]
    fn load_missing_key_returns_none() {
        let db = test_db();
        assert_eq!(load(&db, "nonexistent").unwrap(), None);
    }

    #[test]
    fn save_overwrites_existing() {
        let db = test_db();
        save(&db, "k", "old").unwrap();
        save(&db, "k", "new").unwrap();
        assert_eq!(load(&db, "k").unwrap(), Some("new".to_string()));
    }
}

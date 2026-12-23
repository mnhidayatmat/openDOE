use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

pub struct Store(Mutex<Connection>);

#[derive(Serialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub updated: i64,
}

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn init(conn: Connection) -> anyhow::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(8)))),
                name TEXT NOT NULL,
                updated INTEGER NOT NULL DEFAULT (unixepoch()),
                body TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        Ok(Self(Mutex::new(conn)))
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> rusqlite::Result<Vec<Summary>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, name, updated FROM projects ORDER BY updated DESC, rowid DESC")?;
        let rows = stmt.query_map([], |r| Ok(Summary { id: r.get(0)?, name: r.get(1)?, updated: r.get(2)? }))?;
        rows.collect()
    }

    pub fn create(&self, body: &Value) -> rusqlite::Result<String> {
        self.conn().query_row(
            "INSERT INTO projects (name, body) VALUES (?1, ?2) RETURNING id",
            params![name(body), body.to_string()],
            |r| r.get(0),
        )
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<String>> {
        self.conn().query_row("SELECT body FROM projects WHERE id = ?1", [id], |r| r.get(0)).optional()
    }

    pub fn save(&self, id: &str, body: &Value) -> rusqlite::Result<bool> {
        let n = self.conn().execute(
            "UPDATE projects SET name = ?2, body = ?3, updated = unixepoch() WHERE id = ?1",
            params![id, name(body), body.to_string()],
        )?;
        Ok(n > 0)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.conn().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    /// An empty value goes back to the default.
    pub fn set(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        if value.is_empty() {
            self.conn().execute("DELETE FROM settings WHERE key = ?1", [key])?;
        } else {
            self.conn().execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", [key, value])?;
        }
        Ok(())
    }

    pub fn delete(&self, id: &str) -> rusqlite::Result<bool> {
        Ok(self.conn().execute("DELETE FROM projects WHERE id = ?1", [id])? > 0)
    }
}

fn name(body: &Value) -> &str {
    body["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Untitled study")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip() {
        let s = Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let id = s.create(&json!({"name": "A", "v": 1})).unwrap();
        assert!(s.save(&id, &json!({"name": " ", "v": 2})).unwrap());
        assert!(s.get(&id).unwrap().unwrap().contains("\"v\":2"));
        assert_eq!(s.list().unwrap()[0].name, "Untitled study");
        s.set("k", "v").unwrap();
        assert_eq!(s.setting("k").as_deref(), Some("v"));
        s.set("k", "").unwrap();
        assert_eq!(s.setting("k"), None);
        assert!(s.delete(&id).unwrap());
        assert!(!s.save(&id, &json!({})).unwrap());
    }
}

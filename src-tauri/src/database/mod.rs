use crate::core::error::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;
mod phase3;
pub use phase3::{GlossaryTerm, SavedSegment, SavedSession};
pub struct Database(Connection, u64);
impl Database {
    #[cfg(test)]
    pub(crate) fn fail_audio_settings_write(&self) {
        self.0
            .execute_batch(
                "CREATE TEMP TRIGGER fail_audio_settings_write BEFORE UPDATE ON app_settings
                 WHEN NEW.key = 'audio_options' BEGIN SELECT RAISE(ABORT, 'test write failure'); END;",
            )
            .unwrap();
    }

    #[cfg(test)]
    pub(crate) fn phase3_test_db() -> Self {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(include_str!("../../migrations/001_app_settings.sql"))
            .unwrap();
        let db = Self(connection, 0);
        db.set("theme", &"dark").unwrap();
        let Self(mut connection, _) = db;
        Self::migrate(&mut connection).unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys = ON")
            .unwrap();
        let db = Self(connection, 0);
        assert_eq!(db.get::<String>("theme").unwrap().as_deref(), Some("dark"));
        db
    }
    pub fn open(path: &Path) -> Result<(Self, bool)> {
        let mut connection = Connection::open(path)?;
        let healthy = connection.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0));
        let mut recovered = false;
        let corrupt = match healthy {
            Ok(value) => value != "ok",
            Err(rusqlite::Error::SqliteFailure(e, _))
                if matches!(
                    e.code,
                    rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
                ) =>
            {
                true
            }
            Err(e) => return Err(e.into()),
        };
        if corrupt {
            drop(connection);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            std::fs::rename(path, path.with_extension(format!("corrupt-{stamp}.sqlite")))
                .map_err(|_| crate::core::error::AppError::Storage)?;
            connection = Connection::open(path)?;
            recovered = true;
            tracing::warn!("damaged database preserved; created new settings database");
        }
        Self::migrate(&mut connection)?;
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;")?;
        Ok((Self(connection, 0), recovered))
    }
    fn migrate(connection: &mut Connection) -> Result<()> {
        let version: u32 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 2 {
            return Err(crate::core::error::AppError::Validation(
                "数据库来自更新版本，请使用新版应用打开".into(),
            ));
        }
        if version == 0 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../../migrations/001_app_settings.sql"))?;
            tx.commit()?;
        }
        if version < 2 {
            let tx = connection.transaction()?;
            tx.execute_batch(include_str!("../../migrations/002_phase3.sql"))?;
            tx.commit()?;
        }
        Ok(())
    }
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self
            .0
            .query_row("SELECT value FROM app_settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }
    pub fn set<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json =
            serde_json::to_string(value).map_err(|_| crate::core::error::AppError::Storage)?;
        self.0.execute("INSERT INTO app_settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=unixepoch()", params![key, json])?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupted_database_is_preserved_and_rebuilt() {
        let dir = std::env::temp_dir().join(format!(
            "linguadesk-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.sqlite");
        std::fs::write(&path, b"invalid sqlite content").unwrap();
        let (db, recovered) = Database::open(&path).unwrap();
        assert!(recovered);
        db.set("theme", &"dark").unwrap();
        drop(db);
        let files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 2);
        assert!(files
            .iter()
            .any(|p| std::fs::read(p).unwrap() == b"invalid sqlite content"));
        for file in files {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn migration_is_idempotent_and_settings_roundtrip() {
        let mut c = Connection::open_in_memory().unwrap();
        Database::migrate(&mut c).unwrap();
        Database::migrate(&mut c).unwrap();
        let db = Database(c, 0);
        db.set("theme", &"dark").unwrap();
        db.set("theme", &"light").unwrap();
        assert_eq!(db.get::<String>("theme").unwrap().unwrap(), "light");
        assert!(db.get::<String>("missing").unwrap().is_none());
    }
}

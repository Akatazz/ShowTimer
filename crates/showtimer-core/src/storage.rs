use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::model::{ActualsRunSummary, AppSettings, PersistedLiveState, ShowPlan};

const DB_SCHEMA_VERSION: i32 = 1;

/// SQLite WAL persistence store for shows, crash-recovery state, actuals logs,
/// show-control configurations, reusable presets, audit logs, and app settings.
pub struct ShowStorage {
    conn: Mutex<Connection>,
}

impl ShowStorage {
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        if let Some(parent) = path.as_ref().parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> CoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> CoreResult<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let version: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < DB_SCHEMA_VERSION {
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS shows (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    updated_at_utc_ms INTEGER NOT NULL,
                    payload_json TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_shows_updated ON shows(updated_at_utc_ms DESC);

                CREATE TABLE IF NOT EXISTS live_session_state (
                    slot INTEGER PRIMARY KEY CHECK (slot = 1),
                    show_id TEXT NOT NULL,
                    saved_at_utc_ms INTEGER NOT NULL,
                    payload_json TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS actuals_runs (
                    run_id TEXT PRIMARY KEY,
                    show_id TEXT NOT NULL,
                    rehearsal INTEGER NOT NULL,
                    started_at_utc_ms INTEGER NOT NULL,
                    payload_json TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_actuals_show ON actuals_runs(show_id, started_at_utc_ms DESC);

                CREATE TABLE IF NOT EXISTS kv_store (
                    key TEXT PRIMARY KEY,
                    updated_at_utc_ms INTEGER NOT NULL,
                    value_json TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS audit_log (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    timestamp_utc_ms INTEGER NOT NULL,
                    direction TEXT NOT NULL,
                    protocol TEXT NOT NULL,
                    severity TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    detail_json TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_audit_time ON audit_log(timestamp_utc_ms DESC);
                ",
            )?;
            conn.pragma_update(None, "user_version", DB_SCHEMA_VERSION)?;
        }

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn save_show(&self, show: &ShowPlan) -> CoreResult<()> {
        let json = serde_json::to_string(show)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO shows (id, title, updated_at_utc_ms, payload_json)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               title = excluded.title,
               updated_at_utc_ms = excluded.updated_at_utc_ms,
               payload_json = excluded.payload_json",
            params![
                show.id.to_string(),
                show.title,
                show.updated_at_utc_ms,
                json
            ],
        )?;
        Ok(())
    }

    pub fn load_show(&self, id: Uuid) -> CoreResult<ShowPlan> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM shows WHERE id = ?1",
                params![id.to_string()],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Err(CoreError::ShowNotFound(id)),
        }
    }

    pub fn list_shows(&self) -> CoreResult<Vec<ShowPlan>> {
        let conn = self.conn.lock().expect("db lock");
        let mut stmt =
            conn.prepare("SELECT payload_json FROM shows ORDER BY updated_at_utc_ms DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn delete_show(&self, id: Uuid) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM shows WHERE id = ?1", params![id.to_string()])?;
        Ok(())
    }

    pub fn duplicate_show(
        &self,
        source_id: Uuid,
        new_title: Option<String>,
        now_utc_ms: i64,
    ) -> CoreResult<ShowPlan> {
        let orig = self.load_show(source_id)?;
        let title = new_title.unwrap_or_else(|| format!("{} (Copy)", orig.title));
        let copy = orig.duplicate(title, now_utc_ms);
        self.save_show(&copy)?;
        Ok(copy)
    }

    pub fn save_live_session(&self, state: &PersistedLiveState) -> CoreResult<()> {
        let json = serde_json::to_string(state)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO live_session_state (slot, show_id, saved_at_utc_ms, payload_json)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(slot) DO UPDATE SET
               show_id = excluded.show_id,
               saved_at_utc_ms = excluded.saved_at_utc_ms,
               payload_json = excluded.payload_json",
            params![state.show_id.to_string(), state.saved_at_utc_ms, json],
        )?;
        Ok(())
    }

    pub fn load_live_session(&self) -> CoreResult<Option<PersistedLiveState>> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM live_session_state WHERE slot = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    pub fn clear_live_session(&self) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute("DELETE FROM live_session_state WHERE slot = 1", [])?;
        Ok(())
    }

    pub fn save_actuals_run(&self, run: &ActualsRunSummary) -> CoreResult<()> {
        let json = serde_json::to_string(run)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO actuals_runs (run_id, show_id, rehearsal, started_at_utc_ms, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(run_id) DO UPDATE SET payload_json = excluded.payload_json",
            params![
                run.run_id.to_string(),
                run.show_id.to_string(),
                if run.rehearsal { 1 } else { 0 },
                run.started_at_utc_ms,
                json
            ],
        )?;
        Ok(())
    }

    pub fn list_actuals_runs(
        &self,
        show_id: Option<Uuid>,
        include_rehearsal: bool,
    ) -> CoreResult<Vec<ActualsRunSummary>> {
        let conn = self.conn.lock().expect("db lock");
        let mut out = Vec::new();
        match show_id {
            Some(sid) => {
                let sql = if include_rehearsal {
                    "SELECT payload_json FROM actuals_runs WHERE show_id = ?1 ORDER BY started_at_utc_ms DESC"
                } else {
                    "SELECT payload_json FROM actuals_runs WHERE show_id = ?1 AND rehearsal = 0 ORDER BY started_at_utc_ms DESC"
                };
                let mut stmt = conn.prepare(sql)?;
                let rows = stmt.query_map(params![sid.to_string()], |r| r.get::<_, String>(0))?;
                for r in rows {
                    out.push(serde_json::from_str(&r?)?);
                }
            }
            None => {
                let sql = if include_rehearsal {
                    "SELECT payload_json FROM actuals_runs ORDER BY started_at_utc_ms DESC"
                } else {
                    "SELECT payload_json FROM actuals_runs WHERE rehearsal = 0 ORDER BY started_at_utc_ms DESC"
                };
                let mut stmt = conn.prepare(sql)?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
                for r in rows {
                    out.push(serde_json::from_str(&r?)?);
                }
            }
        }
        Ok(out)
    }

    pub fn save_settings(&self, settings: &AppSettings, now_utc_ms: i64) -> CoreResult<()> {
        self.put_kv("app_settings", settings, now_utc_ms)
    }

    pub fn load_settings(&self) -> CoreResult<AppSettings> {
        Ok(self.get_kv("app_settings")?.unwrap_or_default())
    }

    pub fn put_kv<T: serde::Serialize>(
        &self,
        key: &str,
        value: &T,
        now_utc_ms: i64,
    ) -> CoreResult<()> {
        let json = serde_json::to_string(value)?;
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO kv_store (key, updated_at_utc_ms, value_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
               updated_at_utc_ms = excluded.updated_at_utc_ms,
               value_json = excluded.value_json",
            params![key, now_utc_ms, json],
        )?;
        Ok(())
    }

    pub fn get_kv<T: serde::de::DeserializeOwned>(&self, key: &str) -> CoreResult<Option<T>> {
        let conn = self.conn.lock().expect("db lock");
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    pub fn append_audit(
        &self,
        timestamp_utc_ms: i64,
        direction: &str,
        protocol: &str,
        severity: &str,
        summary: &str,
        detail_json: Option<&str>,
    ) -> CoreResult<()> {
        let conn = self.conn.lock().expect("db lock");
        conn.execute(
            "INSERT INTO audit_log (timestamp_utc_ms, direction, protocol, severity, summary, detail_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![timestamp_utc_ms, direction, protocol, severity, summary, detail_json],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{export_show_bundle_json, import_show_bundle_json};

    #[test]
    fn sqlite_show_crud_duplicate_and_bundle_roundtrip() {
        let store = ShowStorage::open_in_memory().unwrap();
        let show = ShowPlan::sample_live_event(1_700_000_000_000);
        store.save_show(&show).unwrap();

        let loaded = store.load_show(show.id).unwrap();
        assert_eq!(loaded.title, show.title);
        assert_eq!(loaded.segments.len(), 7);

        let dup = store
            .duplicate_show(show.id, Some("Day 2 Show".into()), 1_700_000_050_000)
            .unwrap();
        assert_ne!(dup.id, show.id);
        assert_eq!(store.list_shows().unwrap().len(), 2);

        let bundle_str = export_show_bundle_json(&loaded, None, 1_700_000_100_000).unwrap();
        let imported = import_show_bundle_json(&bundle_str).unwrap();
        assert_eq!(imported.show.segments.len(), loaded.segments.len());
    }
}

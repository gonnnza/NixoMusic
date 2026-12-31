use std::{fs, path::Path, time::Duration};

use nixomusic_core::DomainError;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

const FIELDS: &str = "id, name, state, bytes, total, error, url, etag, pause_requested";

#[derive(Debug, Serialize)]
pub struct Download {
    pub id: i64,
    pub name: String,
    pub state: String,
    pub bytes: i64,
    pub total: Option<i64>,
    pub error: Option<String>,
    #[serde(skip_serializing)]
    pub url: String,
    #[serde(skip_serializing)]
    pub etag: Option<String>,
    #[serde(skip_serializing)]
    pub pause_requested: bool,
}

pub struct DownloadIndex(Connection);

impl DownloadIndex {
    pub fn open(root: &Path) -> Result<Self, DomainError> {
        fs::create_dir_all(root).map_err(storage)?;
        let conn = Connection::open(root.join("downloads.db")).map_err(storage)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(storage)?;
        if version > 1 {
            return Err(DomainError::DbVersionAhead);
        }
        if version == 0 {
            conn.execute_batch(
                "BEGIN IMMEDIATE;
                CREATE TABLE IF NOT EXISTS download (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL,
                    name TEXT NOT NULL,
                    state TEXT NOT NULL DEFAULT 'queued'
                        CHECK(state IN ('queued','running','paused','failed','complete')),
                    bytes INTEGER NOT NULL DEFAULT 0,
                    total INTEGER,
                    etag TEXT,
                    pause_requested INTEGER NOT NULL DEFAULT 0,
                    error TEXT
                );
                PRAGMA user_version=1;
                COMMIT;",
            )
            .map_err(storage)?;
        }
        Ok(Self(conn))
    }

    pub fn enqueue(&self, name: &str, url: &str) -> Result<Download, DomainError> {
        self.0
            .execute(
                "INSERT INTO download(name, url) VALUES (?1,?2)",
                params![name, url],
            )
            .map_err(storage)?;
        self.get(self.0.last_insert_rowid())
    }

    pub fn get(&self, id: i64) -> Result<Download, DomainError> {
        self.0
            .query_row(
                &format!("SELECT {FIELDS} FROM download WHERE id=?1"),
                [id],
                row,
            )
            .optional()
            .map_err(storage)?
            .ok_or_else(|| DomainError::ConfigError("no existe esa descarga".into()))
    }

    pub fn list(&self) -> Result<Vec<Download>, DomainError> {
        let mut statement = self
            .0
            .prepare(&format!("SELECT {FIELDS} FROM download ORDER BY id"))
            .map_err(storage)?;
        statement
            .query_map([], row)
            .map_err(storage)?
            .collect::<Result<_, _>>()
            .map_err(storage)
    }

    pub fn request_pause(&self, id: i64) -> Result<Download, DomainError> {
        self.0
            .execute(
                "UPDATE download SET pause_requested=1,
            state=CASE WHEN state='running' THEN state ELSE 'paused' END, error=NULL
            WHERE id=?1 AND state!='complete'",
                [id],
            )
            .map_err(storage)?;
        self.get(id)
    }

    pub fn remove(&self, id: i64) -> Result<(), DomainError> {
        self.0
            .execute("DELETE FROM download WHERE id=?1", [id])
            .map_err(storage)?;
        Ok(())
    }

    pub fn start(&self, id: i64) -> Result<(), DomainError> {
        self.0
            .execute(
                "UPDATE download SET state='running', pause_requested=0, error=NULL
            WHERE id=?1 AND state!='complete'",
                [id],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn progress(
        &self,
        id: i64,
        bytes: i64,
        total: Option<i64>,
        etag: Option<&str>,
    ) -> Result<(), DomainError> {
        self.0
            .execute(
                "UPDATE download SET bytes=?2,total=?3,etag=?4 WHERE id=?1",
                params![id, bytes, total, etag],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn finish(
        &self,
        id: i64,
        state: &str,
        error: Option<&str>,
    ) -> Result<Download, DomainError> {
        self.0
            .execute(
                "UPDATE download SET state=?2,error=?3 WHERE id=?1",
                params![id, state, error],
            )
            .map_err(storage)?;
        self.get(id)
    }
}

fn row(row: &Row<'_>) -> rusqlite::Result<Download> {
    Ok(Download {
        id: row.get(0)?,
        name: row.get(1)?,
        state: row.get(2)?,
        bytes: row.get(3)?,
        total: row.get(4)?,
        error: row.get(5)?,
        url: row.get(6)?,
        etag: row.get(7)?,
        pause_requested: row.get(8)?,
    })
}

fn storage(err: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(err.to_string())
}

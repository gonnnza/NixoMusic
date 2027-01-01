use std::{fs, path::Path, time::Duration};

use nixomusic_core::DomainError;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::Type};
use serde::{Deserialize, Serialize};

const FIELDS: &str =
    "id, name, state, bytes, total, error, url, etag, pause_requested, song_metadata";

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadSong {
    pub title: String,
    pub artist: Option<String>,
    #[serde(default)]
    pub artists: Vec<String>,
    pub album: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
    pub thumbnail: Option<String>,
}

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
    #[serde(skip_serializing)]
    pub song: Option<DownloadSong>,
}

pub struct DownloadIndex(Connection);

impl DownloadIndex {
    pub fn open(root: &Path) -> Result<Self, DomainError> {
        fs::create_dir_all(root).map_err(storage)?;
        let mut conn = Connection::open(root.join("downloads.db")).map_err(storage)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(storage)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(storage)?;
        if version > 2 {
            return Err(DomainError::DbVersionAhead);
        }
        if version < 2 {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(storage)?;
            let version: i64 = tx
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .map_err(storage)?;
            match version {
                0 => tx
                    .execute_batch(
                        "CREATE TABLE download (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        url TEXT NOT NULL,
                        name TEXT NOT NULL,
                        state TEXT NOT NULL DEFAULT 'queued'
                            CHECK(state IN ('queued','running','paused','failed','complete')),
                        bytes INTEGER NOT NULL DEFAULT 0,
                        total INTEGER,
                        etag TEXT,
                        pause_requested INTEGER NOT NULL DEFAULT 0,
                        error TEXT,
                        song_metadata TEXT
                    );",
                    )
                    .map_err(storage)?,
                1 => tx
                    .execute_batch("ALTER TABLE download ADD COLUMN song_metadata TEXT;")
                    .map_err(storage)?,
                2 => {}
                _ => return Err(DomainError::DbVersionAhead),
            }
            tx.pragma_update(None, "user_version", 2).map_err(storage)?;
            tx.commit().map_err(storage)?;
        }
        Ok(Self(conn))
    }

    pub fn enqueue(&self, name: &str, url: &str) -> Result<Download, DomainError> {
        self.insert(name, url, None)
    }

    pub fn enqueue_song(
        &self,
        name: &str,
        url: &str,
        song: &DownloadSong,
    ) -> Result<Download, DomainError> {
        let metadata = serde_json::to_string(song).map_err(storage)?;
        self.insert(name, url, Some(&metadata))
    }

    /// Encola un lote atómico sin duplicar las canciones que ya están en el índice.
    /// Los identificadores devueltos son transferencias pendientes que pueden iniciarse.
    pub fn enqueue_song_batch(
        &mut self,
        songs: &[(String, String, DownloadSong)],
    ) -> Result<Vec<i64>, DomainError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let mut ids = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (name, url, song) in songs {
            if !seen.insert(url) {
                continue;
            }
            let existing = tx.query_row(
                "SELECT id, state FROM download WHERE url=?1
                 ORDER BY CASE state WHEN 'complete' THEN 0 WHEN 'running' THEN 1 ELSE 2 END, id LIMIT 1",
                [url],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            ).optional().map_err(storage)?;
            if let Some((id, state)) = existing {
                if state != "complete" && state != "running" {
                    ids.push(id);
                }
                continue;
            }
            let metadata = serde_json::to_string(song).map_err(storage)?;
            tx.execute(
                "INSERT INTO download(name, url, song_metadata) VALUES (?1,?2,?3)",
                params![name, url, metadata],
            )
            .map_err(storage)?;
            ids.push(tx.last_insert_rowid());
        }
        tx.commit().map_err(storage)?;
        Ok(ids)
    }

    fn insert(
        &self,
        name: &str,
        url: &str,
        metadata: Option<&str>,
    ) -> Result<Download, DomainError> {
        self.0
            .execute(
                "INSERT INTO download(name, url, song_metadata) VALUES (?1,?2,?3)",
                params![name, url, metadata],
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
    let song = row
        .get::<_, Option<String>>(9)?
        .map(|metadata| {
            serde_json::from_str(&metadata).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(9, Type::Text, Box::new(error))
            })
        })
        .transpose()?;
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
        song,
    })
}

fn storage(err: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_previous_downloads_and_keeps_new_song_metadata() {
        let root = tempfile::tempdir().unwrap();
        let conn = Connection::open(root.path().join("downloads.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE download (
                id INTEGER PRIMARY KEY, name TEXT, url TEXT, state TEXT DEFAULT 'queued',
                bytes INTEGER DEFAULT 0, total INTEGER, error TEXT, etag TEXT,
                pause_requested INTEGER DEFAULT 0
            );
            INSERT INTO download(name, url, state) VALUES
                ('yt-cancion-wU26xVT_vBU.mp3', 'https://music.youtube.com/watch?v=wU26xVT_vBU', 'complete');
            PRAGMA user_version = 1;",
        ).unwrap();
        drop(conn);
        let index = DownloadIndex::open(root.path()).unwrap();
        let old = index.get(1).unwrap();
        assert!(old.song.is_none());
        assert_eq!(old.name, "yt-cancion-wU26xVT_vBU.mp3");
        assert_eq!(old.state, "complete");
        let song = DownloadSong {
            title: "Canción".into(),
            artist: Some("Intérprete".into()),
            artists: vec!["Intérprete".into()],
            album: None,
            album_id: None,
            thumbnail: Some("https://i.ytimg.com/cover.jpg".into()),
        };
        let queued = index
            .enqueue_song(
                "Intérprete - Canción.mp3",
                "https://music.youtube.com/watch?v=wU26xVT_vBU",
                &song,
            )
            .unwrap();
        drop(index);
        let saved = DownloadIndex::open(root.path())
            .unwrap()
            .get(queued.id)
            .unwrap();
        assert_eq!(saved.song, Some(song));
        assert_eq!(saved.name, "Intérprete - Canción.mp3");
    }
}

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nixomusic_core::DomainError;
use rusqlite::Connection;

use crate::migrations;

/// Catálogo SQLite de un solo proceso, con WAL y acceso serializado.
#[derive(Debug)]
pub struct CatalogDb {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl CatalogDb {
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| {
                DomainError::StorageError(format!("cannot create {}: {err}", parent.display()))
            })?;
        }
        let mut conn = Connection::open(path).map_err(|err| {
            DomainError::StorageError(format!("cannot open {}: {err}", path.display()))
        })?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             PRAGMA busy_timeout=60000;
             PRAGMA synchronous=NORMAL;",
        )
        .map_err(|err| DomainError::StorageError(err.to_string()))?;
        migrations::apply(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn with_conn<R>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<R, DomainError>,
    ) -> Result<R, DomainError> {
        let mut guard = self.conn.lock().map_err(|_| {
            DomainError::StorageError("catalog connection lock was poisoned".to_string())
        })?;
        f(&mut guard)
    }
}

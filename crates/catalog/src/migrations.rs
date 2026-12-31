use std::time::{SystemTime, UNIX_EPOCH};

use nixomusic_core::DomainError;
use rusqlite::{Connection, params};

/// Migraciones SQL embebidas, aplicadas en orden dentro de una transacción.
const MIGRATIONS: &[(i64, &str, &str)] = &[(
    1,
    "0001_init",
    include_str!("../migrations/0001_init.sql"),
)];

pub(crate) fn apply(conn: &mut Connection) -> Result<(), DomainError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(db_err)?;

    let applied_max: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(db_err)?;
    let pragmax: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(db_err)?;
    let known_max = MIGRATIONS.last().map_or(0, |m| m.0);

    if applied_max > known_max || pragmax > known_max {
        return Err(DomainError::DbVersionAhead);
    }

    let current = applied_max.max(pragmax);
    for &(version, name, sql) in MIGRATIONS {
        if version <= current {
            continue;
        }
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute_batch(sql).map_err(db_err)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or_else(|_| 0, |d| d.as_secs())
            .to_string();
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![version, name, now],
        )
        .map_err(db_err)?;
        // PRAGMA no admite parámetros; `version` es una constante interna controlada.
        tx.execute_batch(&format!("PRAGMA user_version = {version};"))
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    Ok(())
}

fn db_err(err: rusqlite::Error) -> DomainError {
    DomainError::StorageError(err.to_string())
}

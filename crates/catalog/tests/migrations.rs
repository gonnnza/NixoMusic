use nixomusic_catalog::CatalogDb;
use nixomusic_core::DomainError;
use tempfile::TempDir;

#[test]
fn migration_is_idempotent_and_enables_fks() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("catalog.db");

    let db = CatalogDb::open(&path).expect("first open");
    let version: i64 = db
        .with_conn(|c| {
            Ok(c.pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(version, 1);
    let fks: i64 = db
        .with_conn(|c| {
            Ok(c.pragma_query_value(None, "foreign_keys", |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    assert_eq!(fks, 1);
    db.with_conn(|c| {
        c.execute_batch(include_str!("../migrations/0001_init.sql"))
            .unwrap();
        Ok(())
    })
    .unwrap();
    drop(db);

    let db2 = CatalogDb::open(&path).expect("second open");
    let count: i64 = db2
        .with_conn(|c| {
            Ok(
                c.query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
                    .unwrap(),
            )
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn future_schema_version_returns_db_version_ahead_without_deletion() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("catalog.db");
    let db = CatalogDb::open(&path).unwrap();
    db.with_conn(|c| {
        c.execute_batch("PRAGMA user_version = 99;").unwrap();
        Ok(())
    })
    .unwrap();
    drop(db);

    let err = CatalogDb::open(&path).expect_err("must reject future version");
    assert!(matches!(err, DomainError::DbVersionAhead));
    assert_eq!(err.exit_code(), 4);
    assert!(path.exists());
}

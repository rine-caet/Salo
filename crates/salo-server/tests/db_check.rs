//! `salo-server db-check` must report on a database without ever writing to it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use salo_server::db::{init_db, MIGRATOR};
use salo_server::dbcheck::{run_db_check, DbCheckError};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection, SqlitePool};
use tempfile::TempDir;

async fn fresh_db(dir: &TempDir) -> PathBuf {
    let path = dir.path().join("salo.db");
    let pool = init_db(&path).await.unwrap();
    pool.close().await;
    // The pool's connections close on their own threads; one that closes while another
    // still holds a lock leaves the -wal behind. A sole connection's close checkpoints and
    // removes the -wal and -shm.
    let mut conn = SqliteConnectOptions::new()
        .filename(&path)
        .journal_mode(SqliteJournalMode::Wal)
        .connect()
        .await
        .unwrap();
    sqlx::query("SELECT count(*) FROM sqlite_master")
        .fetch_one(&mut conn)
        .await
        .unwrap();
    conn.close().await.unwrap();
    path
}

async fn open_rw(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.to_string_lossy()))
        .unwrap()
        .create_if_missing(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap()
}

async fn old_db(dir: &TempDir) -> PathBuf {
    let mig_dir = dir.path().join("old_migrations");
    std::fs::create_dir_all(&mig_dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for name in [
        "0001_initial_schema.sql",
        "0002_server_settings.sql",
        "0003_quests_and_pixel_hero.sql",
    ] {
        std::fs::copy(src.join(name), mig_dir.join(name)).unwrap();
    }
    let path = dir.path().join("old.db");
    let pool = open_rw(&path).await;
    sqlx::migrate::Migrator::new(mig_dir.as_path())
        .await
        .unwrap()
        .run(&pool)
        .await
        .unwrap();
    pool.close().await;
    path
}

#[tokio::test]
async fn fresh_database_reports_ok() {
    let dir = TempDir::new().unwrap();
    let path = fresh_db(&dir).await;

    let report = run_db_check(&path).await.unwrap();
    assert!(report.integrity_ok);
    assert_eq!(report.integrity, vec!["ok".to_string()]);
    let bundled = MIGRATOR.iter().map(|m| m.version).collect::<Vec<_>>();
    let latest = MIGRATOR.iter().map(|m| m.version).max().unwrap();
    assert_eq!(report.schema_version, latest);
    assert_eq!(report.bundled_version, latest);
    assert!(report.migrations.pending.is_empty());
    assert!(report.migrations.failed.is_empty());
    assert!(report.migrations.unknown.is_empty());
    let versions: Vec<i64> = report
        .migrations
        .applied
        .iter()
        .map(|m| m.version)
        .collect();
    assert_eq!(versions, bundled);
    let users = report.tables.iter().find(|t| t.name == "users").unwrap();
    assert_eq!(users.rows, 0);
    assert!(report.tables.iter().all(|t| t.name != "_sqlx_migrations"));
    assert!(report.tables.iter().all(|t| t.name != "foods_fts"));
    assert!(report
        .tables
        .iter()
        .all(|t| !t.name.starts_with("foods_fts_")));
    assert!(report.checked_at.ends_with('Z'));
}

#[tokio::test]
async fn check_is_read_only() {
    let dir = TempDir::new().unwrap();
    let path = fresh_db(&dir).await;
    assert!(!dir.path().join("salo.db-wal").exists());
    assert!(!dir.path().join("salo.db-shm").exists());
    let before = std::fs::read(&path).unwrap();

    run_db_check(&path).await.unwrap();
    run_db_check(&path).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // A live writer with one committed row still in the WAL.
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.to_string_lossy()))
        .unwrap()
        .journal_mode(SqliteJournalMode::Wal)
        .pragma("wal_autocheckpoint", "0");
    let live = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (id, username, password_hash, is_admin, created_at) VALUES ('u1','rine','x',1,'2026-12-01T08:00:00+00:00')")
        .execute(&live)
        .await
        .unwrap();

    let report = run_db_check(&path).await.unwrap();
    assert!(report.integrity_ok);
    let users = report.tables.iter().find(|t| t.name == "users").unwrap();
    assert_eq!(users.rows, 1);
    live.close().await;
}

#[tokio::test]
async fn missing_database_is_not_created() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("nope.db");
    let err = run_db_check(&path).await.unwrap_err();
    assert!(matches!(err, DbCheckError::NotFound(_)));
    assert!(!path.exists());
}

#[tokio::test]
async fn old_database_lists_pending_migration() {
    let dir = TempDir::new().unwrap();
    let path = old_db(&dir).await;
    let report = run_db_check(&path).await.unwrap();
    let pending = MIGRATOR
        .iter()
        .map(|m| m.version)
        .filter(|v| *v > 3)
        .collect::<Vec<_>>();
    assert_eq!(report.migrations.pending, pending);
    assert_eq!(report.schema_version, 3);
}

#[tokio::test]
async fn failed_and_unknown_migrations() {
    let dir = TempDir::new().unwrap();
    let path = fresh_db(&dir).await;
    let pool = open_rw(&path).await;
    sqlx::query("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (99, 'from the future', 1, x'00', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET success = 0 WHERE version = 4")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let report = run_db_check(&path).await.unwrap();
    assert_eq!(report.migrations.unknown, vec![99]);
    assert_eq!(report.migrations.failed, vec![4]);
}

#[tokio::test]
async fn corrupt_database_fails_integrity() {
    use std::io::{Seek, SeekFrom, Write};

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("corrupt.db");
    let pool = open_rw(&path).await;
    sqlx::query("CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("CREATE INDEX t_v ON t (v)")
        .execute(&pool)
        .await
        .unwrap();
    for i in 0..2000 {
        sqlx::query("INSERT INTO t (v) VALUES (?)")
            .bind(format!("value-{i}-{}", "x".repeat(20)))
            .execute(&pool)
            .await
            .unwrap();
    }
    let root: i64 = sqlx::query_scalar("SELECT rootpage FROM sqlite_master WHERE name = 't_v'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;

    let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.seek(SeekFrom::Start(((root - 1) * page_size) as u64))
        .unwrap();
    f.write_all(&vec![0u8; page_size as usize]).unwrap();
    drop(f);

    let report = run_db_check(&path).await.unwrap();
    assert!(!report.integrity_ok);
    assert!(!report.integrity.is_empty());
    assert!(report.tables.is_empty());
}

#[tokio::test]
async fn cli_prints_json_only() {
    let dir = TempDir::new().unwrap();
    let path = fresh_db(&dir).await;
    let bin = env!("CARGO_BIN_EXE_salo-server");

    let out = Command::new(bin)
        .args(["db-check", "--db"])
        .arg(&path)
        .env("RUST_LOG", "debug")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["integrity_ok"], true);

    let missing = dir.path().join("missing.db");
    let out = Command::new(bin)
        .args(["db-check", "--db"])
        .arg(&missing)
        .env("RUST_LOG", "debug")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!out.stderr.is_empty());
    assert!(out.stdout.is_empty());
    assert!(!missing.exists());

    let out = Command::new(bin)
        .args(["db-check", "--bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

/// A WAL database in a directory the checker cannot write, with no -shm beside it, cannot
/// be opened read-only. That is an error (exit 1), not an integrity failure.
#[tokio::test]
async fn unopenable_database_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let path = fresh_db(&dir).await;
    assert!(!dir.path().join("salo.db-shm").exists());
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::File::create(dir.path().join("probe")).is_ok() {
        // Running with CAP_DAC_OVERRIDE (root): the directory is still writable.
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let result = run_db_check(&path).await;
    let out = Command::new(env!("CARGO_BIN_EXE_salo-server"))
        .args(["db-check", "--db"])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(
        matches!(result, Err(DbCheckError::Sqlx(_))),
        "expected an open error, got {result:?}"
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!out.stderr.is_empty());
}

/// A file that is not a database at all fails the integrity check (exit 0, integrity_ok false).
#[tokio::test]
async fn not_a_database_fails_integrity() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("garbage.db");
    std::fs::write(&path, vec![0x5au8; 8192]).unwrap();
    let report = run_db_check(&path).await.unwrap();
    assert!(!report.integrity_ok);
    assert!(!report.integrity.is_empty());
}

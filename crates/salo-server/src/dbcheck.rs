//! Read-only database health report behind `salo-server db-check`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqliteConnection};

use crate::db::MIGRATOR;

#[derive(Debug, thiserror::Error)]
pub enum DbCheckError {
    #[error("database not found: {0}")]
    NotFound(PathBuf),
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
}

#[derive(Debug, Serialize)]
pub struct DbCheckReport {
    pub checked_at: String,
    pub db_path: String,
    pub integrity_ok: bool,
    pub integrity: Vec<String>,
    pub schema_version: i64,
    pub bundled_version: i64,
    pub migrations: MigrationStatus,
    pub tables: Vec<TableCount>,
}

#[derive(Debug, Serialize)]
pub struct MigrationStatus {
    pub applied: Vec<AppliedMigration>,
    pub bundled: Vec<BundledMigration>,
    pub pending: Vec<i64>,
    pub failed: Vec<i64>,
    pub unknown: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct AppliedMigration {
    pub version: i64,
    pub description: String,
    pub success: bool,
}

#[derive(Debug, Serialize)]
pub struct BundledMigration {
    pub version: i64,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct TableCount {
    pub name: String,
    pub rows: i64,
}

/// Inspects the database at `db_path` without writing to it or creating it.
pub async fn run_db_check(db_path: &Path) -> Result<DbCheckReport, DbCheckError> {
    if !db_path.is_file() {
        return Err(DbCheckError::NotFound(db_path.to_path_buf()));
    }
    // No journal mode or other pragma is set: the connection must not write.
    let mut conn = SqliteConnectOptions::new()
        .filename(db_path)
        .read_only(true)
        .create_if_missing(false)
        .connect()
        .await?;
    let report = build_report(&mut conn, db_path).await;
    let _ = conn.close().await;
    report
}

async fn build_report(
    conn: &mut SqliteConnection,
    db_path: &Path,
) -> Result<DbCheckReport, DbCheckError> {
    let bundled: Vec<BundledMigration> = MIGRATOR
        .iter()
        .map(|m| BundledMigration {
            version: m.version,
            description: m.description.to_string(),
        })
        .collect();
    let bundled_version = bundled.iter().map(|m| m.version).max().unwrap_or(0);

    let (integrity_ok, integrity) = match integrity_rows(conn).await {
        Ok(rows) => (rows == ["ok"], rows),
        Err(e) if is_damage(&e) => (false, vec![e.to_string()]),
        // The file could not be read at all (permissions, a read-only directory without
        // the WAL index, a lock): that says nothing about its integrity.
        Err(e) => return Err(e.into()),
    };

    let mut tables = Vec::new();
    let mut applied = Vec::new();
    if integrity_ok {
        applied = applied_migrations(conn).await?;
        tables = table_counts(conn).await?;
    } else if let Ok(rows) = applied_migrations(conn).await {
        applied = rows;
    }

    let applied_versions: HashSet<i64> = applied.iter().map(|m| m.version).collect();
    let bundled_versions: HashSet<i64> = bundled.iter().map(|m| m.version).collect();
    let pending = bundled
        .iter()
        .map(|m| m.version)
        .filter(|v| !applied_versions.contains(v))
        .collect();
    let failed = applied
        .iter()
        .filter(|m| !m.success)
        .map(|m| m.version)
        .collect();
    let unknown = applied
        .iter()
        .map(|m| m.version)
        .filter(|v| !bundled_versions.contains(v))
        .collect();
    let schema_version = applied
        .iter()
        .filter(|m| m.success)
        .map(|m| m.version)
        .max()
        .unwrap_or(0);

    Ok(DbCheckReport {
        checked_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        db_path: db_path.to_string_lossy().into_owned(),
        integrity_ok,
        integrity,
        schema_version,
        bundled_version,
        migrations: MigrationStatus {
            applied,
            bundled,
            pending,
            failed,
            unknown,
        },
        tables,
    })
}

/// True for SQLite's SQLITE_CORRUPT (11) and SQLITE_NOTADB (26), the errors that mean the
/// file itself is damaged, whatever their extended code.
fn is_damage(e: &sqlx::Error) -> bool {
    let code = match e {
        sqlx::Error::Database(db) => db.code().and_then(|c| c.parse::<i32>().ok()),
        _ => None,
    };
    matches!(code.map(|c| c & 0xff), Some(11 | 26))
}

async fn integrity_rows(conn: &mut SqliteConnection) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("PRAGMA integrity_check(20)")
        .fetch_all(conn)
        .await
}

async fn applied_migrations(
    conn: &mut SqliteConnection,
) -> Result<Vec<AppliedMigration>, sqlx::Error> {
    let has_table: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
    )
    .fetch_one(&mut *conn)
    .await?;
    if has_table == 0 {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT version, description, success FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(version, description, success)| AppliedMigration {
            version,
            description,
            success,
        })
        .collect())
}

async fn table_counts(conn: &mut SqliteConnection) -> Result<Vec<TableCount>, sqlx::Error> {
    let entries: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT name, sql FROM sqlite_master WHERE type='table'")
            .fetch_all(&mut *conn)
            .await?;
    let virtual_tables: Vec<&str> = entries
        .iter()
        .filter(|(_, sql)| {
            sql.as_deref()
                .is_some_and(|s| s.to_ascii_uppercase().starts_with("CREATE VIRTUAL TABLE"))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    let is_shadow = |name: &str| {
        virtual_tables.iter().any(|vt| {
            ["_data", "_idx", "_content", "_docsize", "_config"]
                .iter()
                .any(|suffix| name == format!("{vt}{suffix}"))
        })
    };

    let mut names: Vec<&str> = entries
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            !name.starts_with("sqlite_")
                && *name != "_sqlx_migrations"
                && !virtual_tables.contains(name)
                && !is_shadow(name)
        })
        .collect();
    names.sort_unstable();

    let mut tables = Vec::with_capacity(names.len());
    for name in names {
        let quoted = name.replace('"', "\"\"");
        let rows: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM \"{quoted}\""))
            .fetch_one(&mut *conn)
            .await?;
        tables.push(TableCount {
            name: name.to_string(),
            rows,
        });
    }
    Ok(tables)
}

/// Runs the `db-check` subcommand with the arguments after its name; returns the exit code.
pub async fn run_cli(args: &[String]) -> i32 {
    let mut db: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match (arg.as_str(), db.is_none()) {
            ("--db", true) => match it.next() {
                Some(p) => db = Some(PathBuf::from(p)),
                None => return usage(),
            },
            _ => return usage(),
        }
    }
    let path = db.unwrap_or_else(|| {
        std::env::var_os("SALO_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./data/salo.db"))
    });
    match run_db_check(&path).await {
        Ok(report) => match serde_json::to_string(&report) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(e) => {
                eprintln!("db-check: {e}");
                1
            }
        },
        Err(e) => {
            eprintln!("db-check: {e}");
            1
        }
    }
}

fn usage() -> i32 {
    eprintln!("usage: salo-server db-check [--db PATH]");
    2
}

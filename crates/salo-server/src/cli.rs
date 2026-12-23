//! `salo-server reset-password <username>`: a way back in when nobody remembers a password.

use std::path::{Path, PathBuf};

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::config::Config;
use crate::routes::auth::reset_password_internal;

/// Why a reset could not be done.
#[derive(Debug, thiserror::Error)]
pub enum ResetPasswordError {
    #[error("no database at {0}")]
    NoDatabase(PathBuf),
    #[error("no user named '{0}'")]
    UnknownUser(String),
    #[error("{0}")]
    Failed(String),
}

/// Sets a temporary password for `username` (any case) in the database at `db_path` and revokes
/// the user's refresh tokens. Never creates a database.
pub async fn reset_password(db_path: &Path, username: &str) -> Result<String, ResetPasswordError> {
    if !db_path.is_file() {
        return Err(ResetPasswordError::NoDatabase(db_path.to_path_buf()));
    }
    let failed = |e: &dyn std::fmt::Display| ResetPasswordError::Failed(e.to_string());
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(db_path)
                .create_if_missing(false)
                .foreign_keys(true),
        )
        .await
        .map_err(|e| failed(&e))?;
    let result = async {
        let user_id: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
            .bind(username.trim())
            .fetch_optional(&pool)
            .await
            .map_err(|e| failed(&e))?;
        let user_id =
            user_id.ok_or_else(|| ResetPasswordError::UnknownUser(username.trim().to_string()))?;
        reset_password_internal(&pool, &user_id)
            .await
            .map_err(|e| failed(&e))
    }
    .await;
    pool.close().await;
    result
}

/// Entry point for `salo-server reset-password [--db PATH] <username>`. Prints only the new
/// password on stdout; anything else goes to stderr with a non-zero exit code.
pub async fn run_reset_password(args: &[String]) -> i32 {
    let mut db: Option<PathBuf> = None;
    let mut username: Option<&str> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--db" if db.is_none() => match it.next() {
                Some(p) => db = Some(PathBuf::from(p)),
                None => return usage(),
            },
            a if !a.starts_with('-') && username.is_none() => username = Some(a),
            _ => return usage(),
        }
    }
    let Some(username) = username.filter(|u| !u.trim().is_empty()) else {
        return usage();
    };
    let path = db.unwrap_or_else(Config::db_path_from_env);
    match reset_password(&path, username).await {
        Ok(password) => {
            println!("{password}");
            0
        }
        Err(e) => {
            eprintln!("reset-password: {e}");
            1
        }
    }
}

fn usage() -> i32 {
    eprintln!("usage: salo-server reset-password [--db PATH] <username>");
    2
}

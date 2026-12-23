//! Runtime configuration for the Salo server.

use std::fs;
use std::path::{Path, PathBuf};

use rand::RngCore;

/// Server runtime settings loaded from environment variables or defaults.
#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub db_path: PathBuf,
    pub jwt_secret: String,
    pub usda_api_key: String,
    pub external_lookups: bool,
}

impl Config {
    /// Loads server configuration from `SALO_*` environment variables.
    pub fn from_env() -> Result<Self, std::io::Error> {
        let host = std::env::var("SALO_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = std::env::var("SALO_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let db_path = Self::db_path_from_env();

        let jwt_secret = match std::env::var("SALO_JWT_SECRET") {
            Ok(secret) if secret.trim().len() >= 16 => secret,
            _ => load_or_create_jwt_secret(&db_path)?,
        };

        let usda_api_key =
            std::env::var("SALO_USDA_API_KEY").unwrap_or_else(|_| "DEMO_KEY".to_string());
        let external_lookups = std::env::var("SALO_EXTERNAL_LOOKUPS")
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true);

        Ok(Self {
            host,
            port,
            db_path,
            jwt_secret,
            usda_api_key,
            external_lookups,
        })
    }

    /// The database file: `SALO_DB_PATH`, or `./data/salo.db`.
    pub fn db_path_from_env() -> PathBuf {
        PathBuf::from(
            std::env::var("SALO_DB_PATH").unwrap_or_else(|_| "./data/salo.db".to_string()),
        )
    }
}

fn load_or_create_jwt_secret(db_path: &Path) -> Result<String, std::io::Error> {
    let dir = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;

    let secret_path = dir.join(".jwt_secret");
    if let Ok(existing) = fs::read_to_string(&secret_path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 32 {
            return Ok(trimmed.to_string());
        }
    }

    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let generated = hex::encode(bytes);
    fs::write(&secret_path, &generated)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&secret_path, fs::Permissions::from_mode(0o600));
    }
    Ok(generated)
}

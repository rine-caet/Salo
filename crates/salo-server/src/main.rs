//! Binary entry point for the Salo self-hosted server.

use salo_server::config::Config;
use salo_server::db::init_db;
use salo_server::{build_app, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Dispatched before logging starts so stdout carries only the JSON report.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("db-check") => std::process::exit(salo_server::dbcheck::run_cli(&args[1..]).await),
        Some("reset-password") => {
            std::process::exit(salo_server::cli::run_reset_password(&args[1..]).await)
        }
        _ => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env()?;
    let bind_addr = format!("{}:{}", config.host, config.port);
    let pool = init_db(&config.db_path).await?;
    let state = AppState::new(pool, config);
    salo_server::routes::notifications::spawn_notification_scheduler(state.clone());
    let app = build_app(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!("Salo server listening on http://{bind_addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

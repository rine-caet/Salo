//! Salo self-hosted Axum + SQLite backend library.

pub mod auth;
pub mod cli;
pub mod config;
pub mod db;
pub mod dbcheck;
pub mod error;
pub mod ledger;
pub mod providers;
pub mod routes;
pub mod static_ui;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::header::{
    HeaderName, HeaderValue, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use reqwest::Client;
use sqlx::SqlitePool;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::auth::LoginRateLimiter;
use crate::config::Config;

/// Shared application state injected into Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub http: Client,
    /// For addresses users type (URL import, members' ntfy): refuses private networks.
    pub public_http: Client,
    pub login_limiter: Arc<LoginRateLimiter>,
}

impl AppState {
    /// Constructs [`AppState`] with a configured HTTP client for external food providers.
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        const USER_AGENT: &str = concat!("SaloSelfHosted/", env!("CARGO_PKG_VERSION"));
        let http = Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent(USER_AGENT)
            .build()
            .expect("failed to build reqwest client");
        let public_http = providers::web_import::public_client(Duration::from_secs(6), USER_AGENT)
            .expect("failed to build reqwest client");

        Self {
            pool,
            config: Arc::new(config),
            http,
            public_http,
            login_limiter: Arc::new(LoginRateLimiter::default()),
        }
    }
}

/// Builds the complete Axum router with all `/api/v1` endpoints.
pub fn build_app(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(routes::health::get_health))
        .route("/auth/register", post(routes::auth::register))
        .route("/auth/login", post(routes::auth::login))
        .route("/auth/refresh", post(routes::auth::refresh))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/password", post(routes::auth::change_password))
        .route("/admin/users", get(routes::auth::list_users))
        .route(
            "/admin/users/{id}/reset-password",
            post(routes::auth::admin_reset_password),
        )
        .route(
            "/auth/invites",
            post(routes::auth::create_invite).get(routes::auth::list_invites),
        )
        .route(
            "/profile",
            get(routes::profile::get_profile).put(routes::profile::put_profile),
        )
        .route("/foods/search", get(routes::foods::search_foods))
        .route(
            "/foods/search-online",
            get(routes::foods::search_online_foods),
        )
        .route("/foods/import-url", post(routes::foods::import_food_url))
        .route("/foods/barcode/{code}", get(routes::foods::lookup_barcode))
        .route("/foods/recent", get(routes::foods::recent_foods))
        .route("/foods/custom", post(routes::foods::create_custom_food))
        .route(
            "/foods/custom/{id}",
            put(routes::foods::update_custom_food).delete(routes::foods::delete_custom_food),
        )
        .route("/foods/{id}/copy", post(routes::foods::copy_food))
        .route("/pantry", get(routes::pantry::list_pantry))
        .route("/pantry/items", post(routes::pantry::save_pantry_item))
        .route(
            "/pantry/items/{food_id}",
            delete(routes::pantry::remove_pantry_item),
        )
        .route(
            "/recipes",
            get(routes::recipes::list_recipes).post(routes::recipes::create_recipe),
        )
        .route(
            "/recipes/{id}",
            put(routes::recipes::update_recipe).delete(routes::recipes::delete_recipe),
        )
        .route("/diary/{date}", get(routes::diary::get_diary_day))
        .route("/diary/entries", post(routes::diary::create_diary_entry))
        .route(
            "/diary/quick-add",
            post(routes::diary::quick_add_diary_entry),
        )
        .route(
            "/diary/entries/{id}",
            patch(routes::diary::patch_diary_entry).delete(routes::diary::delete_diary_entry),
        )
        .route("/diary/copy-day", post(routes::diary::copy_day))
        .route("/activities", get(routes::diary::list_activities))
        .route(
            "/exercise/entries",
            post(routes::diary::create_exercise_entry),
        )
        .route(
            "/exercise/entries/{id}",
            delete(routes::diary::delete_exercise_entry),
        )
        .route("/sync/batch", post(routes::sync::sync_batch))
        .route(
            "/weight",
            get(routes::weight::get_weights).post(routes::weight::post_weight),
        )
        .route(
            "/weight/milestones",
            get(routes::milestones::list_milestones).post(routes::milestones::create_milestone),
        )
        .route(
            "/weight/milestones/{id}",
            put(routes::milestones::update_milestone).delete(routes::milestones::delete_milestone),
        )
        .route(
            "/weight/{id}",
            put(routes::weight::put_weight).delete(routes::weight::delete_weight),
        )
        .route("/stats/summary", get(routes::weight::get_stats_summary))
        .route("/export/json", get(routes::export::export_json))
        .route("/export/csv", get(routes::export::export_csv))
        .route(
            "/admin/settings",
            get(routes::settings::get_admin_settings).put(routes::settings::put_admin_settings),
        )
        .route(
            "/preferences",
            get(routes::preferences::get_preferences).put(routes::preferences::put_preferences),
        )
        .route("/hero", get(routes::hero::get_hero))
        .route("/hero/avatar", put(routes::hero::put_avatar))
        .route("/hero/shop/buy", post(routes::hero::buy_shop_item))
        .route("/hero/settings", put(routes::hero::put_hero_settings))
        .route("/hero/tapestry", put(routes::hero::put_tapestry))
        .route("/hero/boss", get(routes::recap::get_boss))
        .route(
            "/journal/{date}",
            get(routes::journal::get_journal).put(routes::journal::put_journal),
        )
        .route("/water", post(routes::water::add_water))
        .route(
            "/water/{id}",
            get(routes::water::get_water_day).delete(routes::water::delete_water),
        )
        .route(
            "/hero/recap/{date}",
            get(routes::recap::get_recap).put(routes::recap::put_recap),
        )
        .route(
            "/hero/recap/{date}/hearth",
            post(routes::recap::post_hearth),
        )
        .route(
            "/tags",
            get(routes::quests::list_tags).post(routes::quests::create_tag),
        )
        .route("/tags/{id}", delete(routes::quests::delete_tag))
        .route(
            "/habits",
            get(routes::quests::list_habits).post(routes::quests::create_habit),
        )
        .route(
            "/habits/{id}",
            put(routes::quests::update_habit).delete(routes::quests::delete_habit),
        )
        .route(
            "/workouts/routines",
            get(routes::workouts::list_routines).post(routes::workouts::create_routine),
        )
        .route(
            "/workouts/routines/order",
            put(routes::workouts::reorder_routines),
        )
        .route(
            "/workouts/routines/{id}",
            put(routes::workouts::update_routine).delete(routes::workouts::delete_routine),
        )
        .route(
            "/workouts/overrides/swap",
            post(routes::workouts::swap_days),
        )
        .route(
            "/workouts/overrides/{date}",
            put(routes::workouts::put_override).delete(routes::workouts::delete_override),
        )
        .route("/workouts/day/{date}", get(routes::sessions::get_day))
        .route("/workouts/history", get(routes::sessions::get_history))
        .route("/workouts/sessions", post(routes::sessions::start_session))
        .route(
            "/workouts/sessions/{id}",
            delete(routes::sessions::delete_session),
        )
        .route(
            "/workouts/sessions/{id}/done",
            post(routes::sessions::complete_session),
        )
        .route(
            "/workouts/sessions/{id}/reopen",
            post(routes::sessions::reopen_session),
        )
        .route(
            "/workouts/sessions/{id}/save-weights",
            post(routes::sessions::save_weights),
        )
        .route(
            "/workouts/sessions/{id}/exercises",
            post(routes::sessions::add_exercise),
        )
        .route(
            "/workouts/session-exercises/{id}",
            put(routes::sessions::update_exercise).delete(routes::sessions::delete_exercise),
        )
        .route(
            "/workouts/session-exercises/{id}/sets",
            post(routes::sessions::log_set),
        )
        .route(
            "/workouts/sets/{id}",
            put(routes::sessions::update_set).delete(routes::sessions::delete_set),
        )
        .route("/habits/{id}/score", post(routes::quests::score_habit))
        .route(
            "/tasks",
            get(routes::quests::list_tasks).post(routes::quests::create_task),
        )
        .route(
            "/tasks/{id}",
            put(routes::quests::update_task).delete(routes::quests::delete_task),
        )
        .route("/tasks/{id}/toggle", post(routes::quests::toggle_task))
        .route(
            "/calendar/year/{year}",
            get(routes::consistency::get_calendar_year),
        )
        .route("/consistency", get(routes::consistency::get_consistency))
        .route(
            "/calendar/{year}/{month}",
            get(routes::quests::get_calendar_month),
        )
        .route(
            "/calendar/day/{date}",
            get(routes::quests::get_calendar_day),
        )
        .route("/quests/snapshot", get(routes::quests::get_quests_snapshot))
        .route(
            "/notifications/settings",
            get(routes::notifications::get_notification_settings)
                .put(routes::notifications::put_notification_settings),
        )
        .route(
            "/notifications/upcoming",
            get(routes::notifications::get_upcoming_reminders),
        )
        .route(
            "/notifications/test",
            post(routes::notifications::send_test_notification),
        );

    Router::new()
        .nest("/api/v1", api)
        .route(
            "/api/{*rest}",
            get(|| async {
                (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "API endpoint not found" })),
                )
            }),
        )
        .route(
            "/robots.txt",
            get(|| async {
                (
                    StatusCode::OK,
                    [("content-type", "text/plain; charset=utf-8")],
                    "User-agent: *\nDisallow: /\n",
                )
            }),
        )
        .fallback(static_ui::serve_embedded_ui)
        .layer(middleware::from_fn(add_security_headers))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn add_security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(
        HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex, nofollow"),
    );
    resp
}

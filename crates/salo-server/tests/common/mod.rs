//! Shared integration-test harness: an isolated temp database plus the real router.
#![allow(dead_code)]

use std::path::PathBuf;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use salo_server::config::Config;
use salo_server::db::init_db;
use salo_server::{build_app, AppState};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tempfile::TempDir;
use tower::ServiceExt;

pub struct TestServer {
    pub _dir: TempDir,
    pub app: axum::Router,
    /// The same pool the app uses.
    pub pool: SqlitePool,
    pub db_path: PathBuf,
}

impl TestServer {
    pub async fn new() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("test_salo.db");
        let config = Config {
            host: "127.0.0.1".to_string(),
            port: 0,
            db_path: db_path.clone(),
            jwt_secret: "test_secret_at_least_32_bytes_long_12345".to_string(),
            usda_api_key: "DEMO_KEY".to_string(),
            external_lookups: false,
        };
        let pool = init_db(&db_path).await.expect("init_db");
        let state = AppState::new(pool.clone(), config);
        let app = build_app(state);
        Self {
            _dir: dir,
            app,
            pool,
            db_path,
        }
    }

    pub async fn req(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, bytes) = self.req_raw(method, uri, token, body).await;
        let json: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!({ "_raw": String::from_utf8_lossy(&bytes).to_string() }));
        (status, json)
    }

    pub async fn req_raw(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let req = if let Some(b) = body {
            builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string()))
                .unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };

        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        (status, bytes)
    }

    /// Sends a request and asserts a 2xx status, returning the JSON body.
    pub async fn json(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Value {
        let (status, value) = self.req(method.clone(), uri, token, body).await;
        assert!(
            status.is_success(),
            "{method} {uri} failed with {status}: {value}"
        );
        value
    }

    pub async fn register_admin(&self, username: &str, password: &str) -> (String, String) {
        let (status, body) = self
            .req(
                Method::POST,
                "/api/v1/auth/register",
                None,
                Some(json!({ "username": username, "password": password })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "admin register failed: {body}");
        (
            body["access_token"].as_str().unwrap().to_string(),
            body["refresh_token"].as_str().unwrap().to_string(),
        )
    }

    pub async fn sql_i64(&self, query: &str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .expect(query)
    }

    pub async fn sql_text(&self, query: &str) -> String {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .expect(query)
    }

    pub async fn sql_exec(&self, query: &str) {
        sqlx::query(query).execute(&self.pool).await.expect(query);
    }

    pub async fn user_id(&self, username: &str) -> String {
        sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
            .bind(username)
            .fetch_one(&self.pool)
            .await
            .expect("user_id")
    }
}

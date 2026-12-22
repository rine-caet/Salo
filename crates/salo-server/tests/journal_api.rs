mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use salo_server::routes::journal::{count_words, refresh_journal_word_counts};
use serde_json::{json, Value};

async fn setup() -> (TestServer, String) {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("journaler", "journal-pass-123").await;
    (srv, tok)
}

async fn put(srv: &TestServer, tok: &str, date: &str, body: &str) -> (StatusCode, Value) {
    srv.req(
        Method::PUT,
        &format!("/api/v1/journal/{date}"),
        Some(tok),
        Some(json!({ "body": body })),
    )
    .await
}

async fn get(srv: &TestServer, tok: &str, date: &str) -> Value {
    srv.json(
        Method::GET,
        &format!("/api/v1/journal/{date}"),
        Some(tok),
        None,
    )
    .await
}

fn words(n: usize) -> String {
    vec!["a"; n].join(" ")
}

#[tokio::test]
async fn journal_round_trip() {
    let (srv, tok) = setup().await;
    let (status, saved) = put(&srv, &tok, "2026-12-05", "  Hello\nworld  ").await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["body"], "Hello\nworld");
    assert_eq!(saved["word_count"], 2);
    assert!(saved["updated_at"].is_string(), "{saved}");

    let got = get(&srv, &tok, "2026-12-05").await;
    assert_eq!(got["body"], "Hello\nworld");
    assert_eq!(got["word_count"], 2);

    let (status, _) = put(&srv, &tok, "2026-12-05", "   ").await;
    assert_eq!(status, StatusCode::OK);
    let got = get(&srv, &tok, "2026-12-05").await;
    assert_eq!(got["body"], "");
    assert_eq!(got["word_count"], 0);
    assert!(got["updated_at"].is_null(), "{got}");
}

#[tokio::test]
async fn journal_limits() {
    let (srv, tok) = setup().await;
    assert_eq!(
        put(&srv, &tok, "2026-12-05", &words(700)).await.0,
        StatusCode::OK
    );
    assert_eq!(
        put(&srv, &tok, "2026-12-05", &words(701)).await.0,
        StatusCode::BAD_REQUEST
    );
    let e10k = "é".repeat(10_000);
    assert_eq!(put(&srv, &tok, "2026-12-06", &e10k).await.0, StatusCode::OK);
    let e10k1 = "é".repeat(10_001);
    assert_eq!(
        put(&srv, &tok, "2026-12-06", &e10k1).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        put(&srv, &tok, "2026-13-01", "hi").await.0,
        StatusCode::BAD_REQUEST
    );
    // A refused save leaves the stored entry alone.
    assert_eq!(get(&srv, &tok, "2026-12-05").await["word_count"], 700);
}

#[test]
fn journal_word_fixtures() {
    assert_eq!(count_words("a\u{0085}b"), 2);
    assert_eq!(count_words("a\u{FEFF}b"), 1);
    assert_eq!(count_words("🙂 🙂"), 2);
    assert_eq!(count_words("今日はいい天気"), 1);
    assert_eq!(count_words(" \n\t "), 0);
    assert_eq!(count_words("one  two\u{3000}three"), 3);
    // Markdown marks are not words.
    assert_eq!(count_words("| Mon | 5 km |"), 3);
    assert_eq!(count_words("|---|:---:|"), 0);
    assert_eq!(count_words("# Title"), 1);
    assert_eq!(count_words("- item"), 1);
    assert_eq!(count_words("> quote"), 1);
    assert_eq!(count_words("**bold** _it_"), 2);
    assert_eq!(count_words("- [ ] todo"), 1);
    assert_eq!(count_words("- [x] done"), 2);
    assert_eq!(count_words("a - b"), 2);
}

#[tokio::test]
async fn old_word_counts_are_refreshed() {
    let (srv, tok) = setup().await;
    put(&srv, &tok, "2026-12-05", "| a | b |").await;
    sqlx::query("UPDATE journal_entries SET word_count = 99")
        .execute(&srv.pool)
        .await
        .unwrap();
    assert_eq!(refresh_journal_word_counts(&srv.pool).await.unwrap(), 1);
    assert_eq!(
        srv.sql_i64("SELECT word_count FROM journal_entries").await,
        2
    );
    assert_eq!(refresh_journal_word_counts(&srv.pool).await.unwrap(), 0);
}

async fn month_has_journal(srv: &TestServer, tok: &str, day: usize) -> Value {
    let month = srv
        .json(Method::GET, "/api/v1/calendar/2026/12", Some(tok), None)
        .await;
    month["days"][day - 1]["has_journal"].clone()
}

#[tokio::test]
async fn journal_marks_calendar_and_export() {
    let (srv, tok) = setup().await;
    put(&srv, &tok, "2026-12-05", "A quiet walk.").await;
    assert_eq!(month_has_journal(&srv, &tok, 5).await, json!(true));
    assert_eq!(month_has_journal(&srv, &tok, 6).await, json!(false));

    let export = srv
        .json(Method::GET, "/api/v1/export/json", Some(&tok), None)
        .await;
    let rows = export["journal_entries"]
        .as_array()
        .expect("journal_entries");
    assert_eq!(rows.len(), 1, "{export}");
    assert_eq!(rows[0]["date"], "2026-12-05");
    assert_eq!(rows[0]["body"], "A quiet walk.");
    assert_eq!(rows[0]["word_count"], 3);

    put(&srv, &tok, "2026-12-05", "").await;
    assert_eq!(month_has_journal(&srv, &tok, 5).await, json!(false));
}

#[tokio::test]
async fn journal_sync_op() {
    let (srv, tok) = setup().await;
    let (status, res) = srv
        .req(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [
                { "op": "save_journal", "date": "2026-12-07", "body": "first" },
                { "op": "save_journal", "date": "2026-12-07", "body": "second try" },
                { "op": "save_journal", "date": "2026-12-08", "body": words(701) }
            ]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res["processed"], 2, "{res}");
    let errors = res["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{res}");
    assert!(errors[0].as_str().unwrap().starts_with("op[2]: "), "{res}");

    let got = get(&srv, &tok, "2026-12-07").await;
    assert_eq!(got["body"], "second try");
    assert_eq!(get(&srv, &tok, "2026-12-08").await["word_count"], 0);
}

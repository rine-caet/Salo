//! The daily journal: one markdown entry per day, at most 700 words.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::AppState;

pub const JOURNAL_MAX_WORDS: usize = 700;
pub const JOURNAL_MAX_CHARS: usize = 10_000;

/// Characters that are markdown marks; a run made only of them is not a word.
const MARKS: &str = "#*_~`|-+=:>.![]()";

/// Words are runs of non-whitespace (`char::is_whitespace`) with at least one character that is
/// not a markdown mark, so `| a | b |` is 2 words. The web app counts the same way.
pub fn count_words(s: &str) -> usize {
    s.split(char::is_whitespace)
        .filter(|w| !w.is_empty() && !w.chars().all(|c| MARKS.contains(c)))
        .count()
}

/// Brings every stored `word_count` up to the current rule (entries saved before markdown
/// counted marks as words). Returns the number of rows changed.
pub async fn refresh_journal_word_counts(pool: &SqlitePool) -> sqlx::Result<u64> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query("SELECT user_id, date, body, word_count FROM journal_entries")
        .fetch_all(&mut *tx)
        .await?;
    let mut changed = 0;
    for r in rows {
        let words = count_words(r.get::<&str, _>("body")) as i64;
        if words != r.get::<i64, _>("word_count") {
            sqlx::query("UPDATE journal_entries SET word_count = ? WHERE user_id = ? AND date = ?")
                .bind(words)
                .bind(r.get::<&str, _>("user_id"))
                .bind(r.get::<&str, _>("date"))
                .execute(&mut *tx)
                .await?;
            changed += 1;
        }
    }
    tx.commit().await?;
    Ok(changed)
}

#[derive(Debug, Serialize)]
pub struct JournalEntryDto {
    pub date: String,
    pub body: String,
    pub word_count: i64,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PutJournalRequest {
    pub body: String,
}

/// `GET /api/v1/journal/{date}`: the day's entry, or an empty one.
pub async fn get_journal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
) -> AppResult<Json<JournalEntryDto>> {
    validate_iso_date(&date)?;
    Ok(Json(load_entry(&state.pool, &user.user_id, &date).await?))
}

/// `PUT /api/v1/journal/{date}`: saves the trimmed text; blank deletes the entry.
pub async fn put_journal(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Json(req): Json<PutJournalRequest>,
) -> AppResult<Json<JournalEntryDto>> {
    Ok(Json(
        put_journal_internal(&state.pool, &user.user_id, &date, &req.body).await?,
    ))
}

pub(crate) async fn put_journal_internal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    body: &str,
) -> AppResult<JournalEntryDto> {
    validate_iso_date(date)?;
    let body = body.trim_matches(char::is_whitespace);
    if body.chars().count() > JOURNAL_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "journal entry must be at most {JOURNAL_MAX_CHARS} characters"
        )));
    }
    let words = count_words(body);
    if words > JOURNAL_MAX_WORDS {
        return Err(AppError::BadRequest(format!(
            "journal entry must be at most {JOURNAL_MAX_WORDS} words"
        )));
    }
    if body.is_empty() {
        sqlx::query("DELETE FROM journal_entries WHERE user_id = ? AND date = ?")
            .bind(user_id)
            .bind(date)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            r#"
            INSERT INTO journal_entries (user_id, date, body, word_count, updated_at)
            VALUES (?, ?, ?, ?, ?)
            ON CONFLICT(user_id, date) DO UPDATE SET
                body = excluded.body,
                word_count = excluded.word_count,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(user_id)
        .bind(date)
        .bind(body)
        .bind(words as i64)
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    }
    load_entry(pool, user_id, date).await
}

async fn load_entry(pool: &SqlitePool, user_id: &str, date: &str) -> AppResult<JournalEntryDto> {
    let row = sqlx::query(
        "SELECT body, word_count, updated_at FROM journal_entries WHERE user_id = ? AND date = ?",
    )
    .bind(user_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some(r) => JournalEntryDto {
            date: date.to_string(),
            body: r.get("body"),
            word_count: r.get("word_count"),
            updated_at: Some(r.get("updated_at")),
        },
        None => JournalEntryDto {
            date: date.to_string(),
            body: String::new(),
            word_count: 0,
            updated_at: None,
        },
    })
}

/// The dates in `[from, to]` that have a journal entry.
pub(crate) async fn journal_dates(
    pool: &SqlitePool,
    user_id: &str,
    from: &str,
    to: &str,
) -> AppResult<std::collections::HashSet<String>> {
    let rows = sqlx::query(
        "SELECT date FROM journal_entries WHERE user_id = ? AND date >= ? AND date <= ?",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| r.get("date")).collect())
}

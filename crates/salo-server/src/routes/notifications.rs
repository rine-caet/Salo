//! Tag-based upcoming task reminders (7-day default lead time) and optional `ntfy` push scheduler.

use std::collections::HashSet;
use std::time::Duration;

use axum::extract::State;
use axum::Json;
use chrono::{NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct NotificationSettingsDto {
    pub user_id: String,
    pub enabled: bool,
    pub lead_days: i64,
    pub remind_tags: Vec<String>,
    pub notify_hour: i64,
    pub ntfy_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNotificationSettingsRequest {
    pub enabled: Option<bool>,
    pub lead_days: Option<i64>,
    pub remind_tags: Option<Vec<String>>,
    pub notify_hour: Option<i64>,
    pub ntfy_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpcomingReminderDto {
    pub task_id: String,
    pub title: String,
    pub notes: Option<String>,
    pub due_date: String,
    pub days_until_due: i64,
    pub matched_tags: Vec<String>,
    pub trigger_key: String,
    /// `normal` or `urgent`; urgent to-dos are reminded with or without a matching tag.
    pub priority: String,
}

#[derive(Debug, Serialize)]
pub struct UpcomingRemindersResponse {
    pub enabled: bool,
    pub lead_days: i64,
    pub remind_tags: Vec<String>,
    pub reminders: Vec<UpcomingReminderDto>,
}

fn validate_ntfy_url(raw: &str, allow_private: bool) -> AppResult<String> {
    let trimmed = raw.trim();
    if !allow_private {
        let parsed = crate::providers::web_import::validate_public_url(trimmed)?;
        return Ok(parsed.to_string());
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::BadRequest("invalid ntfy_url".to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(AppError::BadRequest(
                "ntfy_url must use http:// or https://".to_string(),
            ))
        }
    }
    if parsed.host_str().is_none() {
        return Err(AppError::BadRequest(
            "ntfy_url must include a valid host".to_string(),
        ));
    }
    Ok(parsed.to_string())
}

pub async fn ensure_notification_settings(pool: &SqlitePool, user_id: &str) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO notification_settings (user_id, updated_at)
        VALUES (?, ?)
        "#,
    )
    .bind(user_id)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn load_notification_settings(
    pool: &SqlitePool,
    user_id: &str,
) -> AppResult<NotificationSettingsDto> {
    ensure_notification_settings(pool, user_id).await?;
    let row = sqlx::query(
        r#"
        SELECT user_id, enabled, lead_days, remind_tags_json, notify_hour, ntfy_url, updated_at
        FROM notification_settings
        WHERE user_id = ?
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let tags_raw: String = row.get("remind_tags_json");
    let remind_tags = serde_json::from_str::<Vec<String>>(&tags_raw)
        .unwrap_or_else(|_| vec!["urgent".to_string(), "important".to_string()]);

    Ok(NotificationSettingsDto {
        user_id: row.get("user_id"),
        enabled: row.get::<i64, _>("enabled") != 0,
        lead_days: row.get("lead_days"),
        remind_tags,
        notify_hour: row.get("notify_hour"),
        ntfy_url: row.get("ntfy_url"),
        updated_at: row.get("updated_at"),
    })
}

/// Open, dated to-dos due within the lead window that carry a reminder tag or are urgent.
pub async fn compute_upcoming_reminders(
    pool: &SqlitePool,
    settings: &NotificationSettingsDto,
    today: NaiveDate,
) -> AppResult<Vec<UpcomingReminderDto>> {
    if !settings.enabled {
        return Ok(Vec::new());
    }

    let wanted_tags: HashSet<String> = settings
        .remind_tags
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    // One row per tag (or a single row with no tag), so untagged urgent to-dos are seen too.
    let rows = sqlx::query(
        r#"
        SELECT t.id AS task_id, t.title, t.notes, t.due_date, t.priority, ut.name AS tag_name
        FROM tasks t
        LEFT JOIN task_tags tt ON tt.task_id = t.id
        LEFT JOIN user_tags ut ON ut.id = tt.tag_id
        WHERE t.user_id = ?
          AND t.kind = 'todo'
          AND t.archived = 0
          AND t.completed = 0
          AND t.due_date IS NOT NULL
        ORDER BY t.due_date ASC, t.title ASC
        "#,
    )
    .bind(&settings.user_id)
    .fetch_all(pool)
    .await?;

    let mut grouped: std::collections::BTreeMap<String, UpcomingReminderDto> =
        std::collections::BTreeMap::new();

    for row in rows {
        let task_id: String = row.get("task_id");
        let due_date_str: String = row.get("due_date");
        let priority: String = row.get("priority");
        let matched_tag = row
            .get::<Option<String>, _>("tag_name")
            .filter(|name| wanted_tags.contains(&name.trim().to_lowercase()));
        if matched_tag.is_none() && priority != "urgent" {
            continue;
        }

        let Ok(due_date) = NaiveDate::parse_from_str(&due_date_str, "%Y-%m-%d") else {
            continue;
        };
        let days_until = (due_date - today).num_days();
        if days_until < 0 || days_until > settings.lead_days {
            continue;
        }

        let trigger_key = format!("lead_{}_due_{}", settings.lead_days, due_date_str);
        let entry = grouped
            .entry(task_id.clone())
            .or_insert_with(|| UpcomingReminderDto {
                task_id,
                title: row.get("title"),
                notes: row.get("notes"),
                due_date: due_date_str.clone(),
                days_until_due: days_until,
                matched_tags: Vec::new(),
                trigger_key,
                priority,
            });
        if let Some(tag_name) = matched_tag {
            if !entry
                .matched_tags
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&tag_name))
            {
                entry.matched_tags.push(tag_name);
            }
        }
    }

    let mut out: Vec<UpcomingReminderDto> = grouped.into_values().collect();
    out.sort_by(|a, b| {
        a.days_until_due
            .cmp(&b.days_until_due)
            .then_with(|| a.title.cmp(&b.title))
    });
    Ok(out)
}

/// `GET /api/v1/notifications/settings`
pub async fn get_notification_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<NotificationSettingsDto>> {
    Ok(Json(
        load_notification_settings(&state.pool, &user.user_id).await?,
    ))
}

/// `PUT /api/v1/notifications/settings`
pub async fn put_notification_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpdateNotificationSettingsRequest>,
) -> AppResult<Json<NotificationSettingsDto>> {
    let current = load_notification_settings(&state.pool, &user.user_id).await?;
    let enabled = req.enabled.unwrap_or(current.enabled);

    let lead_days = match req.lead_days {
        Some(days) => {
            if !(0..=30).contains(&days) {
                return Err(AppError::BadRequest(
                    "lead_days must be between 0 and 30".to_string(),
                ));
            }
            days
        }
        None => current.lead_days,
    };

    let notify_hour = match req.notify_hour {
        Some(hr) => {
            if !(0..=23).contains(&hr) {
                return Err(AppError::BadRequest(
                    "notify_hour must be between 0 and 23".to_string(),
                ));
            }
            hr
        }
        None => current.notify_hour,
    };

    let remind_tags = match req.remind_tags {
        Some(tags) => tags
            .into_iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty() && t.chars().count() <= 32)
            .collect::<Vec<_>>(),
        None => current.remind_tags,
    };

    let ntfy_url = match req.ntfy_url {
        Some(Some(raw)) if !raw.trim().is_empty() => Some(validate_ntfy_url(&raw, user.is_admin)?),
        Some(_) => None,
        None => current.ntfy_url,
    };

    let tags_json =
        serde_json::to_string(&remind_tags).map_err(|e| AppError::Internal(e.to_string()))?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE notification_settings
        SET enabled = ?, lead_days = ?, remind_tags_json = ?, notify_hour = ?, ntfy_url = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(if enabled { 1_i64 } else { 0_i64 })
    .bind(lead_days)
    .bind(&tags_json)
    .bind(notify_hour)
    .bind(&ntfy_url)
    .bind(&now)
    .bind(&user.user_id)
    .execute(&state.pool)
    .await?;

    Ok(Json(
        load_notification_settings(&state.pool, &user.user_id).await?,
    ))
}

/// `GET /api/v1/notifications/upcoming`
pub async fn get_upcoming_reminders(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<UpcomingRemindersResponse>> {
    let settings = load_notification_settings(&state.pool, &user.user_id).await?;
    let today = Utc::now().date_naive();
    let reminders = compute_upcoming_reminders(&state.pool, &settings, today).await?;
    Ok(Json(UpcomingRemindersResponse {
        enabled: settings.enabled,
        lead_days: settings.lead_days,
        remind_tags: settings.remind_tags,
        reminders,
    }))
}

/// Admins may point ntfy at their own network; members go through the public-only client.
fn ntfy_client(state: &AppState, is_admin: bool) -> &reqwest::Client {
    if is_admin {
        &state.http
    } else {
        &state.public_http
    }
}

/// Posts to ntfy. A title that is not plain ASCII can't be an HTTP header, so it goes in the
/// `title` query parameter, which ntfy reads the same way.
async fn post_ntfy_message(
    http: &reqwest::Client,
    url: &str,
    title: &str,
    body: &str,
) -> AppResult<()> {
    let mut target = reqwest::Url::parse(url)
        .map_err(|_| AppError::BadRequest("invalid ntfy_url".to_string()))?;
    let plain = title.bytes().all(|b| (0x20..0x7f).contains(&b));
    if !plain {
        target.query_pairs_mut().append_pair("title", title);
    }
    let mut req = http.post(target).header("Priority", "default");
    if plain {
        req = req.header("Title", title);
    }
    let resp = req.body(body.to_string()).send().await.map_err(|e| {
        AppError::BadRequest(format!(
            "ntfy request failed: {}",
            crate::providers::web_import::error_chain(&e)
        ))
    })?;
    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "ntfy returned HTTP {}",
            resp.status()
        )));
    }
    Ok(())
}

/// `POST /api/v1/notifications/test`
pub async fn send_test_notification(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<serde_json::Value>> {
    let settings = load_notification_settings(&state.pool, &user.user_id).await?;
    let today = Utc::now().date_naive();
    let upcoming = compute_upcoming_reminders(&state.pool, &settings, today).await?;

    if let Some(ref url) = settings.ntfy_url {
        let body = if upcoming.is_empty() {
            format!(
                "Salo Quests test reminder ({}-day lead time, tags: {}).",
                settings.lead_days,
                settings.remind_tags.join(", ")
            )
        } else {
            format!(
                "Salo Quests test: {} upcoming tagged task(s). Next: {} (due {}).",
                upcoming.len(),
                upcoming[0].title,
                upcoming[0].due_date
            )
        };
        post_ntfy_message(
            ntfy_client(&state, user.is_admin),
            url,
            "Salo Quests Reminder Test",
            &body,
        )
        .await?;
        Ok(Json(serde_json::json!({
            "ok": true,
            "delivered_via": "ntfy",
            "upcoming_count": upcoming.len()
        })))
    } else {
        Ok(Json(serde_json::json!({
            "ok": true,
            "delivered_via": "local_only",
            "upcoming_count": upcoming.len()
        })))
    }
}

async fn run_notification_tick(state: &AppState) -> AppResult<()> {
    let now_utc = Utc::now();
    let current_hour = i64::from(now_utc.hour());
    let today = now_utc.date_naive();

    let rows = sqlx::query(
        r#"
        SELECT ns.user_id, u.is_admin
        FROM notification_settings ns
        JOIN users u ON u.id = ns.user_id
        WHERE ns.enabled = 1 AND ns.ntfy_url IS NOT NULL AND TRIM(ns.ntfy_url) != ''
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    for row in rows {
        let user_id: String = row.get("user_id");
        let http = ntfy_client(state, row.get::<i64, _>("is_admin") != 0);
        let settings = load_notification_settings(&state.pool, &user_id).await?;
        if current_hour < settings.notify_hour {
            continue;
        }
        let Some(ref ntfy_url) = settings.ntfy_url else {
            continue;
        };

        let reminders = compute_upcoming_reminders(&state.pool, &settings, today).await?;
        for rem in reminders {
            let already_sent: i64 = sqlx::query_scalar(
                r#"
                SELECT COUNT(*) FROM sent_notifications
                WHERE user_id = ? AND task_id = ? AND trigger_key = ?
                "#,
            )
            .bind(&user_id)
            .bind(&rem.task_id)
            .bind(&rem.trigger_key)
            .fetch_one(&state.pool)
            .await?;
            if already_sent > 0 {
                continue;
            }

            let when_text = match rem.days_until_due {
                0 => "due today".to_string(),
                1 => "due tomorrow".to_string(),
                d => format!("due in {d} days"),
            };
            let title = format!("Salo Quest Due: {}", rem.title);
            let label = if rem.matched_tags.is_empty() {
                format!("priority: {}", rem.priority)
            } else {
                format!("tags: {}", rem.matched_tags.join(", "))
            };
            let body = format!(
                "{} is {} ({}) [{}]",
                rem.title, when_text, rem.due_date, label
            );

            if let Err(err) = post_ntfy_message(http, ntfy_url, &title, &body).await {
                tracing::warn!(user_id = %user_id, error = %err, "failed to deliver ntfy notification");
                continue;
            }

            sqlx::query(
                r#"
                INSERT OR IGNORE INTO sent_notifications (id, user_id, task_id, trigger_key, sent_at)
                VALUES (?, ?, ?, ?, ?)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&user_id)
            .bind(&rem.task_id)
            .bind(&rem.trigger_key)
            .bind(now_utc.to_rfc3339())
            .execute(&state.pool)
            .await?;
        }
    }
    Ok(())
}

/// Spawns the background Tokio reminder loop (runs every 30 minutes).
pub fn spawn_notification_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(1800));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        // Skip immediate startup tick so server boot finishes cleanly before first check.
        ticker.tick().await;
        loop {
            ticker.tick().await;
            if let Err(err) = run_notification_tick(&state).await {
                tracing::warn!(error = %err, "notification scheduler tick failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Serves one request and returns its head (request line and headers).
    async fn capture_one() -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/salo-topic", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let mut head = Vec::new();
            loop {
                let n = sock.read(&mut buf).await.unwrap();
                head.extend_from_slice(&buf[..n]);
                if n == 0 || head.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}")
                .await
                .unwrap();
            String::from_utf8_lossy(&head).to_string()
        });
        (url, handle)
    }

    #[tokio::test]
    async fn non_ascii_titles_are_delivered() {
        let (url, server) = capture_one().await;
        post_ntfy_message(
            &reqwest::Client::new(),
            &url,
            "Salo Quest Due: 買い物",
            "買い物 is due today",
        )
        .await
        .expect("delivered");
        let head = server.await.unwrap();
        let line = head.lines().next().unwrap();
        let target =
            reqwest::Url::parse(&format!("http://x{}", line.split(' ').nth(1).unwrap())).unwrap();
        let title: Vec<_> = target.query_pairs().filter(|(k, _)| k == "title").collect();
        assert_eq!(title.len(), 1, "{head}");
        assert_eq!(title[0].1, "Salo Quest Due: 買い物");
    }

    #[tokio::test]
    async fn ascii_titles_stay_in_the_header() {
        let (url, server) = capture_one().await;
        post_ntfy_message(&reqwest::Client::new(), &url, "Salo Quest Due: Seeds", "x")
            .await
            .expect("delivered");
        let head = server.await.unwrap().to_ascii_lowercase();
        assert!(head.contains("title: salo quest due: seeds"), "{head}");
        assert!(head.starts_with("post /salo-topic http/1.1"), "{head}");
    }
}

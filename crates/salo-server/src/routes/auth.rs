//! Authentication, token rotation, and admin invite-code routes.

use axum::extract::{Path, State};
use axum::Json;
use chrono::{Duration, Utc};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::{
    generate_refresh_token, hash_password, hash_token, sign_access_token, verify_password, AuthUser,
};
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    pub invite_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize)]
pub struct MemberDto {
    pub id: String,
    pub username: String,
    pub is_admin: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct TemporaryPasswordDto {
    pub temporary_password: String,
}

#[derive(Debug, Serialize)]
pub struct AuthUserDto {
    pub id: String,
    pub username: String,
    pub is_admin: bool,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: AuthUserDto,
}

#[derive(Debug, Serialize)]
pub struct InviteDto {
    pub code: String,
    pub created_at: String,
    pub expires_at: String,
    pub used_by: Option<String>,
}

/// Registers the first admin account or an invited family/friend account.
pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> AppResult<Json<AuthResponse>> {
    let username = req.username.trim().to_string();
    let n = username.chars().count();
    if !(3..=32).contains(&n) {
        return Err(AppError::BadRequest(
            "username must be between 3 and 32 characters".to_string(),
        ));
    }
    validate_new_password(&req.password)?;

    state.login_limiter.check_and_record_with_limit(
        "register:__global__",
        10,
        std::time::Duration::from_secs(600),
    )?;
    state.login_limiter.check_and_record_with_limit(
        &format!("register:{username}"),
        5,
        std::time::Duration::from_secs(600),
    )?;

    let existing_users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&state.pool)
        .await?;
    let is_first_user = existing_users == 0;

    let mut tx = state.pool.begin().await?;

    let invite_code_used = if is_first_user {
        None
    } else {
        let code = req
            .invite_code
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                AppError::Forbidden("an invite code is required to register".to_string())
            })?
            .to_uppercase();

        let invite_row = sqlx::query("SELECT used_by, expires_at FROM invite_codes WHERE code = ?")
            .bind(&code)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::Forbidden("invalid invite code".to_string()))?;

        let used_by: Option<String> = invite_row.get("used_by");
        if used_by.is_some() {
            return Err(AppError::Forbidden(
                "invite code has already been used".to_string(),
            ));
        }

        let expires_at: String = invite_row.get("expires_at");
        let parsed_exp = chrono::DateTime::parse_from_rfc3339(&expires_at)
            .map_err(|_| AppError::Internal("invalid invite expiration timestamp".to_string()))?;
        if parsed_exp < Utc::now() {
            return Err(AppError::Forbidden("invite code has expired".to_string()));
        }

        Some(code)
    };

    let duplicate: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(&username)
        .fetch_optional(&mut *tx)
        .await?;
    if duplicate.is_some() {
        return Err(AppError::Conflict("username is already taken".to_string()));
    }

    let user_id = Uuid::new_v4().to_string();
    let password_hash = hash_password(&req.password)?;
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO users (id, username, password_hash, is_admin, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&user_id)
    .bind(&username)
    .bind(&password_hash)
    .bind(i32::from(is_first_user))
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    // New accounts start on Meadow linen. Accounts made before 0.3.2 with no preferences row
    // keep reading Walnut, the stored default.
    sqlx::query(
        "INSERT OR IGNORE INTO user_preferences (user_id, theme, updated_at) VALUES (?, 'meadow', ?)",
    )
    .bind(&user_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    if let Some(code) = invite_code_used {
        sqlx::query("UPDATE invite_codes SET used_by = ? WHERE code = ?")
            .bind(&user_id)
            .bind(&code)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    state.login_limiter.reset(&format!("register:{username}"));

    issue_auth_tokens(&state, &user_id, &username, is_first_user).await
}

/// Logs in with username + password, protected by per-username rate limiting.
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let username = req.username.trim();
    state.login_limiter.check_and_record(username)?;

    let row =
        sqlx::query("SELECT id, username, password_hash, is_admin FROM users WHERE username = ?")
            .bind(username)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::Unauthorized("invalid username or password".to_string()))?;

    let stored_hash: String = row.get("password_hash");
    if !verify_password(&req.password, &stored_hash) {
        return Err(AppError::Unauthorized(
            "invalid username or password".to_string(),
        ));
    }

    state.login_limiter.reset(username);

    let user_id: String = row.get("id");
    let canonical_username: String = row.get("username");
    let is_admin: i64 = row.get("is_admin");

    issue_auth_tokens(&state, &user_id, &canonical_username, is_admin != 0).await
}

/// Rotates a valid refresh token and issues a fresh access/refresh token pair.
pub async fn refresh(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> AppResult<Json<AuthResponse>> {
    let token_hash = hash_token(req.refresh_token.trim());
    let mut tx = state.pool.begin().await?;

    let row = sqlx::query(
        r#"
        SELECT rt.id AS token_id, rt.expires_at, rt.revoked_at,
               u.id AS user_id, u.username, u.is_admin
        FROM refresh_tokens rt
        JOIN users u ON u.id = rt.user_id
        WHERE rt.token_hash = ?
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("invalid refresh token".to_string()))?;

    let revoked: Option<String> = row.get("revoked_at");
    if revoked.is_some() {
        return Err(AppError::Unauthorized(
            "refresh token has been revoked".to_string(),
        ));
    }

    let expires_at: String = row.get("expires_at");
    let exp_dt = chrono::DateTime::parse_from_rfc3339(&expires_at)
        .map_err(|_| AppError::Internal("invalid refresh token expiry".to_string()))?;
    if exp_dt < Utc::now() {
        return Err(AppError::Unauthorized("refresh token expired".to_string()));
    }

    let token_id: String = row.get("token_id");
    sqlx::query("UPDATE refresh_tokens SET revoked_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(&token_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    let user_id: String = row.get("user_id");
    let username: String = row.get("username");
    let is_admin: i64 = row.get("is_admin");

    issue_auth_tokens(&state, &user_id, &username, is_admin != 0).await
}

/// Revokes a refresh token on logout.
pub async fn logout(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let token_hash = hash_token(req.refresh_token.trim());
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = ? WHERE token_hash = ? AND revoked_at IS NULL",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(&token_hash)
    .execute(&state.pool)
    .await?;

    Ok(Json(serde_json::json!({ "ok": true })))
}

/// The password rule shared by registration, password change and reset: at least 8 characters.
pub fn validate_new_password(password: &str) -> AppResult<()> {
    if password.chars().count() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".to_string(),
        ));
    }
    Ok(())
}

/// Sets a user's password and revokes every refresh token they hold, in one transaction.
pub async fn set_password_and_revoke(
    pool: &SqlitePool,
    user_id: &str,
    new_password: &str,
) -> AppResult<()> {
    let hash = hash_password(new_password)?;
    let mut tx = pool.begin().await?;
    let changed = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if changed == 0 {
        return Err(AppError::NotFound("user not found".to_string()));
    }
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// A random temporary password such as `k7mq-x2pw-9hzt` (no look-alike characters).
pub fn generate_temporary_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::thread_rng();
    let chars: Vec<char> = (0..12)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Gives a user a fresh temporary password and signs them out everywhere; returns the password.
pub async fn reset_password_internal(pool: &SqlitePool, user_id: &str) -> AppResult<String> {
    let temporary = generate_temporary_password();
    set_password_and_revoke(pool, user_id, &temporary).await?;
    Ok(temporary)
}

/// `POST /auth/password`: changes the signed-in user's password. Every other session's refresh
/// token is revoked; the reply carries a fresh pair for this one.
pub async fn change_password(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<Json<AuthResponse>> {
    let limit_key = format!("password:{}", auth.user_id);
    state.login_limiter.check_and_record(&limit_key)?;

    let row = sqlx::query("SELECT username, password_hash, is_admin FROM users WHERE id = ?")
        .bind(&auth.user_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::Unauthorized("account not found".to_string()))?;
    let stored_hash: String = row.get("password_hash");
    // 400, not 401: the session is fine, only the typed password is wrong.
    if !verify_password(&req.current_password, &stored_hash) {
        return Err(AppError::BadRequest(
            "current password is incorrect".to_string(),
        ));
    }
    validate_new_password(&req.new_password)?;

    set_password_and_revoke(&state.pool, &auth.user_id, &req.new_password).await?;
    state.login_limiter.reset(&limit_key);

    let username: String = row.get("username");
    let is_admin: i64 = row.get("is_admin");
    issue_auth_tokens(&state, &auth.user_id, &username, is_admin != 0).await
}

/// `GET /admin/users`: every account on the server (Admin only).
pub async fn list_users(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<MemberDto>>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }
    let rows = sqlx::query(
        "SELECT id, username, is_admin, created_at FROM users ORDER BY created_at ASC, username ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| MemberDto {
                id: r.get("id"),
                username: r.get("username"),
                is_admin: r.get::<i64, _>("is_admin") != 0,
                created_at: r.get("created_at"),
            })
            .collect(),
    ))
}

/// `POST /admin/users/{id}/reset-password`: a temporary password for another member (Admin only).
pub async fn admin_reset_password(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> AppResult<Json<TemporaryPasswordDto>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }
    if user_id == auth.user_id {
        return Err(AppError::BadRequest(
            "use Change password for your own account".to_string(),
        ));
    }
    let temporary_password = reset_password_internal(&state.pool, &user_id).await?;
    Ok(Json(TemporaryPasswordDto { temporary_password }))
}

/// Generates a 7-day invite code (Admin only).
pub async fn create_invite(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<InviteDto>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }

    let code = generate_invite_code();
    let now = Utc::now();
    let expires = now + Duration::days(7);
    let now_s = now.to_rfc3339();
    let exp_s = expires.to_rfc3339();

    sqlx::query(
        "INSERT INTO invite_codes (code, created_by, used_by, expires_at, created_at) VALUES (?, ?, NULL, ?, ?)",
    )
    .bind(&code)
    .bind(&auth.user_id)
    .bind(&exp_s)
    .bind(&now_s)
    .execute(&state.pool)
    .await?;

    Ok(Json(InviteDto {
        code,
        created_at: now_s,
        expires_at: exp_s,
        used_by: None,
    }))
}

/// Lists all invite codes created by admins (Admin only).
pub async fn list_invites(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<InviteDto>>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }

    let rows = sqlx::query(
        "SELECT code, created_at, expires_at, used_by FROM invite_codes ORDER BY created_at DESC",
    )
    .fetch_all(&state.pool)
    .await?;

    let invites = rows
        .into_iter()
        .map(|r| InviteDto {
            code: r.get("code"),
            created_at: r.get("created_at"),
            expires_at: r.get("expires_at"),
            used_by: r.get("used_by"),
        })
        .collect();

    Ok(Json(invites))
}

async fn issue_auth_tokens(
    state: &AppState,
    user_id: &str,
    username: &str,
    is_admin: bool,
) -> AppResult<Json<AuthResponse>> {
    let access_token = sign_access_token(&state.config.jwt_secret, user_id, username, is_admin)?;
    let (refresh_raw, refresh_hash) = generate_refresh_token();
    let rt_id = Uuid::new_v4().to_string();
    let expires_at = (Utc::now() + Duration::days(30)).to_rfc3339();

    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at, revoked_at) VALUES (?, ?, ?, ?, NULL)",
    )
    .bind(&rt_id)
    .bind(user_id)
    .bind(&refresh_hash)
    .bind(&expires_at)
    .execute(&state.pool)
    .await?;

    Ok(Json(AuthResponse {
        access_token,
        refresh_token: refresh_raw,
        user: AuthUserDto {
            id: user_id.to_string(),
            username: username.to_string(),
            is_admin,
        },
    }))
}

fn generate_invite_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::thread_rng();
    let part: String = (0..8)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect();
    format!("SALO-{}-{}", &part[..4], &part[4..])
}

//! Argon2id password hashing, JWT access tokens, refresh tokens, and login rate limiting.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use chrono::Utc;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::AppError;
use crate::AppState;

const ACCESS_TTL_SECS: i64 = 3600;
const LOGIN_WINDOW: Duration = Duration::from_secs(300);
const LOGIN_MAX_ATTEMPTS: usize = 15;

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    username: String,
    is_admin: bool,
    exp: usize,
    iat: usize,
}

/// Authenticated user extracted from `Authorization: Bearer <jwt>`.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
    pub username: String,
    pub is_admin: bool,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("missing authorization header".to_string()))?;

        let token = header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("invalid bearer token format".to_string()))?;

        let decoded = decode::<Claims>(
            token,
            &DecodingKey::from_secret(state.config.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| AppError::Unauthorized("invalid or expired access token".to_string()))?;

        Ok(Self {
            user_id: decoded.claims.sub,
            username: decoded.claims.username,
            is_admin: decoded.claims.is_admin,
        })
    }
}

/// Hashes a password with Argon2id and a fresh random salt.
pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))
}

/// Verifies a plaintext password against an Argon2id PHC hash string.
pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Signs a short-lived JWT access token for an authenticated user.
pub fn sign_access_token(
    secret: &str,
    user_id: &str,
    username: &str,
    is_admin: bool,
) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: user_id.to_string(),
        username: username.to_string(),
        is_admin,
        iat: now as usize,
        exp: (now + ACCESS_TTL_SECS) as usize,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("jwt signing failed: {e}")))
}

/// Generates a random opaque refresh token and its SHA-256 hex digest.
pub fn generate_refresh_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let raw = hex::encode(bytes);
    let hash = hash_token(&raw);
    (raw, hash)
}

/// Returns the SHA-256 hex digest for a raw refresh token.
pub fn hash_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

/// Simple sliding-window in-memory rate limiter for login attempts.
#[derive(Default)]
pub struct LoginRateLimiter {
    attempts: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl LoginRateLimiter {
    /// Checks whether a login attempt for `key` is within default rate limits, recording the attempt.
    pub fn check_and_record(&self, key: &str) -> Result<(), AppError> {
        self.check_and_record_with_limit(key, LOGIN_MAX_ATTEMPTS, LOGIN_WINDOW)
    }

    /// Checks whether an attempt for `key` is within custom `max_attempts` / `window` bounds.
    pub fn check_and_record_with_limit(
        &self,
        key: &str,
        max_attempts: usize,
        window: Duration,
    ) -> Result<(), AppError> {
        let now = Instant::now();
        let normalized = key.trim().to_lowercase();
        let mut map = self
            .attempts
            .lock()
            .map_err(|_| AppError::Internal("rate limiter lock poisoned".to_string()))?;
        let queue = map.entry(normalized).or_default();

        while let Some(&front) = queue.front() {
            if now.duration_since(front) > window {
                queue.pop_front();
            } else {
                break;
            }
        }

        if queue.len() >= max_attempts {
            return Err(AppError::TooManyRequests(
                "too many attempts; please wait a few minutes".to_string(),
            ));
        }
        queue.push_back(now);
        Ok(())
    }

    /// Clears recorded failures upon a successful login.
    pub fn reset(&self, key: &str) {
        if let Ok(mut map) = self.attempts.lock() {
            map.remove(&key.trim().to_lowercase());
        }
    }
}

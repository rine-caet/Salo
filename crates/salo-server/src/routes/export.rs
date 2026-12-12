//! Personal data ownership exports (JSON and CSV).

use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use serde_json::json;
use sqlx::Row;

use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::routes::profile::load_profile;
use crate::AppState;

/// Exports all user profile, weight, recipe, diary, and exercise data as JSON.
pub async fn export_json(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<impl IntoResponse> {
    let profile = load_profile(&state.pool, &auth.user_id).await?;

    let weight_rows = sqlx::query(
        "SELECT id, logged_date, weight_kg, note, created_at FROM weight_logs WHERE user_id = ? ORDER BY logged_date ASC",
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;
    let weights: Vec<_> = weight_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<String, _>("id"),
                "logged_date": r.get::<String, _>("logged_date"),
                "weight_kg": r.get::<f64, _>("weight_kg"),
                "note": r.get::<Option<String>, _>("note"),
                "created_at": r.get::<String, _>("created_at"),
            })
        })
        .collect();

    let diary_rows = sqlx::query(
        r#"
        SELECT id, logged_date, meal_slot, food_name_snapshot, food_source_snapshot,
               portion_label, amount, gram_weight, snapshot_kcal, snapshot_protein,
               snapshot_carbs, snapshot_fat, snapshot_fiber, snapshot_sugar, snapshot_sodium_mg
        FROM diary_entries
        WHERE user_id = ? AND deleted_at IS NULL
        ORDER BY logged_date ASC, created_at ASC
        "#,
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;
    let diary: Vec<_> = diary_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<String, _>("id"),
                "logged_date": r.get::<String, _>("logged_date"),
                "meal_slot": r.get::<String, _>("meal_slot"),
                "food_name": r.get::<String, _>("food_name_snapshot"),
                "food_source": r.get::<String, _>("food_source_snapshot"),
                "portion_label": r.get::<String, _>("portion_label"),
                "amount": r.get::<f64, _>("amount"),
                "gram_weight": r.get::<f64, _>("gram_weight"),
                "kcal": r.get::<f64, _>("snapshot_kcal"),
                "protein_g": r.get::<f64, _>("snapshot_protein"),
                "carbs_g": r.get::<f64, _>("snapshot_carbs"),
                "fat_g": r.get::<f64, _>("snapshot_fat"),
                "fiber_g": r.get::<f64, _>("snapshot_fiber"),
                "sugar_g": r.get::<f64, _>("snapshot_sugar"),
                "sodium_mg": r.get::<f64, _>("snapshot_sodium_mg"),
            })
        })
        .collect();

    let ex_rows = sqlx::query(
        r#"
        SELECT id, logged_date, activity_name, met_value, duration_min, calories_burned
        FROM exercise_entries
        WHERE user_id = ? AND deleted_at IS NULL
        ORDER BY logged_date ASC, created_at ASC
        "#,
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;
    let exercises: Vec<_> = ex_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<String, _>("id"),
                "logged_date": r.get::<String, _>("logged_date"),
                "activity_name": r.get::<String, _>("activity_name"),
                "met_value": r.get::<Option<f64>, _>("met_value"),
                "duration_min": r.get::<f64, _>("duration_min"),
                "calories_burned": r.get::<f64, _>("calories_burned"),
            })
        })
        .collect();

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"salo-export.json\"".parse().unwrap(),
    );

    Ok((
        headers,
        Json(json!({
            "app": "Salo",
            "exported_at": Utc::now().to_rfc3339(),
            "username": auth.username,
            "profile": profile,
            "weights": weights,
            "diary_entries": diary,
            "exercise_entries": exercises,
        })),
    ))
}

/// Exports the user's diary food entries as an RFC-4180 CSV spreadsheet.
pub async fn export_csv(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<impl IntoResponse> {
    let rows = sqlx::query(
        r#"
        SELECT logged_date, meal_slot, food_name_snapshot, portion_label, amount, gram_weight,
               snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat,
               snapshot_fiber, snapshot_sugar, snapshot_sodium_mg
        FROM diary_entries
        WHERE user_id = ? AND deleted_at IS NULL
        ORDER BY logged_date ASC, created_at ASC
        "#,
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    let mut out = String::from(
        "date,meal_slot,food_name,portion,amount,grams,kcal,protein_g,carbs_g,fat_g,fiber_g,sugar_g,sodium_mg\n",
    );

    for r in rows {
        let line = format!(
            "{},{},{},{},{:.2},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1}\n",
            csv_escape(r.get::<String, _>("logged_date")),
            csv_escape(r.get::<String, _>("meal_slot")),
            csv_escape(r.get::<String, _>("food_name_snapshot")),
            csv_escape(r.get::<String, _>("portion_label")),
            r.get::<f64, _>("amount"),
            r.get::<f64, _>("gram_weight"),
            r.get::<f64, _>("snapshot_kcal"),
            r.get::<f64, _>("snapshot_protein"),
            r.get::<f64, _>("snapshot_carbs"),
            r.get::<f64, _>("snapshot_fat"),
            r.get::<f64, _>("snapshot_fiber"),
            r.get::<f64, _>("snapshot_sugar"),
            r.get::<f64, _>("snapshot_sodium_mg"),
        );
        out.push_str(&line);
    }

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        "text/csv; charset=utf-8".parse().unwrap(),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"salo-diary.csv\"".parse().unwrap(),
    );

    Ok((headers, out))
}

fn csv_escape(s: String) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

//! Personal data ownership exports (JSON and CSV).

use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use serde_json::{json, Map, Value};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::routes::preferences::get_preferences_internal;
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

    let workout_routines = export_routines(&state.pool, &auth.user_id).await?;
    let workout_sessions = export_sessions(&state.pool, &auth.user_id).await?;
    let weight_milestones = export_rows(
        &state.pool,
        "SELECT id, label, target_kg, start_kg, start_date, target_date, created_at, updated_at \
         FROM weight_milestones WHERE user_id = ? ORDER BY created_at ASC, id ASC",
        &auth.user_id,
        &[
            ("id", Col::Text),
            ("label", Col::Text),
            ("target_kg", Col::Real),
            ("start_kg", Col::Real),
            ("start_date", Col::Text),
            ("target_date", Col::OptText),
            ("created_at", Col::Text),
            ("updated_at", Col::Text),
        ],
    )
    .await?;
    let pantry_items = export_rows(
        &state.pool,
        "SELECT food_id, added_at FROM pantry_items WHERE user_id = ? ORDER BY added_at ASC, food_id ASC",
        &auth.user_id,
        &[("food_id", Col::Text), ("added_at", Col::Text)],
    )
    .await?;
    let journal_entries = export_rows(
        &state.pool,
        "SELECT date, body, word_count, updated_at FROM journal_entries WHERE user_id = ? ORDER BY date ASC",
        &auth.user_id,
        &[
            ("date", Col::Text),
            ("body", Col::Text),
            ("word_count", Col::Int),
            ("updated_at", Col::Text),
        ],
    )
    .await?;
    let daily_recaps = export_rows(
        &state.pool,
        "SELECT date, note, hearth_claimed_at, updated_at FROM daily_recaps WHERE user_id = ? ORDER BY date ASC",
        &auth.user_id,
        &[
            ("date", Col::Text),
            ("note", Col::OptText),
            ("hearth_claimed_at", Col::OptText),
            ("updated_at", Col::Text),
        ],
    )
    .await?;
    let water_entries = export_rows(
        &state.pool,
        "SELECT entry_date AS date, ml, created_at FROM water_entries \
         WHERE user_id = ? AND deleted_at IS NULL ORDER BY entry_date ASC, created_at ASC",
        &auth.user_id,
        &[
            ("date", Col::Text),
            ("ml", Col::Int),
            ("created_at", Col::Text),
        ],
    )
    .await?;
    let preferences = get_preferences_internal(&state.pool, &auth.user_id).await?;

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
            "workout_routines": workout_routines,
            "workout_sessions": workout_sessions,
            "weight_milestones": weight_milestones,
            "pantry_items": pantry_items,
            "daily_recaps": daily_recaps,
            "journal_entries": journal_entries,
            "water_entries": water_entries,
            "preferences": preferences,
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

/// Column type of a generic export row.
#[derive(Clone, Copy)]
enum Col {
    Text,
    OptText,
    Int,
    Real,
    OptReal,
    OptInt,
}

fn row_to_json(r: &SqliteRow, cols: &[(&str, Col)]) -> Value {
    let mut m = Map::new();
    for (name, kind) in cols {
        let v = match kind {
            Col::Text => json!(r.get::<String, _>(*name)),
            Col::OptText => json!(r.get::<Option<String>, _>(*name)),
            Col::Int => json!(r.get::<i64, _>(*name)),
            Col::OptInt => json!(r.get::<Option<i64>, _>(*name)),
            Col::Real => json!(r.get::<f64, _>(*name)),
            Col::OptReal => json!(r.get::<Option<f64>, _>(*name)),
        };
        m.insert((*name).to_string(), v);
    }
    Value::Object(m)
}

async fn export_rows(
    pool: &SqlitePool,
    sql: &str,
    bind: &str,
    cols: &[(&str, Col)],
) -> AppResult<Vec<Value>> {
    let rows = sqlx::query(sql).bind(bind).fetch_all(pool).await?;
    Ok(rows.iter().map(|r| row_to_json(r, cols)).collect())
}

const ROUTINE_EXERCISE_COLS: &[(&str, Col)] = &[
    ("id", Col::Text),
    ("position", Col::Int),
    ("name", Col::Text),
    ("target_sets", Col::Int),
    ("target_reps", Col::Int),
    ("weight_kg", Col::OptReal),
    ("rest_sec", Col::OptInt),
];

/// All of the user's routines (archived included) with exercises and schedule history.
async fn export_routines(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT id, name, sort_order, archived, created_at, updated_at \
         FROM workout_routines WHERE user_id = ? ORDER BY sort_order ASC, created_at ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let mut routine = row_to_json(
            r,
            &[
                ("id", Col::Text),
                ("name", Col::Text),
                ("sort_order", Col::Int),
                ("archived", Col::Int),
                ("created_at", Col::Text),
                ("updated_at", Col::Text),
            ],
        );
        let id: String = r.get("id");
        let exercises = export_rows(
            pool,
            "SELECT id, position, name, target_sets, target_reps, weight_kg, rest_sec \
             FROM workout_routine_exercises WHERE routine_id = ? ORDER BY position ASC",
            &id,
            ROUTINE_EXERCISE_COLS,
        )
        .await?;
        let history = export_rows(
            pool,
            "SELECT effective_from, weekday_mask FROM workout_routine_schedules \
             WHERE routine_id = ? ORDER BY effective_from ASC",
            &id,
            &[("effective_from", Col::Text), ("weekday_mask", Col::Int)],
        )
        .await?;
        routine["exercises"] = json!(exercises);
        routine["schedule_history"] = json!(history);
        out.push(routine);
    }
    Ok(out)
}

/// All of the user's sessions with their exercises, each carrying its sets.
async fn export_sessions(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT id, date, routine_id, routine_name, status, started_at, completed_at, created_at, updated_at \
         FROM workout_sessions WHERE user_id = ? ORDER BY date ASC, id ASC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let mut session = row_to_json(
            r,
            &[
                ("id", Col::Text),
                ("date", Col::Text),
                ("routine_id", Col::OptText),
                ("routine_name", Col::Text),
                ("status", Col::Text),
                ("started_at", Col::OptText),
                ("completed_at", Col::OptText),
                ("created_at", Col::Text),
                ("updated_at", Col::Text),
            ],
        );
        let sid: String = r.get("id");
        let ex_rows = sqlx::query(
            "SELECT id, position, name, target_sets, target_reps, weight_kg, rest_sec, source_routine_exercise_id \
             FROM workout_session_exercises WHERE session_id = ? ORDER BY position ASC",
        )
        .bind(&sid)
        .fetch_all(pool)
        .await?;
        let mut exercises = Vec::with_capacity(ex_rows.len());
        for er in &ex_rows {
            let mut ex = row_to_json(er, ROUTINE_EXERCISE_COLS);
            ex["source_routine_exercise_id"] =
                json!(er.get::<Option<String>, _>("source_routine_exercise_id"));
            let eid: String = er.get("id");
            let sets = export_rows(
                pool,
                "SELECT id, set_index, weight_kg, reps, logged_at FROM workout_sets \
                 WHERE session_exercise_id = ? ORDER BY set_index ASC",
                &eid,
                &[
                    ("id", Col::Text),
                    ("set_index", Col::Int),
                    ("weight_kg", Col::OptReal),
                    ("reps", Col::Int),
                    ("logged_at", Col::Text),
                ],
            )
            .await?;
            ex["sets"] = json!(sets);
            exercises.push(ex);
        }
        session["exercises"] = json!(exercises);
        out.push(session);
    }
    Ok(out)
}

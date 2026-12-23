//! Personal data ownership exports (JSON and CSV).

use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use serde_json::{json, Map, Value};
use sqlx::sqlite::SqliteRow;
use sqlx::{Column, Row, SqlitePool, ValueRef};

use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::routes::preferences::get_preferences_internal;
use crate::routes::profile::load_profile;
use crate::AppState;

/// Every table holding a user's data, and where its rows appear in the JSON export. A test
/// fails when the schema gains a table that is in neither this list nor [`NOT_EXPORTED_TABLES`].
pub const EXPORTED_TABLES: &[(&str, &str)] = &[
    ("users", "account (id, username, is_admin, created_at only)"),
    ("user_profiles", "profile"),
    ("user_preferences", "preferences"),
    ("weight_logs", "weights"),
    ("weight_milestones", "weight_milestones"),
    ("diary_entries", "diary_entries"),
    ("exercise_entries", "exercise_entries"),
    ("daily_goal_snapshots", "daily_goal_snapshots"),
    ("foods", "custom_foods (the user's own)"),
    ("food_portions", "custom_foods[].portions"),
    ("recipes", "recipes"),
    ("recipe_ingredients", "recipes[].ingredients"),
    ("pantry_items", "pantry_items"),
    ("user_tags", "tags"),
    ("habits", "habits"),
    ("habit_tags", "habits[].tag_ids"),
    ("habit_logs", "habit_logs"),
    ("tasks", "tasks (dailies and to-dos)"),
    ("task_tags", "tasks[].tag_ids"),
    ("task_completions", "tasks[].completions"),
    ("task_recurrence_history", "tasks[].recurrence_history"),
    ("rpg_profiles", "hero"),
    ("rpg_daily_rewards", "hero_daily_rewards"),
    ("reward_events", "reward_events"),
    ("weekly_bosses", "weekly_bosses"),
    ("boss_badges", "boss_badges"),
    ("daily_recaps", "daily_recaps"),
    ("journal_entries", "journal_entries"),
    ("water_entries", "water_entries"),
    ("notification_settings", "notification_settings"),
    ("workout_routines", "workout_routines"),
    ("workout_routine_exercises", "workout_routines[].exercises"),
    (
        "workout_routine_schedules",
        "workout_routines[].schedule_history",
    ),
    ("workout_day_overrides", "workout_day_overrides"),
    ("workout_sessions", "workout_sessions"),
    ("workout_session_exercises", "workout_sessions[].exercises"),
    ("workout_sets", "workout_sessions[].exercises[].sets"),
];

/// Tables left out of the export, and why.
pub const NOT_EXPORTED_TABLES: &[(&str, &str)] = &[
    ("refresh_tokens", "sign-in secrets"),
    ("invite_codes", "server administration"),
    ("server_settings", "server-wide settings (USDA key)"),
    ("sent_notifications", "which reminders were already pushed"),
    (
        "weight_log_aliases",
        "sync bookkeeping: offline ids of merged rows",
    ),
    (
        "workout_session_aliases",
        "sync bookkeeping: offline ids of merged rows",
    ),
    (
        "workout_session_exercise_aliases",
        "sync bookkeeping: offline ids of merged rows",
    ),
    ("foods_fts", "search index, rebuilt from foods"),
    ("foods_fts_data", "search index internals"),
    ("foods_fts_idx", "search index internals"),
    ("foods_fts_content", "search index internals"),
    ("foods_fts_docsize", "search index internals"),
    ("foods_fts_config", "search index internals"),
    ("_sqlx_migrations", "schema version"),
];

/// Exports everything the user has made (see [`EXPORTED_TABLES`]) as JSON; never password hashes
/// or tokens, and never other members' data.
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
        SELECT id, logged_date, meal_slot, food_id, food_name_snapshot, food_source_snapshot,
               portion_label, portion_unit, amount, gram_weight, snapshot_kcal, snapshot_protein,
               snapshot_carbs, snapshot_fat, snapshot_fiber, snapshot_sugar, snapshot_sodium_mg,
               macros_overridden, created_at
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
                "food_id": r.get::<Option<String>, _>("food_id"),
                "portion_unit": r.get::<Option<String>, _>("portion_unit"),
                "macros_overridden": r.get::<i64, _>("macros_overridden") != 0,
                "created_at": r.get::<String, _>("created_at"),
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
        SELECT id, logged_date, activity_name, met_value, duration_min, calories_burned, created_at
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
                "created_at": r.get::<String, _>("created_at"),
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
    let pool = &state.pool;
    let uid = auth.user_id.as_str();

    let account = sqlx::query("SELECT id, username, is_admin, created_at FROM users WHERE id = ?")
        .bind(uid)
        .fetch_optional(pool)
        .await?
        .map(|r| {
            json!({
                "id": r.get::<String, _>("id"),
                "username": r.get::<String, _>("username"),
                "is_admin": r.get::<i64, _>("is_admin") != 0,
                "created_at": r.get::<String, _>("created_at"),
            })
        });
    let workout_day_overrides = all_rows(
        pool,
        "SELECT * FROM workout_day_overrides WHERE user_id = ? ORDER BY date ASC",
        uid,
    )
    .await?;
    let daily_goal_snapshots = all_rows(
        pool,
        "SELECT * FROM daily_goal_snapshots WHERE user_id = ? ORDER BY logged_date ASC",
        uid,
    )
    .await?;
    let tags = all_rows(
        pool,
        "SELECT * FROM user_tags WHERE user_id = ? ORDER BY created_at ASC, id ASC",
        uid,
    )
    .await?;
    let habits = export_habits(pool, uid).await?;
    let habit_logs = all_rows(
        pool,
        "SELECT * FROM habit_logs WHERE user_id = ? ORDER BY logged_date ASC, created_at ASC, id ASC",
        uid,
    )
    .await?;
    let tasks = export_tasks(pool, uid).await?;
    let custom_foods = export_custom_foods(pool, uid).await?;
    let recipes = export_recipes(pool, uid).await?;
    let hero = all_rows(pool, "SELECT * FROM rpg_profiles WHERE user_id = ?", uid)
        .await?
        .pop();
    let hero_daily_rewards = all_rows(
        pool,
        "SELECT * FROM rpg_daily_rewards WHERE user_id = ? ORDER BY log_date ASC",
        uid,
    )
    .await?;
    let reward_events = all_rows(
        pool,
        "SELECT * FROM reward_events WHERE user_id = ? ORDER BY occurred_on ASC, created_at ASC, id ASC",
        uid,
    )
    .await?;
    let weekly_bosses = all_rows(
        pool,
        "SELECT * FROM weekly_bosses WHERE user_id = ? ORDER BY week_start ASC",
        uid,
    )
    .await?;
    let boss_badges = all_rows(
        pool,
        "SELECT * FROM boss_badges WHERE user_id = ? ORDER BY week_start ASC",
        uid,
    )
    .await?;
    let notification_settings = all_rows(
        pool,
        "SELECT * FROM notification_settings WHERE user_id = ?",
        uid,
    )
    .await?
    .pop();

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
            "account": account,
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
            "workout_day_overrides": workout_day_overrides,
            "daily_goal_snapshots": daily_goal_snapshots,
            "tags": tags,
            "habits": habits,
            "habit_logs": habit_logs,
            "tasks": tasks,
            "custom_foods": custom_foods,
            "recipes": recipes,
            "hero": hero,
            "hero_daily_rewards": hero_daily_rewards,
            "reward_events": reward_events,
            "weekly_bosses": weekly_bosses,
            "boss_badges": boss_badges,
            "notification_settings": notification_settings,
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
        "SELECT id, name, short_name, sort_order, archived, created_at, updated_at \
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
                ("short_name", Col::OptText),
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

/// Columns never written to an export row: the owner is implied by the export itself.
const OWNER_COLUMNS: &[&str] = &["user_id", "owner_user_id"];

/// One row with every column, typed as SQLite stored it; `*_json` text is parsed back to JSON.
fn full_row_to_json(r: &SqliteRow) -> Value {
    let mut m = Map::new();
    for col in r.columns() {
        let name = col.name();
        if OWNER_COLUMNS.contains(&name) {
            continue;
        }
        let i = col.ordinal();
        let null = r.try_get_raw(i).map(|v| v.is_null()).unwrap_or(true);
        let v = if null {
            Value::Null
        } else if let Ok(n) = r.try_get::<i64, _>(i) {
            json!(n)
        } else if let Ok(f) = r.try_get::<f64, _>(i) {
            json!(f)
        } else if let Ok(t) = r.try_get::<String, _>(i) {
            if name.ends_with("_json") {
                serde_json::from_str(&t).unwrap_or(Value::String(t))
            } else {
                Value::String(t)
            }
        } else {
            Value::Null
        };
        m.insert(name.to_string(), v);
    }
    Value::Object(m)
}

/// Every column of the rows `sql` selects with one bound id.
async fn all_rows(pool: &SqlitePool, sql: &str, bind: &str) -> AppResult<Vec<Value>> {
    let rows = sqlx::query(sql).bind(bind).fetch_all(pool).await?;
    Ok(rows.iter().map(full_row_to_json).collect())
}

/// The first column of each row, as strings (ids of a link table).
async fn ids(pool: &SqlitePool, sql: &str, bind: &str) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar(sql).bind(bind).fetch_all(pool).await?)
}

async fn export_habits(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let mut habits = all_rows(
        pool,
        "SELECT * FROM habits WHERE user_id = ? ORDER BY created_at ASC, id ASC",
        user_id,
    )
    .await?;
    for h in &mut habits {
        let id = h["id"].as_str().unwrap_or_default().to_string();
        h["tag_ids"] = json!(
            ids(
                pool,
                "SELECT tag_id FROM habit_tags WHERE habit_id = ? ORDER BY tag_id",
                &id
            )
            .await?
        );
    }
    Ok(habits)
}

async fn export_tasks(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let mut tasks = all_rows(
        pool,
        "SELECT * FROM tasks WHERE user_id = ? ORDER BY created_at ASC, id ASC",
        user_id,
    )
    .await?;
    for t in &mut tasks {
        let id = t["id"].as_str().unwrap_or_default().to_string();
        t["tag_ids"] = json!(
            ids(
                pool,
                "SELECT tag_id FROM task_tags WHERE task_id = ? ORDER BY tag_id",
                &id
            )
            .await?
        );
        t["completions"] = json!(
            all_rows(
                pool,
                "SELECT completed_date, completed_at FROM task_completions \
                 WHERE task_id = ? ORDER BY completed_date ASC",
                &id,
            )
            .await?
        );
        t["recurrence_history"] = json!(
            all_rows(
                pool,
                "SELECT effective_from, recurrence_json FROM task_recurrence_history \
                 WHERE task_id = ? ORDER BY effective_from ASC",
                &id,
            )
            .await?
        );
    }
    Ok(tasks)
}

/// The user's own foods (custom foods and the foods behind recipes), with portions.
async fn export_custom_foods(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let mut foods = all_rows(
        pool,
        "SELECT * FROM foods WHERE owner_user_id = ? ORDER BY cached_at ASC, id ASC",
        user_id,
    )
    .await?;
    for f in &mut foods {
        let id = f["id"].as_str().unwrap_or_default().to_string();
        f["portions"] = json!(
            all_rows(
                pool,
                "SELECT id, label, gram_weight FROM food_portions WHERE food_id = ? ORDER BY rowid",
                &id,
            )
            .await?
        );
    }
    Ok(foods)
}

async fn export_recipes(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<Value>> {
    let mut recipes = all_rows(
        pool,
        "SELECT r.*, f.name AS name FROM recipes r LEFT JOIN foods f ON f.id = r.food_id \
         WHERE r.user_id = ? ORDER BY r.created_at ASC, r.id ASC",
        user_id,
    )
    .await?;
    for r in &mut recipes {
        let id = r["id"].as_str().unwrap_or_default().to_string();
        r["ingredients"] = json!(
            all_rows(
                pool,
                "SELECT id, ingredient_food_id, ingredient_name, amount, portion_label, gram_weight \
                 FROM recipe_ingredients WHERE recipe_id = ? ORDER BY rowid",
                &id,
            )
            .await?
        );
    }
    Ok(recipes)
}

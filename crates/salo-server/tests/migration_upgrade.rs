//! Upgrading a database created by 0.1.x (migrations 0001-0003) must keep every row.

use std::path::Path;
use std::str::FromStr;

use salo_server::db::init_db;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use tempfile::TempDir;

async fn count(pool: &SqlitePool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn scalar(pool: &SqlitePool, sql: &str) -> String {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn scalar_i64(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn exec(pool: &SqlitePool, sql: &str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

async fn open(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.to_string_lossy()))
        .unwrap()
        .create_if_missing(true)
        .foreign_keys(true);
    SqlitePoolOptions::new()
        .connect_with(options)
        .await
        .unwrap()
}

#[tokio::test]
async fn upgrade_from_v01_keeps_rows() {
    let dir = TempDir::new().unwrap();
    let mig_dir = dir.path().join("old_migrations");
    std::fs::create_dir_all(&mig_dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for name in [
        "0001_initial_schema.sql",
        "0002_server_settings.sql",
        "0003_quests_and_pixel_hero.sql",
    ] {
        std::fs::copy(src.join(name), mig_dir.join(name)).unwrap();
    }

    let db_path = dir.path().join("old.db");
    {
        let pool = open(&db_path).await;
        sqlx::migrate::Migrator::new(mig_dir.as_path())
            .await
            .unwrap()
            .run(&pool)
            .await
            .unwrap();

        let now = "2026-12-01T08:00:00+00:00";
        exec(&pool, &format!("INSERT INTO users (id, username, password_hash, is_admin, created_at) VALUES ('u1','rine','x',1,'{now}')")).await;
        for (i, w) in [75.0, 78.0, 75.0].iter().enumerate() {
            exec(&pool, &format!("INSERT INTO weight_logs (id, user_id, logged_date, weight_kg, created_at) VALUES ('w{i}','u1','2026-12-11',{w},'{now}')")).await;
        }
        for i in 0..2 {
            exec(&pool, &format!(
                "INSERT INTO diary_entries (id, user_id, logged_date, meal_slot, food_name_snapshot, food_source_snapshot, portion_label, amount, gram_weight, snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat, snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at) \
                 VALUES ('d{i}','u1','2026-12-11','lunch','Rice','custom','100 g',1,100,130,2,28,0,0,0,0,'{now}')")).await;
        }
        exec(&pool, &format!("INSERT INTO tasks (id, user_id, kind, title, recurrence_json, created_at, updated_at) VALUES ('t1','u1','daily','Stretch','{{\"type\":\"weekdays\",\"days\":[1,3,5]}}','{now}','{now}')")).await;
        exec(&pool, "INSERT INTO tasks (id, user_id, kind, title, recurrence_json, archived, created_at, updated_at) VALUES ('t3','u1','daily','Old habit','{\"type\":\"daily\"}',1,'2026-12-01T08:00:00+00:00','2026-12-10T09:00:00+00:00')").await;
        exec(&pool, &format!("INSERT INTO tasks (id, user_id, kind, title, created_at, updated_at) VALUES ('t2','u1','todo','Pay rent','{now}','{now}')")).await;
        exec(&pool, &format!("INSERT INTO user_tags (id, user_id, name, created_at) VALUES ('g1','u1','Urgent','{now}')")).await;
        exec(
            &pool,
            "INSERT INTO task_tags (task_id, tag_id) VALUES ('t2','g1')",
        )
        .await;
        pool.close().await;
    }

    let pool = init_db(&db_path).await.expect("upgrade");

    assert_eq!(count(&pool, "weight_logs").await, 3);
    assert_eq!(count(&pool, "diary_entries").await, 2);
    assert_eq!(
        scalar(&pool, "SELECT priority FROM tasks WHERE kind='todo'").await,
        "urgent"
    );
    assert_eq!(
        scalar(&pool, "SELECT priority FROM tasks WHERE kind='daily'").await,
        "normal"
    );
    assert_eq!(count(&pool, "task_recurrence_history").await, 3);
    assert_eq!(
        scalar(
            &pool,
            "SELECT effective_from FROM task_recurrence_history WHERE task_id='t1'"
        )
        .await,
        "2026-12-01"
    );
    assert_eq!(
        scalar(&pool, "SELECT effective_from || ' ' || recurrence_json FROM task_recurrence_history WHERE task_id='t3' AND effective_from > '2026-12-01'").await,
        "2026-12-10 {\"type\":\"weekdays\",\"days\":[]}"
    );
    assert_eq!(
        count(&pool, "task_tags").await,
        1,
        "urgent tag stays linked"
    );
    assert_eq!(
        scalar_i64(&pool, "SELECT macros_overridden FROM diary_entries LIMIT 1").await,
        0
    );
    let latest = salo_server::db::MIGRATOR
        .iter()
        .map(|m| m.version)
        .max()
        .unwrap();
    assert_eq!(
        scalar_i64(&pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        latest
    );
}

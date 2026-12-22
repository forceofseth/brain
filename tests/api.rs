use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use brain::{build_app, db, AppState};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

const TOKEN: &str = "test-token";

async fn test_app() -> (Router, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    let pool = db::connect_and_init(db_path.to_str().unwrap())
        .await
        .unwrap();
    let state = AppState {
        pool,
        token: Arc::new(TOKEN.to_string()),
    };
    (build_app(state), dir)
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    auth: bool,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    if auth {
        builder = builder.header("authorization", format!("Bearer {TOKEN}"));
    }
    let req = builder
        .body(Body::from(body.map(|b| b.to_string()).unwrap_or_default()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

#[tokio::test]
async fn health_needs_no_auth() {
    let (app, _dir) = test_app().await;
    let (status, _) = call(&app, "GET", "/health", None, false).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn notes_require_auth() {
    let (app, _dir) = test_app().await;
    let (status, _) = call(&app, "POST", "/notes", Some(json!({"content": "x"})), false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = call(&app, "GET", "/notes", None, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = call(&app, "GET", "/categories", None, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn wrong_token_rejected() {
    let (app, _dir) = test_app().await;
    let builder = Request::builder()
        .method("GET")
        .uri("/notes")
        .header("authorization", "Bearer wrong");
    let req = builder.body(Body::empty()).unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn capture_list_get_patch_delete_roundtrip() {
    let (app, _dir) = test_app().await;

    // capture
    let (status, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({
            "content": "hello brain",
            "source": "e2e",
            "space": "personal",
            "categories": ["alpha", "beta"]
        })),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["content"], "hello brain");
    assert_eq!(created["status"], "inbox");
    assert_eq!(created["categories"], json!(["alpha", "beta"]));
    assert!(created.get("category").is_none());
    assert!(created.get("tags").is_none());

    // list (includes categories per note)
    let (status, list) = call(&app, "GET", "/notes", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["categories"], json!(["alpha", "beta"]));

    // get single (with categories)
    let (status, got) = call(&app, "GET", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["content"], "hello brain");
    assert_eq!(got["categories"], json!(["alpha", "beta"]));

    // edit (categories replaced, sorted alphabetically in responses)
    let (status, patched) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({
            "status": "categorized",
            "categories": ["Work", "Finance"],
            "content": "hello brain v2"
        })),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["status"], "categorized");
    assert_eq!(patched["categories"], json!(["Finance", "Work"]));
    assert_eq!(patched["content"], "hello brain v2");
    assert!(patched.get("category").is_none());

    // delete
    let (status, _) = call(&app, "DELETE", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, "GET", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn categories_endpoint_counts_per_space() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "a", "space": "personal", "categories": ["finance"]})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "b", "space": "work", "categories": ["finance", "projects"]})),
        true,
    )
    .await;

    // global counts, sorted by name
    let (status, all) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(status, StatusCode::OK);
    let arr = all.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["name"], "finance");
    assert_eq!(arr[0]["count"], json!(2));
    assert_eq!(arr[1]["name"], "projects");
    assert_eq!(arr[1]["count"], json!(1));

    // counts restricted to one space
    let (status, work) = call(&app, "GET", "/categories?space=work", None, true).await;
    assert_eq!(status, StatusCode::OK);
    let arr = work.as_array().unwrap();
    assert_eq!(arr[0]["name"], "finance");
    assert_eq!(arr[0]["count"], json!(1));
    assert_eq!(arr[1]["name"], "projects");
    assert_eq!(arr[1]["count"], json!(1));

    // invalid space rejected
    let (status, _) = call(&app, "GET", "/categories?space=bogus", None, true).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn legacy_schema_is_migrated() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("legacy.db");

    // Build the slice-1 shape manually: single category column + tags tables.
    let opts = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);
    let pool = sqlx::SqlitePool::connect_with(opts).await.unwrap();
    sqlx::query(
        r#"CREATE TABLE notes (
            id TEXT PRIMARY KEY,
            content TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'web',
            space TEXT NOT NULL DEFAULT 'personal',
            status TEXT NOT NULL DEFAULT 'inbox',
            note_type TEXT NOT NULL DEFAULT 'note',
            due TEXT,
            category TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE)",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TABLE note_tags (note_id TEXT NOT NULL, tag_id INTEGER NOT NULL, PRIMARY KEY (note_id, tag_id))",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO notes (id, content, source, space, status, note_type, due, category, created_at, updated_at)
         VALUES ('n1', 'legacy note', 'web', 'personal', 'inbox', 'note', NULL, NULL, '2026-01-01', '2026-01-01')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO tags (name) VALUES ('legacytag')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO note_tags (note_id, tag_id) VALUES ('n1', 1)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    // connect_and_init runs the migration
    let pool = db::connect_and_init(db_path.to_str().unwrap())
        .await
        .unwrap();

    // old tables/column gone
    let tags_table: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='tags'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tags_table, 0);
    let category_column: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('notes') WHERE name='category'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(category_column, 0);

    // data preserved: note intact, tag became a category
    let note = db::find_note(&pool, "n1").await.unwrap().unwrap();
    assert_eq!(note.content, "legacy note");
    let categories = db::categories_for(&pool, "n1").await.unwrap();
    assert_eq!(categories, vec!["legacytag".to_string()]);

    // idempotent: running init again does not fail
    db::init(&pool).await.unwrap();
}

#[tokio::test]
async fn space_filter_works() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "private", "space": "personal"})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "business", "space": "work"})),
        true,
    )
    .await;

    let (status, work) = call(&app, "GET", "/notes?space=work", None, true).await;
    assert_eq!(status, StatusCode::OK);
    let arr = work.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["space"], "work");
    assert_eq!(arr[0]["content"], "business");

    let (_, all) = call(&app, "GET", "/notes", None, true).await;
    assert_eq!(all.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn status_filter_works() {
    let (app, _dir) = test_app().await;
    let (_, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "to file"})),
        true,
    )
    .await;
    let id = created["id"].as_str().unwrap();
    call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"status": "categorized"})),
        true,
    )
    .await;

    let (_, inbox) = call(&app, "GET", "/notes?status=inbox", None, true).await;
    assert_eq!(inbox.as_array().unwrap().len(), 0);
    let (_, categorized) = call(&app, "GET", "/notes?status=categorized", None, true).await;
    assert_eq!(categorized.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn reminder_requires_due() {
    let (app, _dir) = test_app().await;
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "call Sarah", "type": "reminder"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({
            "content": "call Sarah",
            "type": "reminder",
            "due": "2026-01-16T15:00:00Z"
        })),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["type"], "reminder");
    assert_eq!(created["due"], "2026-01-16T15:00:00Z");
}

#[tokio::test]
async fn invalid_values_rejected() {
    let (app, _dir) = test_app().await;

    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "x", "space": "secret"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = call(&app, "POST", "/notes", Some(json!({"content": "  "})), true).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "x", "type": "bogus"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unknown_note_returns_404() {
    let (app, _dir) = test_app().await;
    let (status, _) = call(&app, "GET", "/notes/does-not-exist", None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, "DELETE", "/notes/does-not-exist", None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

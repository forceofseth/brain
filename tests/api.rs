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

/// Mock AI provider for tests: returns canned JSON / text responses.
struct MockProvider {
    response: String,
    text_response: String,
}

#[async_trait::async_trait]
impl brain::ai::AiProvider for MockProvider {
    async fn generate_json(&self, _prompt: &str) -> Result<String, brain::ai::AiError> {
        Ok(self.response.clone())
    }
    async fn generate_text(&self, _prompt: &str) -> Result<String, brain::ai::AiError> {
        Ok(self.text_response.clone())
    }
}

fn mock_provider(response: &str) -> Arc<dyn brain::ai::AiProvider> {
    Arc::new(MockProvider {
        response: response.to_string(),
        text_response: response.to_string(),
    })
}

fn mock_provider_text(text: &str) -> Arc<dyn brain::ai::AiProvider> {
    Arc::new(MockProvider {
        response: "{}".to_string(),
        text_response: text.to_string(),
    })
}

/// Full test app: also returns the pool so tests can inspect ai_jobs/proposals.
async fn test_app_full(
    ai_response: &str,
    ai_enabled: bool,
) -> (Router, tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    let pool = db::connect_and_init(db_path.to_str().unwrap())
        .await
        .unwrap();
    let state = AppState {
        pool: pool.clone(),
        token: Arc::new(TOKEN.to_string()),
        ai_provider: mock_provider(ai_response),
        ai_enabled,
        push_public_key: Arc::new(String::new()),
    };
    (build_app(state), dir, pool)
}

async fn test_app() -> (Router, tempfile::TempDir) {
    let (app, dir, _pool) = test_app_full("{\"categories\": []}", false).await;
    (app, dir)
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
    assert!(created.get("space").is_none());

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
            "status": "overview",
            "categories": ["Work", "Finance"],
            "content": "hello brain v2"
        })),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["status"], "overview");
    assert_eq!(patched["categories"], json!(["Finance", "Work"]));
    assert_eq!(patched["content"], "hello brain v2");
    assert!(patched.get("category").is_none());

    // archive, then permanent delete (hard delete requires archived state)
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/archive"), None, true).await;
    assert_eq!(status, StatusCode::OK);

    // delete
    let (status, _) = call(&app, "DELETE", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, "GET", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // orphaned categories are cleaned up with the note
    let (_, cats) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(cats.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn archive_flow_hides_and_restores() {
    let (app, _dir) = test_app().await;
    let (_, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"title": "archivable", "content": "find me", "categories": ["Temp"]})),
        true,
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();

    // permanent delete on an ACTIVE note is refused
    let (status, _) = call(&app, "DELETE", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // archive
    let (status, archived) = call(&app, "POST", &format!("/notes/{id}/archive"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(archived["archived_at"].is_string());

    // hidden from default list, get, and search
    let (_, list) = call(&app, "GET", "/notes", None, true).await;
    assert_eq!(list.as_array().unwrap().len(), 0);
    let (status, _) = call(&app, "GET", &format!("/notes/{id}"), None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, results) = call(&app, "GET", "/search?q=find", None, true).await;
    assert_eq!(results.as_array().unwrap().len(), 0);

    // visible in archive mode
    let (_, list) = call(&app, "GET", "/notes?archived=true", None, true).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (status, got) = call(
        &app,
        "GET",
        &format!("/notes/{id}?archived=true"),
        None,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["title"], "archivable");
    let (_, results) = call(&app, "GET", "/search?q=find&archived=true", None, true).await;
    assert_eq!(results.as_array().unwrap().len(), 1);

    // category counts exclude archived notes
    let (_, cats) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(cats[0]["count"], json!(0));

    // unarchive restores everything
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/unarchive"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = call(&app, "GET", "/notes", None, true).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["categories"], json!(["Temp"]));
    let (_, cats) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(cats[0]["count"], json!(1));

    // archiving is idempotent
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/archive"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/archive"), None, true).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn categories_endpoint_counts() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "a", "categories": ["finance"]})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "b", "categories": ["finance", "projects"]})),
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
        Some(json!({"status": "overview"})),
        true,
    )
    .await;

    let (_, inbox) = call(&app, "GET", "/notes?status=inbox", None, true).await;
    assert_eq!(inbox.as_array().unwrap().len(), 0);
    let (_, overview) = call(&app, "GET", "/notes?status=overview", None, true).await;
    assert_eq!(overview.as_array().unwrap().len(), 1);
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
    // reminders bypass the inbox: they land directly in the overview
    assert_eq!(created["status"], "overview");
}

#[tokio::test]
async fn reminders_reject_inbox_and_categories() {
    let (app, _dir) = test_app().await;

    // categories on capture are rejected for reminders
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({
            "content": "call Sarah",
            "type": "reminder",
            "due": "2026-01-16T15:00:00Z",
            "categories": ["people"]
        })),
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
    let id = created["id"].as_str().unwrap();

    // PATCH to inbox is rejected
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"status": "inbox"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // PATCH categories are rejected
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"categories": ["people"]})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // but marking done works
    let (status, updated) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"status": "done"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["status"], "done");
}

#[tokio::test]
async fn invalid_values_rejected() {
    let (app, _dir) = test_app().await;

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

    // 'todo' is no longer a type — todo lists are notes with "- [ ]" content lines
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "x", "type": "todo"})),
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

#[tokio::test]
async fn title_roundtrip_and_default() {
    let (app, _dir) = test_app().await;

    // title optional on capture (old shortcut payloads keep working)
    let (status, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "no title here"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["title"], "");

    // title set on capture and editable via PATCH
    let (status, created) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"title": "Weekend in Ticino", "content": "train to Locarno"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["title"], "Weekend in Ticino");
    let id = created["id"].as_str().unwrap();

    let (status, patched) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"title": "Weekend in Tessin"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["title"], "Weekend in Tessin");
    assert_eq!(patched["content"], "train to Locarno");
}

#[tokio::test]
async fn full_text_search_finds_title_and_content() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"title": "Weekend in Ticino", "content": "train to Locarno"})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"title": "Podcast about sleep", "content": "why we wake up at 3 am"})),
        true,
    )
    .await;

    // match in title
    let (status, results) = call(&app, "GET", "/search?q=ticino", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(results.as_array().unwrap().len(), 1);
    assert_eq!(results[0]["title"], "Weekend in Ticino");

    // match in content, prefix matching
    let (_, results) = call(&app, "GET", "/search?q=wake", None, true).await;
    assert_eq!(results.as_array().unwrap().len(), 1);
    assert_eq!(results[0]["title"], "Podcast about sleep");

    // no match
    let (_, results) = call(&app, "GET", "/search?q=nonexistent", None, true).await;
    assert_eq!(results.as_array().unwrap().len(), 0);

    // search requires auth
    let (status, _) = call(&app, "GET", "/search?q=ticino", None, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn date_range_filter_works() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "fresh note"})),
        true,
    )
    .await;

    // everything is new: a since bound in the future excludes all
    let (_, results) = call(
        &app,
        "GET",
        "/notes?since=2999-01-01T00:00:00%2B00:00",
        None,
        true,
    )
    .await;
    assert_eq!(results.as_array().unwrap().len(), 0);

    // a since bound in the past includes all
    let (_, results) = call(
        &app,
        "GET",
        "/notes?since=2000-01-01T00:00:00%2B00:00",
        None,
        true,
    )
    .await;
    assert_eq!(results.as_array().unwrap().len(), 1);

    // until in the past excludes all
    let (_, results) = call(
        &app,
        "GET",
        "/notes?until=2000-01-01T00:00:00%2B00:00",
        None,
        true,
    )
    .await;
    assert_eq!(results.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn category_filter_matches_any() {
    let (app, _dir) = test_app().await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "a", "categories": ["Work"]})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "b", "categories": ["Family"]})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "c", "categories": ["Work", "Family"]})),
        true,
    )
    .await;
    call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "d", "categories": ["Health"]})),
        true,
    )
    .await;

    // ANY semantics: Work OR Family matches a, b, c (not d)
    let (status, results) = call(&app, "GET", "/notes?categories=Work,Family", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(results.as_array().unwrap().len(), 3);

    // combined with status filter: inbox + Work matches a and c (e is overview)
    let (_, results) = call(
        &app,
        "GET",
        "/notes?status=inbox&categories=Work",
        None,
        true,
    )
    .await;
    assert_eq!(results.as_array().unwrap().len(), 2);
    let contents: Vec<&str> = results
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["content"].as_str().unwrap())
        .collect();
    assert!(contents.contains(&"a") && contents.contains(&"c"));
}

#[tokio::test]
async fn category_management_create_and_delete() {
    let (app, _dir) = test_app().await;

    // create (idempotent)
    let (status, created) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "Work"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["name"], "Work");
    assert_eq!(created["count"], 0);
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "Work"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // empty / too-long names rejected
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "   "})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "x".repeat(61)})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // assign to a note -> count becomes 1
    let (_, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "x", "categories": ["Work"]})),
        true,
    )
    .await;
    let nid = note["id"].as_str().unwrap().to_string();
    let (_, list) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(list[0]["name"], "Work");
    assert_eq!(list[0]["count"], 1);

    // delete -> reports affected notes, note loses the category
    let (status, deleted) = call(&app, "DELETE", "/categories/Work", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["name"], "Work");
    assert_eq!(deleted["affected_notes"], 1);
    let (_, note_after) = call(&app, "GET", &format!("/notes/{nid}"), None, true).await;
    assert_eq!(note_after["categories"], json!([]));
    let (_, list2) = call(&app, "GET", "/categories", None, true).await;
    assert_eq!(list2, json!([]));

    // deleting again -> 404
    let (status, _) = call(&app, "DELETE", "/categories/Work", None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// --- AI categorization (slice 5) ------------------------------------------------

async fn job_count(pool: &sqlx::SqlitePool, status: &str) -> i64 {
    let (n,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM ai_jobs WHERE status = ?")
        .bind(status)
        .fetch_one(pool)
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn ai_enqueue_only_for_inbox_notes() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", true).await;

    // inbox note → job enqueued
    let (status, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "hello"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(job_count(&pool, "pending").await, 1);

    // duplicate create of same note impossible; reminder → no job
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "r", "type": "reminder", "due": "2026-01-01T10:00:00Z"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(job_count(&pool, "pending").await, 1);

    // AI disabled → no job at all
    let (app2, _dir2, pool2) = test_app_full("{\"categories\": []}", false).await;
    let (status, _) = call(&app2, "POST", "/notes", Some(json!({"content": "x"})), true).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(job_count(&pool2, "pending").await, 0);

    let _ = note;
}

#[tokio::test]
async fn ai_full_flow_propose_accept_reject() {
    let (app, _dir, pool) =
        test_app_full("{\"categories\": [\"Work\", \"Invented\", \"work\"]}", true).await;

    // existing category to propose from
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "Work"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // create inbox note → job pending
    let (_, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"title": "Quarterly report", "content": "numbers for work"})),
        true,
    )
    .await;
    let nid = note["id"].as_str().unwrap().to_string();
    assert_eq!(job_count(&pool, "pending").await, 1);

    // run the worker's job manually with the mock provider
    let now = chrono::Utc::now().to_rfc3339();
    let job = brain::db::claim_next_job(&pool, &now)
        .await
        .unwrap()
        .unwrap();
    let provider = mock_provider("{\"categories\": [\"Work\", \"Invented\", \"work\"]}");
    brain::ai::execute_job(&pool, provider.as_ref(), &job).await;
    assert_eq!(job_count(&pool, "done").await, 1);

    // proposals: "Work" kept (case-insensitive match, deduped), "Invented" dropped
    let (_, proposals) = call(&app, "GET", &format!("/notes/{nid}/proposals"), None, true).await;
    let arr = proposals.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["category_name"], "Work");
    assert_eq!(arr[0]["status"], "pending");
    let pid = arr[0]["id"].as_i64().unwrap();

    // note response carries the pending flag
    let (_, note_resp) = call(&app, "GET", &format!("/notes/{nid}"), None, true).await;
    assert_eq!(note_resp["has_pending_proposals"], true);

    // accept → category assigned, proposal accepted, flag cleared
    let (status, accepted) = call(
        &app,
        "POST",
        &format!("/proposals/{pid}/accept"),
        None,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(accepted["status"], "accepted");
    let (_, note_after) = call(&app, "GET", &format!("/notes/{nid}"), None, true).await;
    assert_eq!(note_after["categories"], json!(["Work"]));
    assert_eq!(note_after["has_pending_proposals"], false);
    // note stays in the inbox (accept ≠ filing)
    assert_eq!(note_after["status"], "inbox");

    // accepting again → 409
    let (status, _) = call(
        &app,
        "POST",
        &format!("/proposals/{pid}/accept"),
        None,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn ai_reject_and_reedit_rules() {
    let (app, _dir, pool) = test_app_full("{\"categories\": [\"Work\"]}", true).await;
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "Work"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "first version"})),
        true,
    )
    .await;
    let nid = note["id"].as_str().unwrap().to_string();

    // run job → proposal pending
    let now = chrono::Utc::now().to_rfc3339();
    let job = brain::db::claim_next_job(&pool, &now)
        .await
        .unwrap()
        .unwrap();
    let provider = mock_provider("{\"categories\": [\"Work\"]}");
    brain::ai::execute_job(&pool, provider.as_ref(), &job).await;
    let (_, proposals) = call(&app, "GET", &format!("/notes/{nid}/proposals"), None, true).await;
    let pid = proposals[0]["id"].as_i64().unwrap();

    // reject → note untouched, proposal rejected (kept as training data)
    let (status, rejected) = call(
        &app,
        "POST",
        &format!("/proposals/{pid}/reject"),
        None,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rejected["status"], "rejected");
    let (_, note_after) = call(&app, "GET", &format!("/notes/{nid}"), None, true).await;
    assert_eq!(note_after["categories"], json!([]));

    // re-edit while in inbox → pending proposals cleared + fresh job enqueued
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"content": "second version"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job_count(&pool, "pending").await, 1);

    // run the new job → new pending proposal
    let now = chrono::Utc::now().to_rfc3339();
    let job = brain::db::claim_next_job(&pool, &now)
        .await
        .unwrap()
        .unwrap();
    brain::ai::execute_job(&pool, provider.as_ref(), &job).await;
    let (_, proposals2) = call(&app, "GET", &format!("/notes/{nid}/proposals"), None, true).await;
    assert_eq!(proposals2.as_array().unwrap().len(), 2); // rejected (kept) + new pending
    assert_eq!(proposals2[0]["status"], "pending"); // pending first

    // move to overview → pending proposals dropped, no new job
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"status": "overview"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, proposals3) = call(&app, "GET", &format!("/notes/{nid}/proposals"), None, true).await;
    assert_eq!(
        proposals3
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["status"] == "pending")
            .count(),
        0
    );
    assert_eq!(job_count(&pool, "pending").await, 0);
}

/// Race guard: the worker checks the note's status before calling the model,
/// but the note can leave the inbox while the model is still generating.
/// insert_proposals must then drop the suggestions instead of landing them
/// on an overview/archived note.
#[tokio::test]
async fn ai_proposals_dropped_when_note_leaves_inbox_mid_generation() {
    let (app, _dir, pool) = test_app_full("{\"categories\": [\"Work\"]}", true).await;
    let (status, _) = call(
        &app,
        "POST",
        "/categories",
        Some(json!({"name": "Work"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // note created in the inbox, then moved out while "the model thinks"
    let (_, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "race test"})),
        true,
    )
    .await;
    let nid = note["id"].as_str().unwrap().to_string();
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"status": "overview"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let now = chrono::Utc::now().to_rfc3339();
    brain::db::insert_proposals(&pool, &nid, &["Work".to_string()], &now)
        .await
        .unwrap();
    let (_, proposals) = call(&app, "GET", &format!("/notes/{nid}/proposals"), None, true).await;
    assert_eq!(proposals.as_array().unwrap().len(), 0);

    // sanity: the same insert still works for a note that is in the inbox
    let (_, note2) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "inbox note"})),
        true,
    )
    .await;
    let nid2 = note2["id"].as_str().unwrap().to_string();
    brain::db::insert_proposals(&pool, &nid2, &["Work".to_string()], &now)
        .await
        .unwrap();
    let (_, proposals2) = call(&app, "GET", &format!("/notes/{nid2}/proposals"), None, true).await;
    assert_eq!(proposals2.as_array().unwrap().len(), 1);
}

/// Test app whose AI provider returns a canned plain-text rewrite.
async fn test_app_rewrite(
    text_response: &str,
    ai_enabled: bool,
) -> (Router, tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("test.db");
    let pool = db::connect_and_init(db_path.to_str().unwrap())
        .await
        .unwrap();
    let state = AppState {
        pool: pool.clone(),
        token: Arc::new(TOKEN.to_string()),
        ai_provider: mock_provider_text(text_response),
        ai_enabled,
        push_public_key: Arc::new(String::new()),
    };
    (build_app(state), dir, pool)
}

/// Like call(), but keeps the raw body text (error responses are plain text).
async fn call_raw(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    auth: bool,
) -> (StatusCode, String) {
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
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn ai_rewrite_happy_path_preserves_todos() {
    // the model only ever sees the prose; to-dos come back untouched
    let (app, _dir, _pool) =
        test_app_rewrite("Weekly training\n\n- hangboard on Monday", true).await;
    let (status, body) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "training for the week\n- [ ] buy chalk\n- [x] book gym"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["content"],
        json!("Weekly training\n\n- hangboard on Monday\n- [ ] buy chalk\n- [x] book gym")
    );

    // no to-dos in the note → plain rewritten prose
    let (status, body) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "training for the week"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["content"],
        json!("Weekly training\n\n- hangboard on Monday")
    );
}

#[tokio::test]
async fn ai_rewrite_excludes_todos_and_reattaches_verbatim() {
    // capturing mock: records the prompt the model actually receives
    struct Cap {
        seen: Arc<std::sync::Mutex<String>>,
    }
    #[async_trait::async_trait]
    impl brain::ai::AiProvider for Cap {
        async fn generate_json(&self, _p: &str) -> Result<String, brain::ai::AiError> {
            Ok("{}".into())
        }
        async fn generate_text(&self, p: &str) -> Result<String, brain::ai::AiError> {
            *self.seen.lock().unwrap() = p.to_string();
            Ok("Rewritten prose".into())
        }
    }
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let dir = tempfile::tempdir().unwrap();
    let pool = db::connect_and_init(dir.path().join("test.db").to_str().unwrap())
        .await
        .unwrap();
    let state = AppState {
        pool: pool.clone(),
        token: Arc::new(TOKEN.to_string()),
        ai_provider: Arc::new(Cap { seen: seen.clone() }),
        ai_enabled: true,
        push_public_key: Arc::new(String::new()),
    };
    let app = build_app(state);

    let (status, body) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "messy prose\n- [ ] buy chalk\n- [x] book gym"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // to-dos re-attached verbatim, original order, after the rewritten prose
    assert_eq!(
        body["content"],
        json!("Rewritten prose\n- [ ] buy chalk\n- [x] book gym")
    );
    // …and the model never saw them
    let prompt = seen.lock().unwrap().clone();
    assert!(prompt.contains("messy prose"));
    assert!(!prompt.contains("buy chalk"), "to-do leaked into prompt");
    assert!(!prompt.contains("book gym"), "to-do leaked into prompt");
    // the app renders plain text — the prompt must forbid markdown syntax
    assert!(prompt.contains("does NOT render markdown"));
}

#[tokio::test]
async fn ai_rewrite_guards() {
    // AI disabled → 503
    let (app, _dir, _pool) = test_app_rewrite("x", false).await;
    let (status, _) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "hello"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // empty content → 400
    let (app, _dir, _pool) = test_app_rewrite("x", true).await;
    let (status, _) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "   "})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // only to-do items, no prose → 422 nothing to rewrite
    let (status, text) = call_raw(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "- [ ] one\n- [x] two"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text.contains("nothing to rewrite"), "unexpected: {text}");

    // auth still required
    let (status, _) = call(
        &app,
        "POST",
        "/ai/rewrite",
        Some(json!({"content": "hello"})),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn ai_rewritten_flag_tracks_material_content_changes() {
    let (app, _dir) = test_app().await;

    // created as an AI rewrite → flagged
    let (_, note) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "rewritten text", "ai_rewritten": true})),
        true,
    )
    .await;
    let nid = note["id"].as_str().unwrap().to_string();
    assert_eq!(note["ai_rewritten"], json!(true));

    // saved again without any change → still flagged
    let (_, n2) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"title": "new title"})),
        true,
    )
    .await;
    assert_eq!(n2["ai_rewritten"], json!(true));

    // whitespace-only change → still flagged (not a proper change)
    let (_, n3) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"content": "  rewritten   text\n\n"})),
        true,
    )
    .await;
    assert_eq!(n3["ai_rewritten"], json!(true));

    // material change → flag clears, rewrite button reappears
    let (_, n4) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"content": "rewritten text plus new thoughts"})),
        true,
    )
    .await;
    assert_eq!(n4["ai_rewritten"], json!(false));

    // plain create without the flag → not flagged
    let (_, n5) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "plain note"})),
        true,
    )
    .await;
    assert_eq!(n5["ai_rewritten"], json!(false));

    // saving new AI output re-flags with the new content
    let (_, n6) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"content": "second rewrite", "ai_rewritten": true})),
        true,
    )
    .await;
    assert_eq!(n6["ai_rewritten"], json!(true));
    let (_, n7) = call(
        &app,
        "PATCH",
        &format!("/notes/{nid}"),
        Some(json!({"content": "second rewrite edited"})),
        true,
    )
    .await;
    assert_eq!(n7["ai_rewritten"], json!(false));
}

// --- Delivery: done endpoint, channels, scanner, daily nudge (spec 4.5/4.6) ---

/// Mock channel: records the messages it was asked to send; `fail` simulates
/// an unreachable push service. `attempts` counts every send call (including
/// failures) so retry behavior is observable.
#[derive(Default)]
struct MockChannel {
    sent: std::sync::Mutex<Vec<brain::delivery::PushMessage>>,
    attempts: std::sync::atomic::AtomicUsize,
    fail: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl brain::delivery::Channel for MockChannel {
    async fn send(&self, msg: &brain::delivery::PushMessage) -> Result<(), String> {
        self.attempts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("mock failure".to_string());
        }
        self.sent.lock().unwrap().push(msg.clone());
        Ok(())
    }
}

fn channels(
    ntfy: Option<Arc<MockChannel>>,
    webpush: Option<Arc<MockChannel>>,
) -> brain::delivery::ChannelSet {
    brain::delivery::ChannelSet {
        ntfy: ntfy.map(|c| c as Arc<dyn brain::delivery::Channel>),
        webpush: webpush.map(|c| c as Arc<dyn brain::delivery::Channel>),
    }
}

const BASE: &str = "https://brain.example.dev";

async fn create_reminder(app: &Router, content: &str, due: &str) -> String {
    let (status, note) = call(
        app,
        "POST",
        "/notes",
        Some(json!({"content": content, "type": "reminder", "due": due})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    note["id"].as_str().unwrap().to_string()
}

async fn notified_flags(pool: &sqlx::SqlitePool, id: &str) -> (bool, bool) {
    let row = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT notified_at, push_notified_at FROM notes WHERE id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    (row.0.is_some(), row.1.is_some())
}

#[tokio::test]
async fn done_endpoint_marks_reminder_done_idempotently() {
    let (app, _dir, _pool) = test_app_full("{\"categories\": []}", false).await;
    let id = create_reminder(&app, "call Sarah", "2025-01-15T09:00:00Z").await;

    let (status, body) = call(&app, "POST", &format!("/notes/{id}/done"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], json!("done"));

    // idempotent: marking done again returns the note as-is
    let (status, body) = call(&app, "POST", &format!("/notes/{id}/done"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], json!("done"));

    // unknown note → 404; missing auth → 401
    let (status, _) = call(&app, "POST", "/notes/nope/done", None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/done"), None, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn done_endpoint_rejects_archived_notes() {
    let (app, _dir, _pool) = test_app_full("{\"categories\": []}", false).await;
    let id = create_reminder(&app, "call Sarah", "2025-01-15T09:00:00Z").await;
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/archive"), None, true).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&app, "POST", &format!("/notes/{id}/done"), None, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn scanner_fires_due_reminders_once_per_channel() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();
    let future = (now + chrono::Duration::hours(1)).to_rfc3339();

    let due_id = create_reminder(&app, "due now", &past).await;
    create_reminder(&app, "due later", &future).await;
    // a plain note with a due date is not a reminder — never fires
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "plain note", "due": past})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let ntfy = Arc::new(MockChannel::default());
    let push = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), Some(push.clone()));

    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 1);
    assert_eq!(ntfy.sent.lock().unwrap().len(), 1);
    assert_eq!(push.sent.lock().unwrap().len(), 1);
    // deep link opens the note in the web UI (scoped: never hold the mock's
    // lock across an await — the next scan would deadlock on it)
    {
        let sent = ntfy.sent.lock().unwrap();
        let msg = &sent[0];
        assert!(
            msg.url.ends_with(&format!("/overview/{due_id}")),
            "unexpected url: {}",
            msg.url
        );
    }
    assert_eq!(notified_flags(&pool, &due_id).await, (true, true));

    // second round: nothing re-fires on either channel
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 0);
    assert_eq!(ntfy.sent.lock().unwrap().len(), 1);
    assert_eq!(push.sent.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn scanner_retries_only_the_failed_channel() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();
    let id = create_reminder(&app, "retry me", &past).await;

    let ntfy = Arc::new(MockChannel::default());
    let push = Arc::new(MockChannel::default());
    push.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let ch = channels(Some(ntfy.clone()), Some(push.clone()));

    // round 1: ntfy delivers, web push fails → not fully delivered
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 0);
    assert_eq!(notified_flags(&pool, &id).await, (true, false));
    assert_eq!(ntfy.attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(push.attempts.load(std::sync::atomic::Ordering::SeqCst), 1);

    // round 2 with a healthy push channel: ONLY web push re-sends
    push.fail.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 1);
    assert_eq!(ntfy.attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(push.attempts.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(notified_flags(&pool, &id).await, (true, true));
}

#[tokio::test]
async fn scanner_respects_channel_selection() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();

    // ntfy only: push flag untouched
    let id1 = create_reminder(&app, "ntfy only", &past).await;
    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 1);
    assert_eq!(notified_flags(&pool, &id1).await, (true, false));

    // web push only: id1 already fired on ntfy but is still pending for web
    // push (per-channel exactly-once), so BOTH reminders get their web push
    // delivery now; id2 has never fired on ntfy.
    let id2 = create_reminder(&app, "push only", &past).await;
    let push = Arc::new(MockChannel::default());
    let ch = channels(None, Some(push.clone()));
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 2);
    assert_eq!(notified_flags(&pool, &id1).await, (true, true));
    assert_eq!(notified_flags(&pool, &id2).await, (false, true));
    assert_eq!(push.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn scanner_skips_done_and_archived_reminders() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();

    let done_id = create_reminder(&app, "already done", &past).await;
    call(&app, "POST", &format!("/notes/{done_id}/done"), None, true).await;
    let archived_id = create_reminder(&app, "archived", &past).await;
    call(
        &app,
        "POST",
        &format!("/notes/{archived_id}/archive"),
        None,
        true,
    )
    .await;

    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 0);
    assert!(ntfy.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn editing_due_rearms_reminder_on_all_channels() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();
    let future = (now + chrono::Duration::hours(1)).to_rfc3339();

    let id = create_reminder(&app, "movable", &past).await;
    let ntfy = Arc::new(MockChannel::default());
    let push = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), Some(push.clone()));

    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 1);

    // moving the due date to the future re-arms: no fire while not due
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"due": future})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(notified_flags(&pool, &id).await, (false, false));
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 0);

    // moving it back to the past fires again on both channels
    let (status, _) = call(
        &app,
        "PATCH",
        &format!("/notes/{id}"),
        Some(json!({"due": past})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 1);
    assert_eq!(ntfy.sent.lock().unwrap().len(), 2);
    assert_eq!(push.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn scanner_accepts_both_rfc3339_due_variants() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let now = chrono::Utc::now();
    // the web UI sends `Z` (toISOString), the backend generates `+00:00`;
    // both must compare correctly as datetimes
    let zulu =
        (now - chrono::Duration::hours(1)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let offset = (now - chrono::Duration::hours(1)).to_rfc3339();
    assert!(zulu.ends_with('Z'));
    assert!(offset.ends_with("+00:00"));

    create_reminder(&app, "zulu variant", &zulu).await;
    create_reminder(&app, "offset variant", &offset).await;

    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);
    assert_eq!(brain::delivery::scan_due(&pool, &ch, now, BASE).await, 2);
}

// --- Daily nudge (spec 4.6) ---------------------------------------------------

fn nudge_cfg(time: &str, tz: chrono_tz::Tz) -> brain::delivery::NudgeConfig {
    brain::delivery::NudgeConfig {
        time: chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap(),
        tz,
    }
}

#[tokio::test]
async fn nudge_sends_count_and_inbox_link_once_per_day() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    // two inbox notes + one reminder (reminders bypass the inbox)
    for content in ["note one", "note two"] {
        let (status, _) = call(
            &app,
            "POST",
            "/notes",
            Some(json!({"content": content})),
            true,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    create_reminder(&app, "a reminder", "2025-01-15T09:00:00Z").await;

    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);
    let cfg = nudge_cfg("20:00", chrono_tz::UTC);
    let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();

    // before 20:00 → no send
    let before = day.and_hms_opt(19, 0, 0).unwrap().and_utc();
    assert!(!brain::delivery::maybe_nudge(&pool, &ch, &cfg, before, BASE).await);
    assert!(ntfy.sent.lock().unwrap().is_empty());

    // after 20:00 → sends with the live count and the inbox deep link
    let after = day.and_hms_opt(20, 30, 0).unwrap().and_utc();
    assert!(brain::delivery::maybe_nudge(&pool, &ch, &cfg, after, BASE).await);
    {
        let sent = ntfy.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].body, "2 notes waiting in your inbox");
        assert_eq!(sent[0].url, format!("{BASE}/inbox"));
    }

    // later the same day → no double send
    let later = day.and_hms_opt(22, 0, 0).unwrap().and_utc();
    assert!(!brain::delivery::maybe_nudge(&pool, &ch, &cfg, later, BASE).await);
    assert_eq!(ntfy.sent.lock().unwrap().len(), 1);

    // the next day → sends again
    let next_day = after + chrono::Duration::days(1);
    assert!(brain::delivery::maybe_nudge(&pool, &ch, &cfg, next_day, BASE).await);
    assert_eq!(ntfy.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn nudge_skips_empty_inbox_without_marking_the_day() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);
    let cfg = nudge_cfg("20:00", chrono_tz::UTC);
    let evening = chrono::NaiveDate::from_ymd_opt(2026, 1, 15)
        .unwrap()
        .and_hms_opt(20, 30, 0)
        .unwrap()
        .and_utc();

    // empty inbox → no nudge, and the day is NOT marked as sent…
    assert!(!brain::delivery::maybe_nudge(&pool, &ch, &cfg, evening, BASE).await);
    assert!(ntfy.sent.lock().unwrap().is_empty());

    // …so when a note arrives later that evening, the nudge still fires
    let (status, _) = call(
        &app,
        "POST",
        "/notes",
        Some(json!({"content": "late note"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(brain::delivery::maybe_nudge(&pool, &ch, &cfg, evening, BASE).await);
    assert_eq!(
        ntfy.sent.lock().unwrap()[0].body,
        "1 note waiting in your inbox"
    );
}

#[tokio::test]
async fn nudge_respects_timezone() {
    let (_app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;
    // Zurich in January is UTC+1: 20:00 local = 19:00 UTC
    let cfg = nudge_cfg("20:00", chrono_tz::Europe::Zurich);
    let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
    let ntfy = Arc::new(MockChannel::default());
    let ch = channels(Some(ntfy.clone()), None);

    // inbox non-empty so only the time gate decides
    db::set_kv(&pool, "seed", "1").await.unwrap();
    sqlx::query("INSERT INTO notes (id, title, content, source, status, note_type, created_at, updated_at)
                 VALUES ('n1', '', 'x', 'web', 'inbox', 'note', '2026-01-15T00:00:00Z', '2026-01-15T00:00:00Z')")
        .execute(&pool)
        .await
        .unwrap();

    // 18:30 UTC = 19:30 Zurich → before 20:00, no nudge
    let before = day.and_hms_opt(18, 30, 0).unwrap().and_utc();
    assert!(!brain::delivery::maybe_nudge(&pool, &ch, &cfg, before, BASE).await);

    // 19:30 UTC = 20:30 Zurich → after 20:00, nudge fires
    let after = day.and_hms_opt(19, 30, 0).unwrap().and_utc();
    assert!(brain::delivery::maybe_nudge(&pool, &ch, &cfg, after, BASE).await);
}

// --- Web push subscription API -------------------------------------------------

#[tokio::test]
async fn push_subscription_api_roundtrip() {
    let (app, _dir, pool) = test_app_full("{\"categories\": []}", false).await;

    // VAPID public key endpoint (empty string in tests — AppState default)
    let (status, body) = call(&app, "GET", "/push/vapid-public-key", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["publicKey"].is_string());

    let sub = json!({
        "endpoint": "https://push.example.com/sub/1",
        "keys": { "p256dh": "BPxTestKey", "auth": "authsecret" }
    });

    // subscribing requires auth
    let (status, _) = call(
        &app,
        "POST",
        "/push/subscriptions",
        Some(sub.clone()),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // subscribe
    let (status, _) = call(&app, "POST", "/push/subscriptions", Some(sub.clone()), true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let subs = brain::db::list_push_subscriptions(&pool).await.unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].endpoint, "https://push.example.com/sub/1");
    assert_eq!(subs[0].p256dh, "BPxTestKey");

    // re-subscribing the same endpoint updates instead of duplicating
    let (status, _) = call(&app, "POST", "/push/subscriptions", Some(sub), true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        brain::db::list_push_subscriptions(&pool)
            .await
            .unwrap()
            .len(),
        1
    );

    // invalid endpoint rejected
    let (status, _) = call(
        &app,
        "POST",
        "/push/subscriptions",
        Some(json!({"endpoint": "ftp://x", "keys": {"p256dh": "a", "auth": "b"}})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // unsubscribe
    let (status, _) = call(
        &app,
        "DELETE",
        "/push/subscriptions",
        Some(json!({"endpoint": "https://push.example.com/sub/1"})),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(brain::db::list_push_subscriptions(&pool)
        .await
        .unwrap()
        .is_empty());
}

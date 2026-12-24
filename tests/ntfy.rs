//! End-to-end test of the ntfy HTTP publish path: a real axum server plays
//! ntfy, the real NtfyNotifier publishes to it over HTTP. Verifies the
//! request URL, auth header and JSON body on the wire — not just via mocks.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use brain::models::Note;
use brain::ntfy::{NtfyConfig, NtfyNotifier, Notifier};
use serde_json::Value;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Received {
    requests: Arc<Mutex<Vec<(HeaderMap, Value)>>>,
}

async fn record(
    State(received): State<Received>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> &'static str {
    received.requests.lock().unwrap().push((headers, body));
    "ok"
}

async fn fail() -> StatusCode {
    StatusCode::INTERNAL_SERVER_ERROR
}

fn test_note() -> Note {
    Note {
        id: "abc123".to_string(),
        title: "Call Sarah".to_string(),
        content: "about the trip".to_string(),
        source: "web".to_string(),
        status: "overview".to_string(),
        note_type: "reminder".to_string(),
        due: Some("2025-01-15T09:00:00Z".to_string()),
        archived_at: None,
        ai_rewritten_content: None,
        notified_at: None,
        created_at: "2025-01-15T08:00:00Z".to_string(),
        updated_at: "2025-01-15T08:00:00Z".to_string(),
    }
}

fn config(base_url: String) -> NtfyConfig {
    NtfyConfig {
        base_url,
        topic: "brain-reminders".to_string(),
        token: Some("tk_secret".to_string()),
        app_base_url: "https://brain.example.dev".to_string(),
        poll_secs: 30,
    }
}

async fn spawn_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn notifier_publishes_json_with_auth_click_and_view_action() {
    let received = Received::default();
    let app = Router::new()
        .route("/", post(record))
        .with_state(received.clone());
    let base_url = spawn_server(app).await;

    NtfyNotifier::new(config(base_url))
        .send_reminder(&test_note())
        .await
        .unwrap();

    let requests = received.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (headers, body) = &requests[0];
    assert_eq!(headers["authorization"], "Bearer tk_secret");
    assert_eq!(body["topic"], "brain-reminders");
    assert_eq!(body["title"], "Call Sarah");
    assert_eq!(body["message"], "about the trip");
    assert_eq!(body["click"], "https://brain.example.dev/overview/abc123");
    assert_eq!(body["actions"][0]["action"], "view");
    assert_eq!(
        body["actions"][0]["url"],
        "https://brain.example.dev/overview/abc123"
    );
}

#[tokio::test]
async fn notifier_reports_http_errors() {
    let app = Router::new().route("/", post(fail));
    let base_url = spawn_server(app).await;

    let err = NtfyNotifier::new(config(base_url))
        .send_reminder(&test_note())
        .await
        .unwrap_err();
    assert!(err.0.contains("500"), "unexpected error: {err}");
}

#[tokio::test]
async fn notifier_sends_no_auth_header_without_token() {
    let received = Received::default();
    let app = Router::new()
        .route("/", post(record))
        .with_state(received.clone());
    let base_url = spawn_server(app).await;

    let mut cfg = config(base_url);
    cfg.token = None;
    NtfyNotifier::new(cfg)
        .send_reminder(&test_note())
        .await
        .unwrap();

    let requests = received.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].0.get("authorization").is_none());
}

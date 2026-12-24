//! Web push sender e2e: real VapidKeys + WebPushSender against a mock push
//! service (axum). Verifies the encrypted request shape on the wire
//! (VAPID Authorization, aes128gcm content encoding, TTL/Topic headers)
//! and dead-subscription cleanup — without needing to decrypt payloads.

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use brain::db;
use brain::delivery::{Channel, PushMessage};
use brain::webpush::{VapidKeys, WebPushSender};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

type RecordedRequests = Arc<Mutex<Vec<(HeaderMap, Vec<u8>)>>>;

#[derive(Clone, Default)]
struct MockPush {
    requests: RecordedRequests,
    status: Arc<AtomicU16>,
}

impl MockPush {
    fn with_status(status: u16) -> Self {
        let mock = Self::default();
        mock.status.store(status, Ordering::SeqCst);
        mock
    }
}

async fn handle(State(mock): State<MockPush>, headers: HeaderMap, body: Bytes) -> StatusCode {
    mock.requests.lock().unwrap().push((headers, body.to_vec()));
    StatusCode::from_u16(mock.status.load(Ordering::SeqCst)).unwrap()
}

async fn spawn_server(mock: MockPush) -> String {
    let app = Router::new()
        .route("/push/abc", post(handle))
        .with_state(mock);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/push/abc")
}

fn msg() -> PushMessage {
    PushMessage {
        title: "Reminder".to_string(),
        body: "call Sarah".to_string(),
        url: "https://brain.example.dev/overview/abc123".to_string(),
        tag: "r-abc123".to_string(),
        ntfy_tag: "alarm_clock".to_string(),
    }
}

/// A realistic browser subscription: fresh P-256 keypair + 16-byte auth
/// secret, both base64url as PushSubscription.toJSON() delivers them.
/// The public key must be the UNCOMPRESSED point (65 bytes) — derived via
/// web-push's own helper since jwt_simple only exposes the compressed form.
fn browser_subscription(endpoint: &str) -> (String, String, String) {
    let key_pair = jwt_simple::algorithms::ES256KeyPair::generate();
    let priv_b64 = URL_SAFE_NO_PAD.encode(key_pair.to_bytes());
    let public_raw = web_push::VapidSignatureBuilder::from_base64_no_sub(&priv_b64)
        .unwrap()
        .get_public_key();
    let p256dh = URL_SAFE_NO_PAD.encode(public_raw);
    let auth = URL_SAFE_NO_PAD.encode([7u8; 16]);
    (endpoint.to_string(), p256dh, auth)
}

type Setup = (
    sqlx::SqlitePool,
    tempfile::TempDir,
    WebPushSender,
    MockPush,
    String,
);

async fn setup(status: u16) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::connect_and_init(dir.path().join("test.db").to_str().unwrap())
        .await
        .unwrap();
    let keys = Arc::new(
        VapidKeys::load_or_generate(dir.path().join("vapid.json").to_str().unwrap()).unwrap(),
    );
    let mock = MockPush::with_status(status);
    let endpoint = spawn_server(mock.clone()).await;
    let sender = WebPushSender::new(pool.clone(), keys, "https://brain.example.dev".to_string());
    (pool, dir, sender, mock, endpoint)
}

#[tokio::test]
async fn send_delivers_encrypted_request_with_vapid() {
    let (pool, _dir, sender, mock, endpoint) = setup(201).await;
    let (endpoint, p256dh, auth) = browser_subscription(&endpoint);
    db::upsert_push_subscription(&pool, &endpoint, &p256dh, &auth, "2026-01-15T00:00:00Z")
        .await
        .unwrap();

    sender.send(&msg()).await.unwrap();

    let requests = mock.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (headers, body) = &requests[0];
    // VAPID authorization present (scheme + JWT)
    let auth_header = headers
        .get("authorization")
        .expect("missing authorization header")
        .to_str()
        .unwrap();
    assert!(
        auth_header.len() > 20,
        "auth header too short: {auth_header}"
    );
    // RFC 8291 aes128gcm content encoding + encrypted (non-JSON) body
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert!(!body.is_empty());
    assert!(serde_json::from_slice::<serde_json::Value>(body).is_err());
    // TTL + Topic headers
    assert!(headers.contains_key("ttl"));
    assert_eq!(headers["topic"], "r-abc123");
}

#[tokio::test]
async fn gone_subscription_is_removed() {
    let (pool, _dir, sender, _mock, endpoint) = setup(410).await;
    let (endpoint, p256dh, auth) = browser_subscription(&endpoint);
    db::upsert_push_subscription(&pool, &endpoint, &p256dh, &auth, "2026-01-15T00:00:00Z")
        .await
        .unwrap();

    // 410 = subscription gone: cleaned up, not an error
    sender.send(&msg()).await.unwrap();
    assert!(db::list_push_subscriptions(&pool).await.unwrap().is_empty());
}

#[tokio::test]
async fn no_subscriptions_is_vacuous_success() {
    let (_pool, _dir, sender, mock, _endpoint) = setup(201).await;
    sender.send(&msg()).await.unwrap();
    assert!(mock.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn all_deliveries_failing_is_an_error() {
    let (pool, _dir, sender, _mock, endpoint) = setup(500).await;
    let (endpoint, p256dh, auth) = browser_subscription(&endpoint);
    db::upsert_push_subscription(&pool, &endpoint, &p256dh, &auth, "2026-01-15T00:00:00Z")
        .await
        .unwrap();

    let err = sender.send(&msg()).await.unwrap_err();
    assert!(err.contains("failed"), "unexpected error: {err}");
    // failed deliveries keep the subscription for a later retry
    assert_eq!(db::list_push_subscriptions(&pool).await.unwrap().len(), 1);
}

use brain::{ai, build_app, db, delivery, ntfy, webpush, AppState};
use std::net::SocketAddr;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let token = std::env::var("BRAIN_TOKEN").expect("BRAIN_TOKEN must be set (see .env.example)");
    let database_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "brain.db".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    // AI is on by default; OLLAMA_ENABLED=false disables jobs + worker.
    let ai_enabled = std::env::var("OLLAMA_ENABLED")
        .map(|v| v != "false")
        .unwrap_or(true);

    let pool = db::connect_and_init(&database_path)
        .await
        .expect("failed to initialize database");
    let provider: Arc<dyn ai::AiProvider> = Arc::new(ai::OllamaProvider::from_env());

    // VAPID keys for web push: auto-generated on first run, persisted at
    // VAPID_KEYS_FILE (default ./vapid.json; /data/vapid.json in prod, next
    // to the database volume). Failure disables web push, not the app.
    let vapid_path = std::env::var("VAPID_KEYS_FILE").unwrap_or_else(|_| "vapid.json".to_string());
    let vapid_keys = match webpush::VapidKeys::load_or_generate(&vapid_path) {
        Ok(keys) => Some(Arc::new(keys)),
        Err(e) => {
            tracing::error!("web push disabled, VAPID keys unavailable: {e}");
            None
        }
    };
    let push_public_key = vapid_keys
        .as_ref()
        .map(|k| k.public_key_b64().to_string())
        .unwrap_or_default();

    let state = AppState {
        pool: pool.clone(),
        token: Arc::new(token),
        ai_provider: provider.clone(),
        ai_enabled,
        push_public_key: Arc::new(push_public_key),
    };

    // Background worker: processes the ai_jobs queue (one job at a time).
    tokio::spawn(ai::run_worker(pool.clone(), provider, ai_enabled));

    // Delivery (spec 4.5 reminders + 4.6 daily nudge). Channels are selected
    // by DELIVERY_CHANNEL (ntfy | webpush | both, default both); a channel
    // with no configuration/targets is a no-op.
    let app_base_url = std::env::var("APP_BASE_URL")
        .unwrap_or_else(|_| "https://brain.lukaskiefer.dev".to_string());
    let ntfy_channel: Option<Arc<dyn delivery::Channel>> = match ntfy::NtfyConfig::from_env() {
        Some(config) => Some(Arc::new(ntfy::NtfyNotifier::new(config))),
        None => {
            tracing::info!("ntfy channel disabled (NTFY_TOPIC not set)");
            None
        }
    };
    let webpush_channel: Option<Arc<dyn delivery::Channel>> = vapid_keys.map(|keys| {
        Arc::new(webpush::WebPushSender::new(
            pool.clone(),
            keys,
            app_base_url.clone(),
        )) as Arc<dyn delivery::Channel>
    });
    let channels = delivery::ChannelSet::from_env(ntfy_channel, webpush_channel);
    let nudge = delivery::NudgeConfig::from_env();
    if nudge.is_none() {
        tracing::warn!("daily nudge disabled (invalid NUDGE_TIME or NUDGE_TZ)");
    }
    tokio::spawn(delivery::run_scheduler(
        pool.clone(),
        channels,
        nudge,
        app_base_url,
    ));

    let app = build_app(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind port");
    tracing::info!("brain listening on http://{}", addr);
    axum::serve(listener, app).await.expect("server error");
}

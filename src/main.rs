use brain::{ai, build_app, db, AppState};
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
    let state = AppState {
        pool: pool.clone(),
        token: Arc::new(token),
        ai_provider: provider.clone(),
        ai_enabled,
    };

    // Background worker: processes the ai_jobs queue (one job at a time).
    tokio::spawn(ai::run_worker(pool.clone(), provider, ai_enabled));

    let app = build_app(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind port");
    tracing::info!("brain listening on http://{}", addr);
    axum::serve(listener, app).await.expect("server error");
}

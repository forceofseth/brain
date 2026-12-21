use brain::{build_app, db, AppState};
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

    let pool = db::connect_and_init(&database_path)
        .await
        .expect("failed to initialize database");
    let state = AppState {
        pool,
        token: Arc::new(token),
    };

    let app = build_app(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind port");
    tracing::info!("brain listening on http://{}", addr);
    axum::serve(listener, app).await.expect("server error");
}

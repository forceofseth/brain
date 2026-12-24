//! brain — personal second-brain capture API + PWA host.
//!
//! Slice 1: token-authenticated REST API over SQLite.
//! Slice 3: serves the SolidJS PWA (web/dist) when STATIC_DIR is set.
//! See docs/second-brain-spec.md for the full project specification.

pub mod ai;
pub mod auth;
pub mod db;
pub mod delivery;
pub mod models;
pub mod ntfy;
pub mod routes;
pub mod webpush;

use axum::{
    middleware,
    routing::{delete, get, post},
    Router,
};
use tower_http::services::{ServeDir, ServeFile};

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::SqlitePool,
    pub token: std::sync::Arc<String>,
    pub ai_provider: std::sync::Arc<dyn ai::AiProvider>,
    pub ai_enabled: bool,
    /// VAPID public key (base64url) served to browsers for web push
    /// subscription; empty when web push is unavailable.
    pub push_public_key: std::sync::Arc<String>,
}

/// Build the HTTP app: public /health, token-protected API routes,
/// and (when STATIC_DIR is set) the SPA static files with index.html fallback.
pub fn build_app(state: AppState) -> Router {
    let protected = Router::new()
        .route("/notes", post(routes::create_note).get(routes::list_notes))
        .route(
            "/notes/{id}",
            get(routes::get_note)
                .patch(routes::update_note)
                .delete(routes::delete_note),
        )
        .route(
            "/categories",
            get(routes::list_categories).post(routes::create_category),
        )
        .route("/categories/{name}", delete(routes::delete_category))
        .route("/search", get(routes::search))
        .route("/notes/{id}/archive", post(routes::archive_note))
        .route("/notes/{id}/unarchive", post(routes::unarchive_note))
        .route("/notes/{id}/done", post(routes::mark_done))
        .route("/notes/{id}/proposals", get(routes::list_note_proposals))
        .route("/proposals/{id}/accept", post(routes::accept_proposal))
        .route("/proposals/{id}/reject", post(routes::reject_proposal))
        .route("/ai/rewrite", post(routes::ai_rewrite))
        .route("/push/vapid-public-key", get(routes::vapid_public_key))
        .route(
            "/push/subscriptions",
            post(routes::subscribe_push).delete(routes::unsubscribe_push),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_token,
        ));

    let app = Router::new()
        .route("/health", get(routes::health))
        .merge(protected)
        .with_state(state);

    // SPA static hosting: API routes above take precedence; everything else
    // falls back to index.html so client-side routing works on refresh.
    match std::env::var("STATIC_DIR") {
        Ok(dir) if !dir.is_empty() => {
            let index = format!("{}/index.html", dir.trim_end_matches('/'));
            app.fallback_service(ServeDir::new(&dir).fallback(ServeFile::new(index)))
        }
        _ => app,
    }
}

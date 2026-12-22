//! brain — personal second-brain capture API.
//!
//! Slice 1: token-authenticated REST API over SQLite.
//! See docs/second-brain-spec.md for the full project specification.

pub mod auth;
pub mod db;
pub mod models;
pub mod routes;

use axum::{
    middleware,
    routing::{get, post},
    Router,
};

/// Shared application state.
#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::SqlitePool,
    pub token: std::sync::Arc<String>,
}

/// Build the HTTP app: public /health, token-protected /notes routes.
pub fn build_app(state: AppState) -> Router {
    let protected = Router::new()
        .route("/notes", post(routes::create_note).get(routes::list_notes))
        .route(
            "/notes/{id}",
            get(routes::get_note)
                .patch(routes::update_note)
                .delete(routes::delete_note),
        )
        .route("/categories", get(routes::list_categories))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_token,
        ));

    Router::new()
        .route("/health", get(routes::health))
        .merge(protected)
        .with_state(state)
}

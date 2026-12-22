use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use uuid::Uuid;

use crate::{
    db,
    models::{
        validate_space, validate_status, validate_type, CategoriesQuery, CategoryCount, CreateNote,
        ListQuery, Note, NoteWithCategories, UpdateNote,
    },
    AppState,
};

type ApiError = (StatusCode, String);

fn internal(e: sqlx::Error) -> ApiError {
    tracing::error!("database error: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal error".to_string(),
    )
}

fn bad_request(msg: &str) -> ApiError {
    (StatusCode::BAD_REQUEST, msg.to_string())
}

/// GET /health — public, no auth.
pub async fn health() -> &'static str {
    "ok"
}

/// POST /notes — capture a note (or reminder/todo) into the inbox.
pub async fn create_note(
    State(state): State<AppState>,
    Json(payload): Json<CreateNote>,
) -> Result<(StatusCode, Json<NoteWithCategories>), ApiError> {
    if payload.content.trim().is_empty() {
        return Err(bad_request("content must not be empty"));
    }
    if !validate_space(&payload.space) {
        return Err(bad_request("space must be 'personal' or 'work'"));
    }
    if !validate_type(&payload.note_type) {
        return Err(bad_request("type must be 'note', 'reminder' or 'todo'"));
    }
    if payload.note_type == "reminder" && payload.due.is_none() {
        return Err(bad_request("reminders require a 'due' datetime"));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let note = sqlx::query_as::<_, Note>(
        r#"INSERT INTO notes
           (id, content, source, space, status, note_type, due, created_at, updated_at)
           VALUES (?, ?, ?, ?, 'inbox', ?, ?, ?, ?)
           RETURNING *"#,
    )
    .bind(&id)
    .bind(&payload.content)
    .bind(&payload.source)
    .bind(&payload.space)
    .bind(&payload.note_type)
    .bind(&payload.due)
    .bind(&now)
    .bind(&now)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;

    db::set_categories(&state.pool, &id, &payload.categories)
        .await
        .map_err(internal)?;
    let categories = db::categories_for(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(NoteWithCategories { note, categories }),
    ))
}

/// GET /notes?status=&space= — list notes, newest first, with categories.
pub async fn list_notes(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<NoteWithCategories>>, ApiError> {
    let mut sql = String::from("SELECT * FROM notes WHERE 1=1");
    if q.status.is_some() {
        sql.push_str(" AND status = ?");
    }
    if q.space.is_some() {
        sql.push_str(" AND space = ?");
    }
    sql.push_str(" ORDER BY created_at DESC");

    let mut query = sqlx::query_as::<_, Note>(&sql);
    if let Some(s) = &q.status {
        query = query.bind(s);
    }
    if let Some(s) = &q.space {
        query = query.bind(s);
    }
    let notes = query.fetch_all(&state.pool).await.map_err(internal)?;

    // Personal scale: one categories query per note is fine (N+1 by design).
    let mut out = Vec::with_capacity(notes.len());
    for note in notes {
        let categories = db::categories_for(&state.pool, &note.id)
            .await
            .map_err(internal)?;
        out.push(NoteWithCategories { note, categories });
    }
    Ok(Json(out))
}

/// GET /notes/{id} — single note with categories.
pub async fn get_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let note = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    let categories = db::categories_for(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok(Json(NoteWithCategories { note, categories }))
}

/// PATCH /notes/{id} — edit a note. Absent fields keep their values.
pub async fn update_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateNote>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let existing = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;

    let content = payload.content.unwrap_or(existing.content);
    if content.trim().is_empty() {
        return Err(bad_request("content must not be empty"));
    }
    let space = payload.space.unwrap_or(existing.space);
    if !validate_space(&space) {
        return Err(bad_request("space must be 'personal' or 'work'"));
    }
    let status = payload.status.unwrap_or(existing.status);
    if !validate_status(&status) {
        return Err(bad_request("status must be 'inbox' or 'categorized'"));
    }
    let due = payload.due.or(existing.due);
    let now = Utc::now().to_rfc3339();

    let note = sqlx::query_as::<_, Note>(
        r#"UPDATE notes
           SET content = ?, space = ?, status = ?, due = ?, updated_at = ?
           WHERE id = ?
           RETURNING *"#,
    )
    .bind(&content)
    .bind(&space)
    .bind(&status)
    .bind(&due)
    .bind(&now)
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;

    if let Some(categories) = &payload.categories {
        db::set_categories(&state.pool, &id, categories)
            .await
            .map_err(internal)?;
    }
    let categories = db::categories_for(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok(Json(NoteWithCategories { note, categories }))
}

/// DELETE /notes/{id} — remove a note and its category links.
pub async fn delete_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    sqlx::query("DELETE FROM note_categories WHERE note_id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    let result = sqlx::query("DELETE FROM notes WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "note not found".to_string()));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// GET /categories?space= — all categories with note counts.
pub async fn list_categories(
    State(state): State<AppState>,
    Query(q): Query<CategoriesQuery>,
) -> Result<Json<Vec<CategoryCount>>, ApiError> {
    if let Some(s) = &q.space {
        if !validate_space(s) {
            return Err(bad_request("space must be 'personal' or 'work'"));
        }
    }
    let rows = db::list_categories(&state.pool, q.space.as_deref())
        .await
        .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(|(name, count)| CategoryCount { name, count })
            .collect(),
    ))
}

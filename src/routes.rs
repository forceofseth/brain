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
        validate_space, validate_status, validate_type, CreateNote, ListQuery, Note, NoteWithTags,
        UpdateNote,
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
) -> Result<(StatusCode, Json<NoteWithTags>), ApiError> {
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
           (id, content, source, space, status, note_type, due, category, created_at, updated_at)
           VALUES (?, ?, ?, ?, 'inbox', ?, ?, NULL, ?, ?)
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

    db::set_tags(&state.pool, &id, &payload.tags)
        .await
        .map_err(internal)?;
    let tags = db::tags_for(&state.pool, &id).await.map_err(internal)?;

    Ok((StatusCode::CREATED, Json(NoteWithTags { note, tags })))
}

/// GET /notes?status=&space= — list notes, newest first.
pub async fn list_notes(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<Note>>, ApiError> {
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
    Ok(Json(notes))
}

/// GET /notes/{id} — single note with tags.
pub async fn get_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NoteWithTags>, ApiError> {
    let note = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    let tags = db::tags_for(&state.pool, &id).await.map_err(internal)?;
    Ok(Json(NoteWithTags { note, tags }))
}

/// PATCH /notes/{id} — edit a note. Absent fields keep their values.
pub async fn update_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateNote>,
) -> Result<Json<NoteWithTags>, ApiError> {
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
    let category = payload.category.or(existing.category);
    let due = payload.due.or(existing.due);
    let now = Utc::now().to_rfc3339();

    let note = sqlx::query_as::<_, Note>(
        r#"UPDATE notes
           SET content = ?, space = ?, status = ?, category = ?, due = ?, updated_at = ?
           WHERE id = ?
           RETURNING *"#,
    )
    .bind(&content)
    .bind(&space)
    .bind(&status)
    .bind(&category)
    .bind(&due)
    .bind(&now)
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;

    if let Some(tags) = &payload.tags {
        db::set_tags(&state.pool, &id, tags)
            .await
            .map_err(internal)?;
    }
    let tags = db::tags_for(&state.pool, &id).await.map_err(internal)?;
    Ok(Json(NoteWithTags { note, tags }))
}

/// DELETE /notes/{id} — remove a note and its tag links.
pub async fn delete_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    sqlx::query("DELETE FROM note_tags WHERE note_id = ?")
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

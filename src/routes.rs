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
        validate_status, validate_type, CategoryCount, CreateCategory, CreateNote,
        DeleteCategoryResult, ListQuery, Note, NoteQuery, NoteWithCategories, SearchQuery,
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

/// POST /notes — capture a note into the inbox, or a reminder straight to
/// the overview (reminders bypass the inbox; they are what + when + done).
pub async fn create_note(
    State(state): State<AppState>,
    Json(payload): Json<CreateNote>,
) -> Result<(StatusCode, Json<NoteWithCategories>), ApiError> {
    if payload.content.trim().is_empty() {
        return Err(bad_request("content must not be empty"));
    }
    if !validate_type(&payload.note_type) {
        return Err(bad_request("type must be 'note' or 'reminder'"));
    }
    if payload.note_type == "reminder" && payload.due.is_none() {
        return Err(bad_request("reminders require a 'due' datetime"));
    }
    if payload.note_type == "reminder" && !payload.categories.is_empty() {
        return Err(bad_request("reminders cannot have categories"));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let status = if payload.note_type == "reminder" {
        "overview"
    } else {
        "inbox"
    };
    let note = sqlx::query_as::<_, Note>(
        r#"INSERT INTO notes
           (id, title, content, source, status, note_type, due, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
           RETURNING *"#,
    )
    .bind(&id)
    .bind(payload.title.trim())
    .bind(&payload.content)
    .bind(&payload.source)
    .bind(status)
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

/// GET /notes?status=&categories= — list notes, newest first, with categories.
/// `categories` is comma-separated; a note matches if it has ANY of them.
pub async fn list_notes(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<NoteWithCategories>>, ApiError> {
    let mut sql = String::from("SELECT * FROM notes WHERE 1=1");
    // Archive filter: default = active only, archived=true = archive only.
    if q.archived.unwrap_or(false) {
        sql.push_str(" AND archived_at IS NOT NULL");
    } else {
        sql.push_str(" AND archived_at IS NULL");
    }
    if q.status.is_some() {
        sql.push_str(" AND status = ?");
    }
    let category_names: Vec<&str> = q
        .categories
        .as_deref()
        .map(|c| {
            c.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if !category_names.is_empty() {
        let placeholders = vec!["?"; category_names.len()].join(", ");
        sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM note_categories nc
                          JOIN categories c ON c.id = nc.category_id
                          WHERE nc.note_id = notes.id AND c.name IN ({placeholders}))"
        ));
    }
    if q.since.is_some() {
        sql.push_str(" AND created_at >= ?");
    }
    if q.until.is_some() {
        sql.push_str(" AND created_at <= ?");
    }
    sql.push_str(" ORDER BY created_at DESC");

    let mut query = sqlx::query_as::<_, Note>(&sql);
    if let Some(s) = &q.status {
        query = query.bind(s);
    }
    for name in &category_names {
        query = query.bind(name);
    }
    if let Some(since) = &q.since {
        query = query.bind(since);
    }
    if let Some(until) = &q.until {
        query = query.bind(until);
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
/// Archived notes return 404 unless ?archived=true.
pub async fn get_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<NoteQuery>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let note = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    let want_archived = q.archived.unwrap_or(false);
    if note.archived_at.is_some() != want_archived {
        return Err((StatusCode::NOT_FOUND, "note not found".to_string()));
    }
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

    let title = payload.title.unwrap_or(existing.title);
    let content = payload.content.unwrap_or(existing.content);
    if content.trim().is_empty() {
        return Err(bad_request("content must not be empty"));
    }
    let status = payload.status.unwrap_or(existing.status);
    if !validate_status(&status) {
        return Err(bad_request("status must be 'inbox', 'overview' or 'done'"));
    }
    // Reminders never enter the inbox and never carry categories.
    if existing.note_type == "reminder" {
        if status == "inbox" {
            return Err(bad_request("reminders cannot be in the inbox"));
        }
        if let Some(cats) = &payload.categories {
            if !cats.is_empty() {
                return Err(bad_request("reminders cannot have categories"));
            }
        }
    }
    let due = payload.due.or(existing.due);
    let now = Utc::now().to_rfc3339();

    let note = sqlx::query_as::<_, Note>(
        r#"UPDATE notes
           SET title = ?, content = ?, status = ?, due = ?, updated_at = ?
           WHERE id = ?
           RETURNING *"#,
    )
    .bind(title.trim())
    .bind(&content)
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

/// DELETE /notes/{id} — PERMANENT delete. Only allowed for archived notes
/// (409 otherwise): archiving is the reversible path, hard delete is the
/// final step from the archive. Removes the note, its category links, and
/// categories left without notes.
pub async fn delete_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let note = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    if note.archived_at.is_none() {
        return Err((
            StatusCode::CONFLICT,
            "note must be archived before permanent delete".to_string(),
        ));
    }
    sqlx::query("DELETE FROM note_categories WHERE note_id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    sqlx::query("DELETE FROM notes WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    sqlx::query(
        "DELETE FROM categories WHERE id NOT IN
         (SELECT DISTINCT category_id FROM note_categories)",
    )
    .execute(&state.pool)
    .await
    .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// POST /notes/{id}/archive — soft-archive a note (idempotent).
/// Archived notes disappear from all default lists and search.
pub async fn archive_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let existing = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    if existing.archived_at.is_some() {
        // already archived — return as-is (idempotent)
        let categories = db::categories_for(&state.pool, &id)
            .await
            .map_err(internal)?;
        return Ok(Json(NoteWithCategories {
            note: existing,
            categories,
        }));
    }
    let now = Utc::now().to_rfc3339();
    let note = sqlx::query_as::<_, Note>(
        "UPDATE notes SET archived_at = ?, updated_at = ? WHERE id = ? RETURNING *",
    )
    .bind(&now)
    .bind(&now)
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;
    let categories = db::categories_for(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok(Json(NoteWithCategories { note, categories }))
}

/// POST /notes/{id}/unarchive — restore an archived note to active
/// (its status/place is unchanged by archiving). Idempotent.
pub async fn unarchive_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let existing = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    if existing.archived_at.is_none() {
        let categories = db::categories_for(&state.pool, &id)
            .await
            .map_err(internal)?;
        return Ok(Json(NoteWithCategories {
            note: existing,
            categories,
        }));
    }
    let now = Utc::now().to_rfc3339();
    let note = sqlx::query_as::<_, Note>(
        "UPDATE notes SET archived_at = NULL, updated_at = ? WHERE id = ? RETURNING *",
    )
    .bind(&now)
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;
    let categories = db::categories_for(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok(Json(NoteWithCategories { note, categories }))
}

/// GET /categories — all categories with note counts.
pub async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<Vec<CategoryCount>>, ApiError> {
    let rows = db::list_categories(&state.pool).await.map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(|(name, count)| CategoryCount { name, count })
            .collect(),
    ))
}

/// POST /categories — create a category (idempotent; management UI).
/// Categories normally come into existence via note assignment; this
/// endpoint allows creating one explicitly from the settings screen.
pub async fn create_category(
    State(state): State<AppState>,
    Json(payload): Json<CreateCategory>,
) -> Result<(StatusCode, Json<CategoryCount>), ApiError> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err(bad_request("category name must not be empty"));
    }
    if name.chars().count() > 60 {
        return Err(bad_request("category name too long (max 60 characters)"));
    }
    sqlx::query("INSERT INTO categories (name) VALUES (?) ON CONFLICT DO NOTHING")
        .bind(name)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    let count = db::list_categories(&state.pool)
        .await
        .map_err(internal)?
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c)
        .unwrap_or(0);
    Ok((
        StatusCode::CREATED,
        Json(CategoryCount {
            name: name.to_string(),
            count,
        }),
    ))
}

/// DELETE /categories/{name} — delete a category and remove it from every
/// note that had it (the notes themselves are kept). Returns how many notes
/// were affected so the UI can warn before the user confirms.
pub async fn delete_category(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<DeleteCategoryResult>, ApiError> {
    let cat_id = sqlx::query_as::<_, (i64,)>("SELECT id FROM categories WHERE name = ?")
        .bind(&name)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "category not found".to_string()))?
        .0;
    let affected_notes = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM note_categories WHERE category_id = ?",
    )
    .bind(cat_id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?
    .0;
    sqlx::query("DELETE FROM note_categories WHERE category_id = ?")
        .bind(cat_id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    sqlx::query("DELETE FROM categories WHERE id = ?")
        .bind(cat_id)
        .execute(&state.pool)
        .await
        .map_err(internal)?;
    Ok(Json(DeleteCategoryResult {
        name,
        affected_notes,
    }))
}

/// GET /search?q= — full-text search over title + content (FTS5).
/// Default: active notes only. ?archived=true searches the archive only.
pub async fn search(
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
) -> Result<Json<Vec<NoteWithCategories>>, ApiError> {
    let notes = db::search_notes(&state.pool, &q.q, q.archived.unwrap_or(false))
        .await
        .map_err(internal)?;
    let mut out = Vec::with_capacity(notes.len());
    for note in notes {
        let categories = db::categories_for(&state.pool, &note.id)
            .await
            .map_err(internal)?;
        out.push(NoteWithCategories { note, categories });
    }
    Ok(Json(out))
}

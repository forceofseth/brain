use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use uuid::Uuid;

use crate::{
    ai, db,
    models::{
        normalize_whitespace, validate_status, validate_type, CategoryCount, CreateCategory,
        CreateNote, DeleteCategoryResult, ListQuery, Note, NoteQuery, NoteWithCategories, Proposal,
        RewritePayload, RewriteResponse, SearchQuery, SubscribePush, UnsubscribePush, UpdateNote,
        VapidPublicKey,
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

/// Build the full note response: categories + pending-proposal flag.
async fn with_categories(state: &AppState, note: Note) -> Result<NoteWithCategories, ApiError> {
    let categories = db::categories_for(&state.pool, &note.id)
        .await
        .map_err(internal)?;
    let has_pending_proposals = db::pending_proposals_count(&state.pool, &note.id)
        .await
        .map_err(internal)?
        > 0;
    let ai_job_pending = db::pending_job_count(&state.pool, &note.id)
        .await
        .map_err(internal)?
        > 0;
    // Rewrite button hidden while the content still matches the last AI
    // rewrite (whitespace-normalized); a material edit makes it reappear.
    let ai_rewritten = match &note.ai_rewritten_content {
        Some(stored) => normalize_whitespace(&note.content) == normalize_whitespace(stored),
        None => false,
    };
    Ok(NoteWithCategories {
        note,
        categories,
        has_pending_proposals,
        ai_job_pending,
        ai_rewritten,
    })
}

/// Enqueue AI categorization for a note (no-op when AI is disabled).
/// Failures are logged, never propagated — capture must never break.
async fn enqueue_ai(state: &AppState, note_id: &str, now: &str) {
    if !state.ai_enabled {
        return;
    }
    if let Err(e) = db::enqueue_categorize(&state.pool, note_id, now).await {
        tracing::warn!("failed to enqueue AI job for {note_id}: {e}");
    }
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
           (id, title, content, source, status, note_type, due, ai_rewritten_content, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           RETURNING *"#,
    )
    .bind(&id)
    .bind(payload.title.trim())
    .bind(&payload.content)
    .bind(&payload.source)
    .bind(status)
    .bind(&payload.note_type)
    .bind(&payload.due)
    .bind(if payload.ai_rewritten {
        Some(normalize_whitespace(&payload.content))
    } else {
        None
    })
    .bind(&now)
    .bind(&now)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;

    db::set_categories(&state.pool, &id, &payload.categories)
        .await
        .map_err(internal)?;
    // AI categorization: inbox notes only (reminders never get jobs).
    // Capture stays instant — the worker picks the job up asynchronously.
    if payload.note_type == "note" {
        enqueue_ai(&state, &id, &now).await;
    }
    Ok((
        StatusCode::CREATED,
        Json(with_categories(&state, note).await?),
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
        out.push(with_categories(&state, note).await?);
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
    Ok(Json(with_categories(&state, note).await?))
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

    // Captured before the payload fields are moved by unwrap_or below.
    let text_edited = payload.title.is_some() || payload.content.is_some();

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
    let due_changed = payload.due.is_some() && payload.due != existing.due;
    let due = payload.due.or(existing.due);
    let now = Utc::now().to_rfc3339();

    let note = sqlx::query_as::<_, Note>(
        r#"UPDATE notes
           SET title = ?, content = ?, status = ?, due = ?,
               ai_rewritten_content = CASE WHEN ? THEN ? ELSE ai_rewritten_content END,
               notified_at = CASE WHEN ? THEN NULL ELSE notified_at END,
               push_notified_at = CASE WHEN ? THEN NULL ELSE push_notified_at END,
               updated_at = ?
           WHERE id = ?
           RETURNING *"#,
    )
    .bind(title.trim())
    .bind(&content)
    .bind(&status)
    .bind(&due)
    .bind(payload.ai_rewritten.unwrap_or(false))
    .bind(normalize_whitespace(&content))
    // Editing the due date re-arms the reminder on every channel:
    // a moved reminder fires again.
    .bind(due_changed)
    .bind(due_changed)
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
    // AI trigger rules (notes only; reminders never get jobs):
    if existing.note_type == "note" && note.archived_at.is_none() {
        if note.status != "inbox" {
            // Moved out of the inbox — filing help no longer applies.
            db::delete_pending_proposals(&state.pool, &id)
                .await
                .map_err(internal)?;
        } else if text_edited {
            // Re-edited while still in the inbox: stale suggestions out,
            // fresh job in (enqueue dedupes against an existing pending job).
            db::delete_pending_proposals(&state.pool, &id)
                .await
                .map_err(internal)?;
            enqueue_ai(&state, &id, &now).await;
        }
    }
    Ok(Json(with_categories(&state, note).await?))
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
        return Ok(Json(with_categories(&state, existing).await?));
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
    // Archived notes get no AI attention — drop any pending suggestions.
    db::delete_pending_proposals(&state.pool, &id)
        .await
        .map_err(internal)?;
    Ok(Json(with_categories(&state, note).await?))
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
        return Ok(Json(with_categories(&state, existing).await?));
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
    Ok(Json(with_categories(&state, note).await?))
}

/// POST /notes/{id}/done — mark a note (typically a reminder) as done.
/// Idempotent: an already-done note is returned as-is. Archived notes 404
/// (same rule as GET /notes/{id}). This is the endpoint notification
/// actions target (spec 4.5); the web UI toggles done via PATCH /notes/{id}.
pub async fn mark_done(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<NoteWithCategories>, ApiError> {
    let existing = db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    if existing.archived_at.is_some() {
        return Err((StatusCode::NOT_FOUND, "note not found".to_string()));
    }
    if existing.status == "done" {
        return Ok(Json(with_categories(&state, existing).await?));
    }
    let now = Utc::now().to_rfc3339();
    let note = sqlx::query_as::<_, Note>(
        "UPDATE notes SET status = 'done', updated_at = ? WHERE id = ? RETURNING *",
    )
    .bind(&now)
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;
    // Same rule as PATCH: leaving the inbox drops pending AI proposals.
    if existing.status == "inbox" {
        db::delete_pending_proposals(&state.pool, &id)
            .await
            .map_err(internal)?;
    }
    Ok(Json(with_categories(&state, note).await?))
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
    let affected_notes =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM note_categories WHERE category_id = ?")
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
        out.push(with_categories(&state, note).await?);
    }
    Ok(Json(out))
}

// --- AI category proposals (slice 5) ------------------------------------------

/// GET /notes/{id}/proposals — the AI's category suggestions for a note.
pub async fn list_note_proposals(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<Proposal>>, ApiError> {
    db::find_note(&state.pool, &id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "note not found".to_string()))?;
    Ok(Json(
        db::list_proposals(&state.pool, &id)
            .await
            .map_err(internal)?,
    ))
}

/// POST /proposals/{id}/accept — assign the suggested category to the note
/// and mark the proposal accepted. The note stays where it is (inbox);
/// accepting a category is not the same as filing the note away.
pub async fn accept_proposal(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Proposal>, ApiError> {
    let proposal = db::get_proposal(&state.pool, id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "proposal not found".to_string()))?;
    if proposal.status != "pending" {
        return Err((
            StatusCode::CONFLICT,
            "proposal already resolved".to_string(),
        ));
    }
    let mut categories = db::categories_for(&state.pool, &proposal.note_id)
        .await
        .map_err(internal)?;
    if !categories
        .iter()
        .any(|c| c.eq_ignore_ascii_case(&proposal.category_name))
    {
        categories.push(proposal.category_name.clone());
        db::set_categories(&state.pool, &proposal.note_id, &categories)
            .await
            .map_err(internal)?;
    }
    let now = Utc::now().to_rfc3339();
    let updated = db::resolve_proposal(&state.pool, id, "accepted", &now)
        .await
        .map_err(internal)?
        .ok_or((
            StatusCode::CONFLICT,
            "proposal already resolved".to_string(),
        ))?;
    Ok(Json(updated))
}

/// POST /proposals/{id}/reject — dismiss the suggestion; the note is untouched.
/// The rejected row is kept (it is training data for a future fine-tuned model).
pub async fn reject_proposal(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Proposal>, ApiError> {
    let now = Utc::now().to_rfc3339();
    let updated = db::resolve_proposal(&state.pool, id, "rejected", &now)
        .await
        .map_err(internal)?
        .ok_or_else(|| {
            (
                StatusCode::CONFLICT,
                "proposal not found or already resolved".to_string(),
            )
        })?;
    Ok(Json(updated))
}

/// POST /ai/rewrite — rewrite note content with the AI (user-initiated,
/// synchronous: the UI shows a spinner while the model works). The note
/// itself is never modified here; the client applies or discards the result.
/// To-do lines are excluded from the rewrite entirely — never sent to the
/// model, re-attached verbatim afterwards.
pub async fn ai_rewrite(
    State(state): State<AppState>,
    Json(payload): Json<RewritePayload>,
) -> Result<Json<RewriteResponse>, ApiError> {
    if !state.ai_enabled {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "AI is not enabled on this instance".to_string(),
        ));
    }
    let content = payload.content.trim();
    if content.is_empty() {
        return Err(bad_request("content must not be empty"));
    }
    match ai::rewrite_note(state.ai_provider.as_ref(), content).await {
        Ok(rewritten) => Ok(Json(RewriteResponse { content: rewritten })),
        Err(ai::AiError::Unavailable(m)) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("AI unavailable: {m}"),
        )),
        Err(ai::AiError::Http(s)) => {
            Err((StatusCode::BAD_GATEWAY, format!("AI returned HTTP {s}")))
        }
        Err(ai::AiError::Malformed(m)) => Err((StatusCode::UNPROCESSABLE_ENTITY, m)),
    }
}

// --- Web push subscriptions ---------------------------------------------------

/// GET /push/vapid-public-key — the VAPID public key browsers pass as
/// `applicationServerKey` when subscribing. Public key by design; the
/// private key never leaves the server.
pub async fn vapid_public_key(State(state): State<AppState>) -> Json<VapidPublicKey> {
    Json(VapidPublicKey {
        public_key: state.push_public_key.to_string(),
    })
}

/// POST /push/subscriptions — register (or refresh) this browser's push
/// subscription. The endpoint is unique; re-subscribing updates the keys.
pub async fn subscribe_push(
    State(state): State<AppState>,
    Json(payload): Json<SubscribePush>,
) -> Result<StatusCode, ApiError> {
    let endpoint = payload.endpoint.trim();
    if endpoint.len() > 4096
        || !(endpoint.starts_with("https://") || endpoint.starts_with("http://"))
    {
        return Err(bad_request("invalid push endpoint"));
    }
    if payload.keys.p256dh.trim().is_empty() || payload.keys.auth.trim().is_empty() {
        return Err(bad_request("push subscription keys must not be empty"));
    }
    let now = Utc::now().to_rfc3339();
    db::upsert_push_subscription(
        &state.pool,
        endpoint,
        payload.keys.p256dh.trim(),
        payload.keys.auth.trim(),
        &now,
    )
    .await
    .map_err(internal)?;
    // 204 (not 201): no response body — the PWA's request helper expects
    // either JSON or 204.
    Ok(StatusCode::NO_CONTENT)
}

/// DELETE /push/subscriptions — remove this browser's subscription
/// (called before PushSubscription.unsubscribe() in the PWA).
pub async fn unsubscribe_push(
    State(state): State<AppState>,
    Json(payload): Json<UnsubscribePush>,
) -> Result<StatusCode, ApiError> {
    db::delete_push_subscription(&state.pool, payload.endpoint.trim())
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

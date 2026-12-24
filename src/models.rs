use serde::{Deserialize, Serialize};

/// A note as stored in SQLite. `note_type` maps to the JSON field `type`.
/// `archived_at` is NULL for active notes; set when archived.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub source: String,
    pub status: String,
    #[sqlx(rename = "note_type")]
    #[serde(rename = "type")]
    pub note_type: String,
    pub due: Option<String>,
    pub archived_at: Option<String>,
    /// Normalized content as last saved from an AI rewrite (NULL = never
    /// rewritten). Not exposed in the API; used to compute `ai_rewritten`.
    #[serde(skip)]
    pub ai_rewritten_content: Option<String>,
    /// Set when the reminder notification was delivered (NULL = not yet
    /// fired). Not exposed in the API; the ntfy scanner uses it to fire
    /// each reminder exactly once. Reset when `due` is edited.
    #[serde(skip)]
    pub notified_at: Option<String>,
    /// Set when the reminder was delivered via web push (NULL = not yet).
    /// Internal only; per-channel exactly-once alongside `notified_at` (ntfy).
    #[serde(skip)]
    pub push_notified_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Collapse all whitespace runs so that whitespace-only edits (extra spaces,
/// blank lines, indentation) do not count as a content change.
pub fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Note response: the note plus its categories.
#[derive(Debug, Serialize)]
pub struct NoteWithCategories {
    #[serde(flatten)]
    pub note: Note,
    pub categories: Vec<String>,
    /// True when the AI has pending category suggestions for this note.
    pub has_pending_proposals: bool,
    /// True while an AI job for this note is queued or running (spinner).
    pub ai_job_pending: bool,
    /// True while the note's content still matches the last AI rewrite
    /// (whitespace-normalized). The rewrite button is hidden then — it
    /// reappears once the user materially edits the content.
    pub ai_rewritten: bool,
}

/// A category with its note count (GET /categories item).
#[derive(Debug, Serialize)]
pub struct CategoryCount {
    pub name: String,
    pub count: i64,
}

fn default_source() -> String {
    "web".to_string()
}
fn default_type() -> String {
    "note".to_string()
}

/// POST /notes payload.
#[derive(Debug, Deserialize)]
pub struct CreateNote {
    pub content: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_type", rename = "type")]
    pub note_type: String,
    pub due: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    /// True when the content being saved is an AI rewrite (sets ai_rewritten_at).
    #[serde(default)]
    pub ai_rewritten: bool,
}

/// PATCH /notes/{id} payload. Absent fields keep their current value.
/// (Clearing due back to null is not supported yet.)
#[derive(Debug, Deserialize)]
pub struct UpdateNote {
    pub title: Option<String>,
    pub content: Option<String>,
    pub status: Option<String>,
    pub due: Option<String>,
    pub categories: Option<Vec<String>>,
    /// True when the content being saved is an AI rewrite (sets ai_rewritten_at).
    pub ai_rewritten: Option<bool>,
}

/// GET /notes query filters.
#[derive(Debug, Deserialize, Default)]
pub struct ListQuery {
    pub status: Option<String>,
    /// Comma-separated category names; a note matches if it has ANY of them.
    pub categories: Option<String>,
    /// RFC3339 UTC lower bound on created_at (inclusive), e.g. date filters.
    pub since: Option<String>,
    /// RFC3339 UTC upper bound on created_at (inclusive).
    pub until: Option<String>,
    /// true → only archived notes; absent/false → only active notes.
    pub archived: Option<bool>,
}

/// GET /search query.
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    /// true → search only archived notes; absent/false → only active.
    pub archived: Option<bool>,
}

/// GET /notes/{id} query.
#[derive(Debug, Deserialize, Default)]
pub struct NoteQuery {
    /// true → allow fetching an archived note; absent/false → 404 if archived.
    pub archived: Option<bool>,
}

pub fn validate_status(s: &str) -> bool {
    matches!(s, "inbox" | "overview" | "done")
}

pub fn validate_type(s: &str) -> bool {
    matches!(s, "note" | "reminder")
}

/// POST /categories payload (category management UI).
#[derive(Debug, Deserialize)]
pub struct CreateCategory {
    pub name: String,
}

/// DELETE /categories/{name} response: how many notes lost the category.
#[derive(Debug, Serialize)]
pub struct DeleteCategoryResult {
    pub name: String,
    pub affected_notes: i64,
}

/// POST /ai/rewrite payload: the note content to rewrite.
#[derive(Debug, Deserialize)]
pub struct RewritePayload {
    pub content: String,
}

/// POST /ai/rewrite response: the rewritten content. The note itself is
/// never modified by this endpoint — the client applies (or discards) it.
#[derive(Debug, Serialize)]
pub struct RewriteResponse {
    pub content: String,
}

/// A row of the ai_jobs queue (AI work backlog).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AiJob {
    pub id: i64,
    pub note_id: String,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub job_type: String,
    pub status: String,
    pub attempts: i64,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// An AI category suggestion for a note (pending until the user resolves it).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Proposal {
    pub id: i64,
    pub note_id: String,
    pub category_name: String,
    pub status: String,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

/// A browser Web Push subscription (RFC 8030). `endpoint` is the push
/// service URL; `p256dh`/`auth` are the browser's encryption keys
/// (base64url, as delivered by PushSubscription.toJSON()).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PushSubscription {
    pub id: i64,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub created_at: String,
}

/// POST /push/subscriptions payload — the browser's PushSubscription JSON.
#[derive(Debug, Deserialize)]
pub struct SubscribePush {
    pub endpoint: String,
    pub keys: SubscribePushKeys,
}

#[derive(Debug, Deserialize)]
pub struct SubscribePushKeys {
    pub p256dh: String,
    pub auth: String,
}

/// DELETE /push/subscriptions payload.
#[derive(Debug, Deserialize)]
pub struct UnsubscribePush {
    pub endpoint: String,
}

/// GET /push/vapid-public-key response — the key browsers pass as
/// `applicationServerKey` when subscribing.
#[derive(Debug, Serialize)]
pub struct VapidPublicKey {
    #[serde(rename = "publicKey")]
    pub public_key: String,
}

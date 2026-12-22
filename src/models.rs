use serde::{Deserialize, Serialize};

/// A note as stored in SQLite. `note_type` maps to the JSON field `type`.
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
    pub created_at: String,
    pub updated_at: String,
}

/// Note response: the note plus its categories.
#[derive(Debug, Serialize)]
pub struct NoteWithCategories {
    #[serde(flatten)]
    pub note: Note,
    pub categories: Vec<String>,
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
}

/// GET /search query.
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
}

pub fn validate_status(s: &str) -> bool {
    matches!(s, "inbox" | "overview" | "done")
}

pub fn validate_type(s: &str) -> bool {
    matches!(s, "note" | "reminder" | "todo")
}

use serde::{Deserialize, Serialize};

/// A note as stored in SQLite. `note_type` maps to the JSON field `type`.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Note {
    pub id: String,
    pub content: String,
    pub source: String,
    pub space: String,
    pub status: String,
    #[sqlx(rename = "note_type")]
    #[serde(rename = "type")]
    pub note_type: String,
    pub due: Option<String>,
    pub category: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Single-note response: the note plus its tags.
#[derive(Debug, Serialize)]
pub struct NoteWithTags {
    #[serde(flatten)]
    pub note: Note,
    pub tags: Vec<String>,
}

fn default_source() -> String {
    "web".to_string()
}
fn default_space() -> String {
    "personal".to_string()
}
fn default_type() -> String {
    "note".to_string()
}

/// POST /notes payload.
#[derive(Debug, Deserialize)]
pub struct CreateNote {
    pub content: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_space")]
    pub space: String,
    #[serde(default = "default_type", rename = "type")]
    pub note_type: String,
    pub due: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// PATCH /notes/{id} payload. Absent fields keep their current value.
/// (Clearing category/due back to null is not supported in slice 1.)
#[derive(Debug, Deserialize)]
pub struct UpdateNote {
    pub content: Option<String>,
    pub space: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub due: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// GET /notes query filters.
#[derive(Debug, Deserialize, Default)]
pub struct ListQuery {
    pub status: Option<String>,
    pub space: Option<String>,
}

pub fn validate_space(s: &str) -> bool {
    matches!(s, "personal" | "work")
}

pub fn validate_status(s: &str) -> bool {
    matches!(s, "inbox" | "categorized")
}

pub fn validate_type(s: &str) -> bool {
    matches!(s, "note" | "reminder" | "todo")
}

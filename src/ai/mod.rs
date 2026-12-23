//! AI module (slice 5): provider trait, Ollama implementation, categorize
//! job execution and the background worker.
//!
//! Design: the AI never touches notes directly. Jobs produce *proposals*
//! (category_proposals, status pending); only the user's accept writes to
//! the note. Accepted/rejected proposals are kept forever — they are the
//! fine-tuning dataset of the future.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tracing::{error, info, warn};

use crate::db;
use crate::models::AiJob;

pub const MAX_ATTEMPTS: i64 = 3;

#[derive(Debug)]
pub enum AiError {
    Unavailable(String),
    Http(u16),
    Malformed(String),
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AiError::Unavailable(m) => write!(f, "AI unavailable: {m}"),
            AiError::Http(s) => write!(f, "AI returned HTTP {s}"),
            AiError::Malformed(m) => write!(f, "AI malformed response: {m}"),
        }
    }
}

/// The AI backend contract. One impl today (Ollama); tests use a mock;
/// a fine-tuned model later swaps in behind the same trait.
#[async_trait]
pub trait AiProvider: Send + Sync {
    /// Prompt in → JSON text out (the caller parses and validates it).
    async fn generate_json(&self, prompt: &str) -> Result<String, AiError>;

    /// Prompt in → plain text out (used for the note rewrite feature).
    async fn generate_text(&self, prompt: &str) -> Result<String, AiError>;
}

/// Ollama over its local HTTP API (container-to-container on one host).
pub struct OllamaProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
}

impl OllamaProvider {
    pub fn from_env() -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://ollama:11434".into()),
            model: std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen2.5:7b".into()),
        }
    }
}

#[async_trait]
impl AiProvider for OllamaProvider {
    async fn generate_json(&self, prompt: &str) -> Result<String, AiError> {
        self.generate(prompt, true).await
    }

    async fn generate_text(&self, prompt: &str) -> Result<String, AiError> {
        self.generate(prompt, false).await
    }
}

impl OllamaProvider {
    async fn generate(&self, prompt: &str, json_mode: bool) -> Result<String, AiError> {
        let mut body = json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
            "options": { "temperature": 0 }
        });
        if json_mode {
            body["format"] = json!("json");
        }
        let resp = self
            .client
            .post(format!("{}/api/generate", self.base_url))
            .timeout(Duration::from_secs(120))
            .json(&body)
            .send()
            .await
            .map_err(|e| AiError::Unavailable(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AiError::Http(resp.status().as_u16()));
        }
        let payload: Value = resp
            .json()
            .await
            .map_err(|e| AiError::Malformed(e.to_string()))?;
        payload["response"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| AiError::Malformed("missing 'response' string".into()))
    }
}

/// Build the categorization prompt. Existing categories are the only valid
/// answers — the AI cannot invent new ones.
pub fn categorize_prompt(title: &str, content: &str, categories: &[String]) -> String {
    let cats = categories
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "You are filing a note into categories for a personal knowledge base.\n\
         Existing categories: [{cats}]\n\
         Note title: \"{title}\"\n\
         Note content:\n{content}\n\n\
         Pick up to 3 categories from the existing list that fit this note best.\n\
         If none fit, return an empty list. Only use categories from the list.\n\
         Respond with JSON only: {{\"categories\": [\"...\"]}}"
    )
}

/// Parse the model's JSON text into validated category names:
/// only existing categories, not already assigned to the note, max 3.
pub fn parse_suggestions(
    text: &str,
    existing: &[String],
    already_assigned: &[String],
) -> Result<Vec<String>, AiError> {
    let parsed: Value =
        serde_json::from_str(text).map_err(|e| AiError::Malformed(e.to_string()))?;
    let arr = parsed["categories"]
        .as_array()
        .ok_or_else(|| AiError::Malformed("missing 'categories' array".into()))?;
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        let Some(name) = item.as_str() else { continue };
        // Match case-insensitively against existing categories, keep their casing.
        let Some(matched) = existing.iter().find(|c| c.eq_ignore_ascii_case(name)) else {
            continue; // invented category — drop
        };
        if already_assigned
            .iter()
            .any(|c| c.eq_ignore_ascii_case(matched))
        {
            continue; // already on the note — redundant proposal
        }
        if !out.iter().any(|c| c.eq_ignore_ascii_case(matched)) {
            out.push(matched.clone());
        }
        if out.len() == 3 {
            break;
        }
    }
    Ok(out)
}

/// True for to-do list lines ("- [ ] …", "- [x] …", also "* [ ] …").
pub fn is_todo_line(line: &str) -> bool {
    let b = line.trim_start().as_bytes();
    b.len() >= 5
        && (b.starts_with(b"- [") || b.starts_with(b"* ["))
        && matches!(b[3], b' ' | b'x' | b'X')
        && b[4] == b']'
}

/// The rewrite prompt: clearer, well structured plain text. The app renders
/// note content as plain text (no markdown rendering), so the model must not
/// use markdown syntax. To-do lines are never part of this prompt — they are
/// excluded from the rewrite entirely (see rewrite_note).
pub fn rewrite_prompt(content: &str) -> String {
    let head = concat!(
        "You are a writing assistant inside a personal notes app.\n",
        "Rewrite the note below so it is clear and well structured.\n",
        "\n",
        "Rules:\n",
        "- Keep the original meaning, facts and language. Do not invent content and do not remove information.\n",
        "- Use plain text only, with simple hyphen bullet lists (\"- item\") where a list helps.\n",
        "- The app does NOT render markdown: never use headings (#), bold or italic (** or *), tables, code blocks, links or any other markdown syntax.\n",
        "- Return ONLY the rewritten note text: no commentary, no preamble, no quotes.\n",
        "\n",
        "Note:\n\"\"\"\n",
    );
    format!("{head}{content}\n\"\"\"")
}

/// Rewrite note content via the provider. To-do lines ("- [ ] …") are
/// excluded from the rewrite entirely: they are never sent to the model and
/// are re-attached verbatim (original text and order) at the end, so the AI
/// cannot touch them. Only the prose is rewritten.
pub async fn rewrite_note(provider: &dyn AiProvider, content: &str) -> Result<String, AiError> {
    let mut prose: Vec<&str> = Vec::new();
    let mut todos: Vec<&str> = Vec::new();
    for line in content.lines() {
        if is_todo_line(line) {
            todos.push(line);
        } else {
            prose.push(line);
        }
    }
    let prose_text = prose.join("\n");
    if prose_text.trim().is_empty() {
        return Err(AiError::Malformed(
            "nothing to rewrite — the note only contains to-do items".into(),
        ));
    }
    let text = provider.generate_text(&rewrite_prompt(&prose_text)).await?;
    let rewritten = text.trim();
    if rewritten.is_empty() {
        return Err(AiError::Malformed(
            "the model returned an empty rewrite".into(),
        ));
    }
    if todos.is_empty() {
        return Ok(rewritten.to_string());
    }
    // Re-attach the untouched to-do lines at the end, verbatim, original order.
    let mut out = String::with_capacity(rewritten.len() + 64);
    out.push_str(rewritten);
    for todo in todos {
        out.push('\n');
        out.push_str(todo);
    }
    Ok(out)
}

/// Execute one claimed job. Marks the job done / retry-pending / failed.
pub async fn execute_job(pool: &SqlitePool, provider: &dyn AiProvider, job: &AiJob) {
    let now = chrono::Utc::now().to_rfc3339();
    let result = match job.job_type.as_str() {
        "categorize" => categorize_job(pool, provider, &job.note_id).await,
        other => Err(AiError::Malformed(format!("unknown job type '{other}'"))),
    };
    match result {
        Ok(()) => {
            if let Err(e) = db::finish_job(pool, job.id, "done", None, &now).await {
                error!("failed to mark job {} done: {e}", job.id);
            }
        }
        Err(e) => {
            let err = e.to_string();
            if job.attempts >= MAX_ATTEMPTS {
                warn!("job {} failed permanently: {err}", job.id);
                let _ = db::finish_job(pool, job.id, "failed", Some(&err), &now).await;
            } else {
                warn!(
                    "job {} attempt {} failed: {err} — retrying",
                    job.id, job.attempts
                );
                let _ = db::finish_job(pool, job.id, "pending", Some(&err), &now).await;
            }
        }
    }
}

/// The categorize job: note + existing categories → LLM → pending proposals.
async fn categorize_job(
    pool: &SqlitePool,
    provider: &dyn AiProvider,
    note_id: &str,
) -> Result<(), AiError> {
    let note = db::find_note(pool, note_id)
        .await
        .map_err(|e| AiError::Malformed(e.to_string()))?;
    let Some(note) = note else {
        return Ok(()); // note deleted meanwhile — nothing to do
    };
    // Only active inbox notes get filed; anything else means the situation
    // changed since the job was enqueued — skip silently.
    if note.status != "inbox" || note.archived_at.is_some() || note.note_type != "note" {
        return Ok(());
    }
    let existing = db::list_categories(pool)
        .await
        .map_err(|e| AiError::Malformed(e.to_string()))?
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    if existing.is_empty() {
        return Ok(()); // no categories to propose from — nothing to do
    }
    let already = db::categories_for(pool, note_id)
        .await
        .map_err(|e| AiError::Malformed(e.to_string()))?;

    let prompt = categorize_prompt(&note.title, &note.content, &existing);
    let text = provider.generate_json(&prompt).await?;
    let suggestions = parse_suggestions(&text, &existing, &already)?;
    if suggestions.is_empty() {
        info!("no category suggestions for note {note_id}");
        return Ok(());
    }
    let now = chrono::Utc::now().to_rfc3339();
    db::insert_proposals(pool, note_id, &suggestions, &now)
        .await
        .map_err(|e| AiError::Malformed(e.to_string()))?;
    info!("note {note_id}: proposed {:?}", suggestions);
    Ok(())
}

/// The background worker: claim oldest pending job, execute, repeat.
/// Single worker by design (the model does one inference at a time anyway).
pub async fn run_worker(pool: SqlitePool, provider: Arc<dyn AiProvider>, enabled: bool) {
    if !enabled {
        info!("AI worker disabled (OLLAMA_ENABLED=false)");
        return;
    }
    info!("AI worker started");
    loop {
        let now = chrono::Utc::now().to_rfc3339();
        match db::claim_next_job(&pool, &now).await {
            Ok(Some(job)) => {
                execute_job(&pool, provider.as_ref(), &job).await;
                // Small pause after a failure so a down Ollama isn't hammered.
                if job.attempts > 1 {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
            Ok(None) => tokio::time::sleep(Duration::from_secs(2)).await,
            Err(e) => {
                error!("worker claim failed: {e}");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

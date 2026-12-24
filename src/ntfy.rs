//! ntfy reminder delivery (spec 4.5): an in-app scheduler scans due,
//! not-yet-fired reminders and publishes them to an ntfy topic. The
//! notification carries a tap-through `click` URL plus a `view` action that
//! open the note in the web UI, where the Done button lives (spec flow 1).
//!
//! Exactly-once firing: a reminder is marked `notified_at` only after a
//! successful publish; a failed publish is retried on the next round. Editing
//! the due date re-arms the reminder (notified_at is reset by the API).
//!
//! Disabled unless NTFY_TOPIC is set (same opt-in pattern as OLLAMA_ENABLED).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use tracing::{error, info, warn};

use crate::db;
use crate::models::Note;

/// Max characters of note content sent as the ntfy message (ntfy caps
/// messages at 4096 bytes; reminders stay short and readable).
const MESSAGE_MAX_CHARS: usize = 1000;

/// ntfy + web-UI configuration, from the environment.
#[derive(Debug, Clone)]
pub struct NtfyConfig {
    /// ntfy server root, e.g. https://ntfy.sh (NTFY_URL).
    pub base_url: String,
    /// Topic to publish to (NTFY_TOPIC). Required — unset means disabled.
    pub topic: String,
    /// Bearer token for token-protected topics (NTFY_TOKEN, optional).
    pub token: Option<String>,
    /// Public base URL of the web UI; taps open {app_base_url}/notes/{id}
    /// (APP_BASE_URL).
    pub app_base_url: String,
    /// Scanner interval in seconds (NTFY_POLL_SECS, default 30).
    pub poll_secs: u64,
}

impl NtfyConfig {
    /// Read the configuration from the environment. Returns None when
    /// NTFY_TOPIC is unset or empty — reminder delivery is then disabled.
    pub fn from_env() -> Option<Self> {
        let topic = std::env::var("NTFY_TOPIC").ok()?.trim().to_string();
        if topic.is_empty() {
            return None;
        }
        let token = std::env::var("NTFY_TOKEN")
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let poll_secs = std::env::var("NTFY_POLL_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(30);
        Some(Self {
            base_url: std::env::var("NTFY_URL").unwrap_or_else(|_| "https://ntfy.sh".to_string()),
            topic,
            token,
            app_base_url: std::env::var("APP_BASE_URL")
                .unwrap_or_else(|_| "https://brain.lukaskiefer.dev".to_string()),
            poll_secs,
        })
    }
}

/// Publish failure. The scanner logs it and retries next round — the
/// reminder stays un-notified, so nothing is lost.
#[derive(Debug)]
pub struct NtfyError(pub String);

impl std::fmt::Display for NtfyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ntfy publish failed: {}", self.0)
    }
}

/// The notification backend contract. One impl today (ntfy over HTTP);
/// tests use a mock; APNs later swaps in behind the same trait.
#[async_trait]
pub trait Notifier: Send + Sync {
    async fn send_reminder(&self, note: &Note) -> Result<(), NtfyError>;
}

/// ntfy over its HTTP publish API (JSON publish to the server root, topic
/// in the body — the documented JSON publish form).
pub struct NtfyNotifier {
    client: reqwest::Client,
    config: NtfyConfig,
}

impl NtfyNotifier {
    pub fn new(config: NtfyConfig) -> Self {
        Self {
            client: reqwest::Client::new(),
            config,
        }
    }
}

#[async_trait]
impl Notifier for NtfyNotifier {
    async fn send_reminder(&self, note: &Note) -> Result<(), NtfyError> {
        let url = format!("{}/", self.config.base_url.trim_end_matches('/'));
        let mut req = self
            .client
            .post(url)
            .timeout(Duration::from_secs(30))
            .json(&reminder_payload(note, &self.config));
        if let Some(token) = &self.config.token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.map_err(|e| NtfyError(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(NtfyError(format!(
                "ntfy returned HTTP {}",
                resp.status().as_u16()
            )));
        }
        Ok(())
    }
}

/// The ntfy JSON publish body for a reminder (spec 4.5 flow 1): tapping the
/// notification (`click`) or the "Open" view action opens the note in the
/// web UI. No done-token is stored at ntfy in this slice.
///
/// The URL uses /overview/{id}, NOT /notes/{id}: the latter collides with
/// the token-protected API route GET /notes/{id}, so a fresh browser load
/// (what a notification tap is) would hit the API and get a 401 instead of
/// the SPA. /overview/{id} is an existing SPA route that serves index.html.
pub fn reminder_payload(note: &Note, config: &NtfyConfig) -> serde_json::Value {
    let url = format!(
        "{}/overview/{}",
        config.app_base_url.trim_end_matches('/'),
        note.id
    );
    let title = if note.title.trim().is_empty() {
        "Reminder".to_string()
    } else {
        note.title.clone()
    };
    let message: String = note.content.chars().take(MESSAGE_MAX_CHARS).collect();
    serde_json::json!({
        "topic": config.topic.clone(),
        "title": title,
        "message": message,
        "tags": ["alarm_clock"],
        "click": url.clone(),
        "actions": [
            { "action": "view", "label": "Open", "url": url }
        ],
    })
}

/// One scanner round: publish every due, not-yet-notified reminder and mark
/// the successfully published ones as notified. Returns how many fired.
/// Failures are logged and left un-notified for the next round.
pub async fn scan_due(pool: &SqlitePool, notifier: &dyn Notifier, now: DateTime<Utc>) -> usize {
    let due = match db::due_reminders(pool, now).await {
        Ok(due) => due,
        Err(e) => {
            error!("reminder scan failed: {e}");
            return 0;
        }
    };
    let mut sent = 0;
    for note in &due {
        match notifier.send_reminder(note).await {
            Ok(()) => {
                if let Err(e) = db::mark_notified(pool, &note.id, &now.to_rfc3339()).await {
                    error!("failed to mark reminder {} notified: {e}", note.id);
                } else {
                    sent += 1;
                    info!("reminder {} fired via ntfy", note.id);
                }
            }
            Err(e) => warn!("reminder {}: {e}", note.id),
        }
    }
    sent
}

/// The scheduler loop: scan immediately on start (reminders that came due
/// while the app was down still fire), then every `poll_secs`.
pub async fn run_scheduler(pool: SqlitePool, notifier: Arc<dyn Notifier>, poll_secs: u64) {
    info!("ntfy reminder scheduler started (every {poll_secs}s)");
    loop {
        scan_due(&pool, notifier.as_ref(), Utc::now()).await;
        tokio::time::sleep(Duration::from_secs(poll_secs)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> NtfyConfig {
        NtfyConfig {
            base_url: "https://ntfy.sh".to_string(),
            topic: "brain-reminders".to_string(),
            token: None,
            app_base_url: "https://brain.example.dev".to_string(),
            poll_secs: 30,
        }
    }

    fn note(title: &str, content: &str) -> Note {
        Note {
            id: "abc123".to_string(),
            title: title.to_string(),
            content: content.to_string(),
            source: "web".to_string(),
            status: "overview".to_string(),
            note_type: "reminder".to_string(),
            due: Some("2025-01-15T09:00:00Z".to_string()),
            archived_at: None,
            ai_rewritten_content: None,
            notified_at: None,
            created_at: "2025-01-15T08:00:00Z".to_string(),
            updated_at: "2025-01-15T08:00:00Z".to_string(),
        }
    }

    #[test]
    fn payload_carries_click_and_view_action_to_web_ui() {
        let p = reminder_payload(&note("Call Sarah", "about the trip"), &config());
        assert_eq!(p["topic"], "brain-reminders");
        assert_eq!(p["title"], "Call Sarah");
        assert_eq!(p["message"], "about the trip");
        assert_eq!(p["click"], "https://brain.example.dev/overview/abc123");
        assert_eq!(p["actions"][0]["action"], "view");
        assert_eq!(
            p["actions"][0]["url"],
            "https://brain.example.dev/overview/abc123"
        );
    }

    #[test]
    fn payload_falls_back_to_generic_title() {
        let p = reminder_payload(&note("", "content"), &config());
        assert_eq!(p["title"], "Reminder");
    }

    #[test]
    fn payload_truncates_long_content() {
        let long = "x".repeat(5000);
        let p = reminder_payload(&note("t", &long), &config());
        assert_eq!(
            p["message"].as_str().unwrap().chars().count(),
            MESSAGE_MAX_CHARS
        );
    }
}

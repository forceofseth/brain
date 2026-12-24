//! Delivery orchestration: channels (ntfy, web push), per-channel
//! exactly-once reminder firing, and the daily inbox nudge (spec 4.6).
//!
//! Each channel tracks its own fired flag on the note (`notified_at` for
//! ntfy, `push_notified_at` for web push), so a failure on one channel
//! retries only that channel next round — never re-sending on the others.
//! `DELIVERY_CHANNEL` selects the active channels: `ntfy`, `webpush`,
//! `both` (default). A channel with no targets (ntfy topic unset, no push
//! subscriptions) is a no-op success.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use sqlx::SqlitePool;
use tracing::{error, info, warn};

use crate::db;
use crate::models::Note;

/// Max characters of note content sent as a notification body.
const BODY_MAX_CHARS: usize = 1000;

/// A channel-agnostic notification. `url` is the deep link opened on tap
/// (absolute URL, inside the PWA scope); `tag` doubles as the web push
/// Topic header (≤32 base64url chars) and the notification dedup tag.
#[derive(Debug, Clone)]
pub struct PushMessage {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
    /// Emoji name for ntfy's tags field (web push ignores it).
    pub ntfy_tag: String,
}

impl PushMessage {
    /// Build the message for a due reminder: title falls back to "Reminder",
    /// body is truncated, the tap URL opens the note in the web UI
    /// (/overview/{id} — /notes/{id} collides with the API route), and the
    /// tag stays within the web push Topic header limit.
    pub fn for_reminder(note: &Note, app_base_url: &str) -> Self {
        let short_id: String = note.id.chars().take(8).collect();
        Self {
            title: if note.title.trim().is_empty() {
                "Reminder".to_string()
            } else {
                note.title.clone()
            },
            body: note.content.chars().take(BODY_MAX_CHARS).collect(),
            url: format!(
                "{}/overview/{}",
                app_base_url.trim_end_matches('/'),
                note.id
            ),
            tag: format!("r-{short_id}"),
            ntfy_tag: "alarm_clock".to_string(),
        }
    }

    /// The daily inbox nudge (spec 4.6): live inbox count, tap opens inbox.
    pub fn for_nudge(count: i64, app_base_url: &str) -> Self {
        Self {
            title: "Daily filing".to_string(),
            body: format!(
                "{count} {} waiting in your inbox",
                if count == 1 { "note" } else { "notes" }
            ),
            url: format!("{}/inbox", app_base_url.trim_end_matches('/')),
            tag: "daily-nudge".to_string(),
            ntfy_tag: "memo".to_string(),
        }
    }
}

/// A delivery channel (ntfy, web push). Errors are stringly — the
/// orchestrator only needs to log and retry.
#[async_trait]
pub trait Channel: Send + Sync {
    async fn send(&self, msg: &PushMessage) -> Result<(), String>;
}

/// The enabled channels. `None` = channel disabled.
#[derive(Clone, Default)]
pub struct ChannelSet {
    pub ntfy: Option<Arc<dyn Channel>>,
    pub webpush: Option<Arc<dyn Channel>>,
}

impl ChannelSet {
    /// Apply DELIVERY_CHANNEL (`ntfy` | `webpush` | `both`, default `both`)
    /// to the constructed channels.
    pub fn from_env(ntfy: Option<Arc<dyn Channel>>, webpush: Option<Arc<dyn Channel>>) -> Self {
        match std::env::var("DELIVERY_CHANNEL").as_deref() {
            Ok("ntfy") => Self {
                ntfy,
                webpush: None,
            },
            Ok("webpush") => Self {
                ntfy: None,
                webpush,
            },
            _ => Self { ntfy, webpush },
        }
    }

    fn due_flags(&self) -> db::DueChannels {
        db::DueChannels {
            ntfy: self.ntfy.is_some(),
            webpush: self.webpush.is_some(),
        }
    }
}

/// One scanner round for due reminders. Returns how many reminders are
/// fully delivered (all enabled channels fired). A channel that fails
/// stays unmarked and is retried next round; channels that already fired
/// are not re-sent.
pub async fn scan_due(
    pool: &SqlitePool,
    channels: &ChannelSet,
    now: DateTime<Utc>,
    app_base_url: &str,
) -> usize {
    let due = match db::due_reminders(pool, now, channels.due_flags()).await {
        Ok(due) => due,
        Err(e) => {
            error!("reminder scan failed: {e}");
            return 0;
        }
    };
    let mut delivered = 0;
    for note in &due {
        let msg = PushMessage::for_reminder(note, app_base_url);
        let now_str = now.to_rfc3339();
        let mut all_done = true;

        if let Some(ch) = &channels.ntfy {
            if note.notified_at.is_none() {
                match ch.send(&msg).await {
                    Ok(()) => {
                        if let Err(e) = db::mark_notified(pool, &note.id, &now_str).await {
                            error!("failed to mark reminder {} notified: {e}", note.id);
                            all_done = false;
                        }
                    }
                    Err(e) => {
                        warn!("reminder {} ntfy: {e}", note.id);
                        all_done = false;
                    }
                }
            }
        }
        if let Some(ch) = &channels.webpush {
            if note.push_notified_at.is_none() {
                match ch.send(&msg).await {
                    Ok(()) => {
                        if let Err(e) = db::mark_push_notified(pool, &note.id, &now_str).await {
                            error!("failed to mark reminder {} push-notified: {e}", note.id);
                            all_done = false;
                        }
                    }
                    Err(e) => {
                        warn!("reminder {} web push: {e}", note.id);
                        all_done = false;
                    }
                }
            }
        }
        if all_done {
            delivered += 1;
            info!("reminder {} delivered", note.id);
        }
    }
    delivered
}

/// Daily nudge configuration (spec 4.6): local evening time + IANA timezone.
pub struct NudgeConfig {
    pub time: NaiveTime,
    pub tz: Tz,
}

impl NudgeConfig {
    /// From NUDGE_TIME ("HH:MM", default 20:00) and NUDGE_TZ (IANA name,
    /// default Europe/Zurich). None when unparseable (nudge disabled).
    pub fn from_env() -> Option<Self> {
        let tz: Tz = std::env::var("NUDGE_TZ")
            .unwrap_or_else(|_| "Europe/Zurich".to_string())
            .parse()
            .ok()?;
        let time = NaiveTime::parse_from_str(
            &std::env::var("NUDGE_TIME").unwrap_or_else(|_| "20:00".to_string()),
            "%H:%M",
        )
        .ok()?;
        Some(Self { time, tz })
    }
}

/// Send the daily inbox nudge when it is past the configured local time,
/// not yet sent today (local date), and the inbox is non-empty. Returns
/// true when a nudge was sent. Skipped silently on empty-inbox days.
pub async fn maybe_nudge(
    pool: &SqlitePool,
    channels: &ChannelSet,
    cfg: &NudgeConfig,
    now: DateTime<Utc>,
    app_base_url: &str,
) -> bool {
    let local = now.with_timezone(&cfg.tz);
    if local.time() < cfg.time {
        return false;
    }
    let today = local.date_naive().to_string();
    match db::get_kv(pool, "nudge_last_sent").await {
        Ok(Some(d)) if d == today => return false,
        Ok(_) => {}
        Err(e) => {
            error!("nudge state read failed: {e}");
            return false;
        }
    }
    let count = match db::inbox_count(pool).await {
        Ok(c) => c,
        Err(e) => {
            error!("inbox count failed: {e}");
            return false;
        }
    };
    if count == 0 {
        return false;
    }
    let msg = PushMessage::for_nudge(count, app_base_url);
    let mut any = false;
    if let Some(ch) = &channels.ntfy {
        match ch.send(&msg).await {
            Ok(()) => any = true,
            Err(e) => warn!("nudge ntfy: {e}"),
        }
    }
    if let Some(ch) = &channels.webpush {
        match ch.send(&msg).await {
            Ok(()) => any = true,
            Err(e) => warn!("nudge web push: {e}"),
        }
    }
    if any {
        if let Err(e) = db::set_kv(pool, "nudge_last_sent", &today).await {
            error!("nudge state write failed: {e}");
        }
        info!("daily nudge sent ({count} inbox notes)");
    }
    any
}

/// The scheduler loop: reminder scan + nudge check immediately on start
/// (reminders that came due while the app was down still fire), then every
/// NTFY_POLL_SECS (default 30).
pub async fn run_scheduler(
    pool: SqlitePool,
    channels: ChannelSet,
    nudge: Option<NudgeConfig>,
    app_base_url: String,
) {
    let poll_secs: u64 = std::env::var("NTFY_POLL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    info!(
        "delivery scheduler started (every {poll_secs}s, ntfy={}, webpush={}, nudge={})",
        channels.ntfy.is_some(),
        channels.webpush.is_some(),
        nudge.is_some()
    );
    loop {
        let now = Utc::now();
        scan_due(&pool, &channels, now, &app_base_url).await;
        if let Some(cfg) = &nudge {
            maybe_nudge(&pool, &channels, cfg, now, &app_base_url).await;
        }
        tokio::time::sleep(Duration::from_secs(poll_secs)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, content: &str) -> Note {
        Note {
            id: "abcdef12-3456-7890-abcd-ef1234567890".to_string(),
            title: title.to_string(),
            content: content.to_string(),
            source: "web".to_string(),
            status: "overview".to_string(),
            note_type: "reminder".to_string(),
            due: Some("2025-01-15T09:00:00Z".to_string()),
            archived_at: None,
            ai_rewritten_content: None,
            notified_at: None,
            push_notified_at: None,
            created_at: "2025-01-15T08:00:00Z".to_string(),
            updated_at: "2025-01-15T08:00:00Z".to_string(),
        }
    }

    #[test]
    fn reminder_message_opens_note_and_falls_back_title() {
        let m = PushMessage::for_reminder(&note("", "body"), "https://brain.example.dev");
        assert_eq!(m.title, "Reminder");
        assert_eq!(
            m.url,
            "https://brain.example.dev/overview/abcdef12-3456-7890-abcd-ef1234567890"
        );
        assert!(m.tag.len() <= 32, "tag must fit the web push Topic header");
    }

    #[test]
    fn reminder_message_truncates_long_bodies() {
        let long = "x".repeat(5000);
        let m = PushMessage::for_reminder(&note("t", &long), "https://b.example");
        assert_eq!(m.body.chars().count(), BODY_MAX_CHARS);
    }

    #[test]
    fn nudge_message_has_count_and_inbox_link() {
        let m = PushMessage::for_nudge(3, "https://brain.example.dev");
        assert_eq!(m.body, "3 notes waiting in your inbox");
        assert_eq!(m.url, "https://brain.example.dev/inbox");
        let one = PushMessage::for_nudge(1, "https://brain.example.dev");
        assert_eq!(one.body, "1 note waiting in your inbox");
    }
}

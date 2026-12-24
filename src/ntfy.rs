//! ntfy delivery channel (spec 4.5): publishes notifications to an ntfy
//! topic via its JSON publish API. Orchestration (scanning, exactly-once,
//! scheduling) lives in `delivery`; this module is just the channel.
//!
//! Enabled when NTFY_TOPIC is set; NTFY_URL defaults to https://ntfy.sh,
//! NTFY_TOKEN is an optional Bearer token for protected topics.

use async_trait::async_trait;

use crate::delivery::{Channel, PushMessage};

/// ntfy server + topic configuration, from the environment.
#[derive(Debug, Clone)]
pub struct NtfyConfig {
    /// ntfy server root, e.g. https://ntfy.sh (NTFY_URL).
    pub base_url: String,
    /// Topic to publish to (NTFY_TOPIC). Required — unset means disabled.
    pub topic: String,
    /// Bearer token for token-protected topics (NTFY_TOKEN, optional).
    pub token: Option<String>,
}

impl NtfyConfig {
    /// Read the configuration from the environment. Returns None when
    /// NTFY_TOPIC is unset or empty — the ntfy channel is then disabled.
    pub fn from_env() -> Option<Self> {
        let topic = std::env::var("NTFY_TOPIC").ok()?.trim().to_string();
        if topic.is_empty() {
            return None;
        }
        let token = std::env::var("NTFY_TOKEN")
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        Some(Self {
            base_url: std::env::var("NTFY_URL").unwrap_or_else(|_| "https://ntfy.sh".to_string()),
            topic,
            token,
        })
    }
}

/// The ntfy JSON publish body: tap (`click`) or the "Open" view action
/// opens the message's deep link in the web UI.
pub fn ntfy_payload(msg: &PushMessage, config: &NtfyConfig) -> serde_json::Value {
    serde_json::json!({
        "topic": config.topic.clone(),
        "title": msg.title,
        "message": msg.body,
        "tags": [msg.ntfy_tag],
        "click": msg.url.clone(),
        "actions": [
            { "action": "view", "label": "Open", "url": msg.url }
        ],
    })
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
impl Channel for NtfyNotifier {
    async fn send(&self, msg: &PushMessage) -> Result<(), String> {
        let url = format!("{}/", self.config.base_url.trim_end_matches('/'));
        let mut req = self
            .client
            .post(url)
            .timeout(std::time::Duration::from_secs(30))
            .json(&ntfy_payload(msg, &self.config));
        if let Some(token) = &self.config.token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.map_err(|e| format!("ntfy send: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("ntfy returned HTTP {}", resp.status().as_u16()));
        }
        Ok(())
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
        }
    }

    fn msg() -> PushMessage {
        PushMessage {
            title: "Call Sarah".to_string(),
            body: "about the trip".to_string(),
            url: "https://brain.example.dev/overview/abc123".to_string(),
            tag: "r-abc123".to_string(),
            ntfy_tag: "alarm_clock".to_string(),
        }
    }

    #[test]
    fn payload_carries_click_and_view_action_to_web_ui() {
        let p = ntfy_payload(&msg(), &config());
        assert_eq!(p["topic"], "brain-reminders");
        assert_eq!(p["title"], "Call Sarah");
        assert_eq!(p["message"], "about the trip");
        assert_eq!(p["tags"][0], "alarm_clock");
        assert_eq!(p["click"], "https://brain.example.dev/overview/abc123");
        assert_eq!(p["actions"][0]["action"], "view");
        assert_eq!(
            p["actions"][0]["url"],
            "https://brain.example.dev/overview/abc123"
        );
    }

    #[test]
    fn payload_uses_message_emoji_tag() {
        let mut m = msg();
        m.ntfy_tag = "memo".to_string();
        let p = ntfy_payload(&m, &config());
        assert_eq!(p["tags"][0], "memo");
    }
}

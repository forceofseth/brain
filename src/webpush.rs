//! Web Push delivery (RFC 8030 / 8291 / 8292).
//!
//! The `web-push` crate does payload encryption (aes128gcm) and VAPID
//! signing; requests are assembled with its `request_builder` and sent
//! with reqwest (avoiding the crate's isahc/hyper client stacks).
//!
//! VAPID keys are auto-generated on first run and persisted as JSON at
//! VAPID_KEYS_FILE (default ./vapid.json; /data/vapid.json in prod, next
//! to the database volume). The private key never leaves the server; the
//! public key is served to browsers via GET /push/vapid-public-key.
//! Losing the keys file invalidates existing subscriptions — users simply
//! re-subscribe in Settings.

use std::sync::Arc;

use async_trait::async_trait;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sqlx::SqlitePool;
use tracing::{info, warn};
use web_push::{
    request_builder::build_request, ContentEncoding, SubscriptionInfo, VapidSignatureBuilder,
    WebPushMessageBuilder,
};

use crate::db;
use crate::delivery::{Channel, PushMessage};
use crate::models::PushSubscription;

/// VAPID keypair + reusable signer.
pub struct VapidKeys {
    public_b64: String,
    signer: web_push::PartialVapidSignatureBuilder,
}

impl VapidKeys {
    /// Load keys from `path`, or generate and persist a fresh pair on
    /// first run. The file stores the base64url (no padding) raw private
    /// scalar and the derived public key.
    pub fn load_or_generate(path: &str) -> Result<Self, String> {
        if let Ok(json) = std::fs::read_to_string(path) {
            let v: serde_json::Value =
                serde_json::from_str(&json).map_err(|e| format!("vapid keys parse: {e}"))?;
            let private_b64 = v["private"]
                .as_str()
                .ok_or("vapid keys file missing 'private'")?
                .to_string();
            return Self::from_private_b64(&private_b64);
        }
        let key_pair = jwt_simple::algorithms::ES256KeyPair::generate();
        let private_b64 = URL_SAFE_NO_PAD.encode(key_pair.to_bytes());
        let keys = Self::from_private_b64(&private_b64)?;
        let json = serde_json::json!({
            "private": private_b64,
            "public": keys.public_b64,
        });
        std::fs::write(path, json.to_string()).map_err(|e| format!("vapid keys write: {e}"))?;
        info!("generated new VAPID keypair at {path}");
        Ok(keys)
    }

    fn from_private_b64(private_b64: &str) -> Result<Self, String> {
        let signer = VapidSignatureBuilder::from_base64_no_sub(private_b64)
            .map_err(|e| format!("vapid key invalid: {e}"))?;
        let public_b64 = URL_SAFE_NO_PAD.encode(signer.get_public_key());
        Ok(Self { public_b64, signer })
    }

    /// base64url (no padding) uncompressed P-256 public point — what
    /// browsers pass as `applicationServerKey`.
    pub fn public_key_b64(&self) -> &str {
        &self.public_b64
    }
}

/// The JSON payload the service worker shows as a notification.
pub fn push_payload(msg: &PushMessage) -> Vec<u8> {
    serde_json::json!({
        "title": msg.title,
        "body": msg.body,
        "url": msg.url,
        "tag": msg.tag,
    })
    .to_string()
    .into_bytes()
}

pub struct WebPushSender {
    pool: SqlitePool,
    client: reqwest::Client,
    keys: Arc<VapidKeys>,
    /// VAPID `sub` claim (a https: URL or mailto: per RFC 8292).
    subject: String,
}

impl WebPushSender {
    pub fn new(pool: SqlitePool, keys: Arc<VapidKeys>, subject: String) -> Self {
        Self {
            pool,
            client: reqwest::Client::new(),
            keys,
            subject,
        }
    }

    /// Send to one subscription. Ok(true) = delivered, Ok(false) = the
    /// subscription is gone (404/410 — caller removes it).
    async fn send_to(&self, sub: &PushSubscription, msg: &PushMessage) -> Result<bool, String> {
        let info = SubscriptionInfo::new(&sub.endpoint, &sub.p256dh, &sub.auth);
        let mut sig_builder = self.keys.signer.clone().add_sub_info(&info);
        sig_builder.add_claim("sub", self.subject.as_str());
        let vapid = sig_builder
            .build()
            .map_err(|e| format!("vapid sign: {e}"))?;

        let payload = push_payload(msg);
        let mut builder = WebPushMessageBuilder::new(&info);
        builder.set_ttl(60 * 60 * 12); // hold up to 12h if the device is offline
        builder.set_urgency(web_push::Urgency::High);
        builder.set_topic(msg.tag.clone());
        builder.set_payload(ContentEncoding::Aes128Gcm, &payload);
        builder.set_vapid_signature(vapid);
        let message = builder.build().map_err(|e| format!("message build: {e}"))?;

        // http 0.2 request (web-push's http version) -> reqwest.
        let (parts, body) = build_request::<Vec<u8>>(message).into_parts();
        let url = parts.uri.to_string();
        let mut req = self.client.post(&url);
        for (name, value) in parts.headers.iter() {
            if let (Ok(n), Ok(v)) = (
                reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()),
                reqwest::header::HeaderValue::from_str(value.to_str().unwrap_or("")),
            ) {
                req = req.header(n, v);
            }
        }
        let resp = req
            .body(body)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("push send: {e}"))?;
        let status = resp.status().as_u16();
        match status {
            s if (200..300).contains(&s) => Ok(true),
            404 | 410 => Ok(false),
            s => Err(format!("push service HTTP {s}")),
        }
    }
}

#[async_trait]
impl Channel for WebPushSender {
    async fn send(&self, msg: &PushMessage) -> Result<(), String> {
        let subs = db::list_push_subscriptions(&self.pool)
            .await
            .map_err(|e| format!("list subscriptions: {e}"))?;
        if subs.is_empty() {
            // No targets: vacuous success (same semantics as an unconfigured
            // ntfy topic). New subscribers don't get a backlog burst.
            return Ok(());
        }
        let mut failures = 0;
        for sub in &subs {
            match self.send_to(sub, msg).await {
                Ok(true) => {}
                Ok(false) => {
                    info!("push subscription gone, removing: {}", sub.endpoint);
                    if let Err(e) = db::delete_push_subscription(&self.pool, &sub.endpoint).await {
                        warn!("failed to remove dead subscription: {e}");
                    }
                }
                Err(e) => {
                    warn!("web push to {} failed: {e}", sub.endpoint);
                    failures += 1;
                }
            }
        }
        if failures > 0 && failures == subs.len() {
            Err(format!("all {failures} push deliveries failed"))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_carries_title_body_url_tag() {
        let msg = PushMessage {
            title: "T".into(),
            body: "B".into(),
            url: "https://x.example/overview/1".into(),
            tag: "r-abc".into(),
            ntfy_tag: "alarm_clock".into(),
        };
        let v: serde_json::Value = serde_json::from_slice(&push_payload(&msg)).unwrap();
        assert_eq!(v["title"], "T");
        assert_eq!(v["body"], "B");
        assert_eq!(v["url"], "https://x.example/overview/1");
        assert_eq!(v["tag"], "r-abc");
    }

    #[test]
    fn vapid_keys_generate_persist_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vapid.json");
        let path_str = path.to_str().unwrap();

        let k1 = VapidKeys::load_or_generate(path_str).unwrap();
        assert!(path.exists());
        let public1 = k1.public_key_b64().to_string();
        assert!(!public1.is_empty());

        // reload from disk derives the same public key
        let k2 = VapidKeys::load_or_generate(path_str).unwrap();
        assert_eq!(k2.public_key_b64(), public1);

        // public key is a base64url uncompressed P-256 point (65 bytes)
        let raw = URL_SAFE_NO_PAD.decode(&public1).unwrap();
        assert_eq!(raw.len(), 65);
        assert_eq!(raw[0], 4);
    }
}

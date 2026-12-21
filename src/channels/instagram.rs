//! Instagram direct messages through Meta's official API
//! ("Instagram API with Instagram Login"), for a professional account.
//!
//! Two ways to receive: polling (default, works at home) and webhooks.

use super::{Channel, split_message};
use crate::{
    config::{InstagramConfig, InstagramMode, Paths, Secrets},
    model::{ChannelKind, Incoming, Peer, Source},
    store::Store,
    watch::links,
};
use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::sync::mpsc;
use url::Url;

/// Instagram counts bytes, not characters.
const TEXT_LIMIT: usize = 1000;
/// Tokens live for 60 days and may be renewed once they are a day old.
const REFRESH_DAYS: i64 = 7;

pub struct Instagram {
    http: reqwest::Client,
    config: InstagramConfig,
    secrets: RwLock<Secrets>,
    paths: Paths,
    store: Arc<Store>,
}

/// The token is not valid (any more).
#[derive(Debug)]
struct Unauthorized(String);
impl std::fmt::Display for Unauthorized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Instagram: {}", self.0)
    }
}
impl std::error::Error for Unauthorized {}

impl Instagram {
    pub fn new(
        http: reqwest::Client,
        config: InstagramConfig,
        secrets: Secrets,
        paths: Paths,
        store: Arc<Store>,
    ) -> Result<Self> {
        ensure!(
            secrets.instagram_token.is_some(),
            "no Instagram token, run `reelhand init`"
        );
        if config.mode == InstagramMode::Webhook {
            ensure!(
                secrets.instagram_app_secret.is_some() && secrets.instagram_verify_token.is_some(),
                "webhook mode needs instagram_app_secret and instagram_verify_token in secrets.toml"
            );
        }
        Ok(Self {
            http,
            config,
            secrets: RwLock::new(secrets),
            paths,
            store,
        })
    }

    fn token(&self) -> String {
        let secrets = self.secrets.read().unwrap_or_else(|e| e.into_inner());
        secrets.instagram_token.clone().unwrap_or_default()
    }

    async fn send(&self, builder: reqwest::RequestBuilder) -> Result<Value> {
        let body: Value = builder
            .bearer_auth(self.token())
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| e.without_url())?
            .json()
            .await
            .map_err(|e| e.without_url())?;
        if let Some(error) = body.get("error") {
            let text = error["message"]
                .as_str()
                .unwrap_or("unknown error")
                .to_string();
            if error["code"] == 190 {
                bail!(Unauthorized(text));
            }
            bail!("Instagram: {text}");
        }
        Ok(body)
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let url = format!(
            "{}/{}/{path}",
            self.config.api_base, self.config.api_version
        );
        self.send(self.http.get(url).query(query)).await
    }

    /// Returns our own account id and name.
    pub async fn check(&self) -> Result<(String, String)> {
        let me = self.get("me", &[("fields", "user_id,username")]).await?;
        let id = me["user_id"]
            .as_str()
            .map(String::from)
            .or_else(|| me["user_id"].as_u64().map(|n| n.to_string()))
            .context("Instagram did not tell us the account id")?;
        Ok((id, me["username"].as_str().unwrap_or_default().into()))
    }

    async fn refresh_if_due(&self) -> Result<()> {
        let due = self.store.read(|s| {
            s.instagram_refreshed
                .is_none_or(|t| (Utc::now() - t).num_days() >= REFRESH_DAYS)
        });
        if !due {
            return Ok(());
        }
        // This endpoint only takes the token as a parameter.
        let url = format!("{}/refresh_access_token", self.config.api_base);
        let token = self.token();
        let query = [("grant_type", "ig_refresh_token"), ("access_token", &token)];
        let body = self.send(self.http.get(url).query(&query)).await?;
        let fresh = body["access_token"]
            .as_str()
            .context("Instagram: no new token")?;
        if std::env::var_os("REELHAND_INSTAGRAM_TOKEN").is_none() {
            // Read again, so nothing from the environment ends up on disk.
            let mut on_disk = Secrets::load(&self.paths)?;
            on_disk.instagram_token = Some(fresh.into());
            on_disk.save(&self.paths)?;
        }
        self.secrets
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .instagram_token = Some(fresh.into());
        self.store
            .update(|s| s.instagram_refreshed = Some(Utc::now()))?;
        tracing::info!("renewed the Instagram token");
        Ok(())
    }

    async fn poll(&self, tx: &mpsc::Sender<Incoming>) -> Result<()> {
        let (own_id, _) = self.check().await?;
        // Old conversations are none of the agent's business.
        let since = self.store.read(|s| s.instagram_since);
        let mut since = match since {
            Some(since) => since,
            None => {
                let now = Utc::now();
                self.store.update(|s| s.instagram_since = Some(now))?;
                now
            }
        };
        let mut known: HashMap<String, String> = HashMap::new();
        loop {
            if let Err(error) = self.refresh_if_due().await {
                tracing::debug!("token not renewed: {error:#}");
            }
            let list = self
                .get(
                    "me/conversations",
                    &[("platform", "instagram"), ("fields", "id,updated_time")],
                )
                .await?;
            let mut newest = since;
            for conversation in list["data"].as_array().into_iter().flatten() {
                let Some(id) = conversation["id"].as_str() else {
                    continue;
                };
                let updated = conversation["updated_time"].to_string();
                if known.get(id) == Some(&updated) {
                    continue;
                }
                let details = self
                    .get(
                        id,
                        &[(
                            "fields",
                            "messages.limit(20){id,created_time,from,message,attachments,shares}",
                        )],
                    )
                    .await?;
                let mut messages: Vec<_> = details["messages"]["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| Some((created(m)?, m)))
                    .filter(|(time, _)| *time >= since)
                    .collect();
                messages.sort_by_key(|(time, _)| *time);
                for (time, message) in messages {
                    newest = newest.max(time);
                    if let Some(incoming) = from_api(message, &own_id)
                        && tx.send(incoming).await.is_err()
                    {
                        return Ok(());
                    }
                }
                known.insert(id.into(), updated);
            }
            if newest > since {
                since = newest;
                self.store.update(|s| s.instagram_since = Some(since))?;
            }
            tokio::time::sleep(Duration::from_secs(self.config.poll_seconds.max(2))).await;
        }
    }

    async fn serve(self: Arc<Self>, tx: mpsc::Sender<Incoming>) -> Result<()> {
        let state = Hook {
            channel: self.clone(),
            tx,
        };
        let app = Router::new()
            .route("/instagram", get(verify).post(receive))
            .layer(DefaultBodyLimit::max(1024 * 1024))
            .with_state(state);
        let listener = tokio::net::TcpListener::bind(&self.config.webhook_bind)
            .await
            .with_context(|| format!("cannot listen on {}", self.config.webhook_bind))?;
        tracing::info!(
            "waiting for Instagram on http://{}/instagram",
            self.config.webhook_bind
        );
        let renew = self.clone();
        tokio::spawn(async move {
            loop {
                if let Err(error) = renew.refresh_if_due().await {
                    tracing::warn!("token not renewed: {error:#}");
                }
                tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
            }
        });
        axum::serve(listener, app).await?;
        Ok(())
    }
}

#[derive(Clone)]
struct Hook {
    channel: Arc<Instagram>,
    tx: mpsc::Sender<Incoming>,
}

async fn verify(
    State(hook): State<Hook>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<String, StatusCode> {
    let secrets = hook
        .channel
        .secrets
        .read()
        .unwrap_or_else(|e| e.into_inner());
    let expected = secrets.instagram_verify_token.as_deref();
    let given = query.get("hub.verify_token").map(String::as_str);
    if expected.is_some_and(|e| !e.is_empty()) && expected == given {
        Ok(query.get("hub.challenge").cloned().unwrap_or_default())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

async fn receive(State(hook): State<Hook>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let secret = {
        let secrets = hook
            .channel
            .secrets
            .read()
            .unwrap_or_else(|e| e.into_inner());
        secrets.instagram_app_secret.clone().unwrap_or_default()
    };
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !signature_is_valid(&secret, signature, &body) {
        return StatusCode::FORBIDDEN;
    }
    let Ok(event) = serde_json::from_slice::<Value>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    for incoming in from_webhook(&event) {
        if hook.tx.send(incoming).await.is_err() {
            return StatusCode::SERVICE_UNAVAILABLE;
        }
    }
    StatusCode::OK
}

fn signature_is_valid(secret: &str, header: &str, body: &[u8]) -> bool {
    let Some(given) = header
        .strip_prefix("sha256=")
        .and_then(|h| hex::decode(h).ok())
    else {
        return false;
    };
    if secret.is_empty() {
        return false;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(body);
    mac.verify_slice(&given).is_ok()
}

fn created(message: &Value) -> Option<DateTime<Utc>> {
    let text = message["created_time"].as_str()?;
    DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%z")
        .ok()
        .map(|t| t.to_utc())
}

/// A share is either the media file itself or a link to its page.
fn source(url: &str) -> Source {
    match Url::parse(url) {
        Ok(parsed) if links::is_video_link(&parsed, &[]) => Source::Link(url.into()),
        _ => Source::Direct(url.into()),
    }
}

fn from_api(message: &Value, own_id: &str) -> Option<Incoming> {
    let from = &message["from"];
    let id = from["id"].as_str()?;
    if id == own_id {
        return None;
    }
    let mut media: Vec<Source> = vec![];
    let shares = message["shares"]["data"].as_array().into_iter().flatten();
    let attachments = message["attachments"]["data"]
        .as_array()
        .into_iter()
        .flatten();
    let urls = shares
        .filter_map(|s| s["link"].as_str())
        .chain(attachments.filter_map(|a| {
            a["video_data"]["url"]
                .as_str()
                .or(a["image_data"]["url"].as_str())
                .or(a["file_url"].as_str())
        }));
    for url in urls {
        let source = source(url);
        if !media.contains(&source) {
            media.push(source);
        }
    }
    Some(Incoming {
        peer: Peer {
            channel: ChannelKind::Instagram,
            id: id.into(),
        },
        name: from["username"].as_str().unwrap_or("someone").into(),
        message_id: message["id"].as_str()?.into(),
        text: message["message"].as_str().unwrap_or_default().into(),
        media,
        reply_to: None,
    })
}

fn from_webhook(event: &Value) -> Vec<Incoming> {
    let mut found = vec![];
    let entries = event["entry"].as_array().into_iter().flatten();
    for item in entries.flat_map(|e| e["messaging"].as_array().into_iter().flatten()) {
        let message = &item["message"];
        let is = |flag: &str| message[flag].as_bool().unwrap_or(false);
        let (Some(sender), Some(mid)) = (item["sender"]["id"].as_str(), message["mid"].as_str())
        else {
            continue;
        };
        if is("is_echo") || is("is_deleted") {
            continue;
        }
        let mut media = vec![];
        for attachment in message["attachments"].as_array().into_iter().flatten() {
            // A shared post arrives twice for a while, as `share` and `ig_post`.
            if let Some(url) = attachment["payload"]["url"].as_str() {
                let source = source(url);
                if !media.contains(&source) {
                    media.push(source);
                }
            }
        }
        found.push(Incoming {
            peer: Peer {
                channel: ChannelKind::Instagram,
                id: sender.into(),
            },
            name: "someone".into(),
            message_id: mid.into(),
            text: message["text"].as_str().unwrap_or_default().into(),
            media,
            reply_to: message["reply_to"]["mid"].as_str().map(String::from),
        });
    }
    found
}

#[async_trait]
impl Channel for Instagram {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Instagram
    }

    async fn listen(self: Arc<Self>, tx: mpsc::Sender<Incoming>) -> Result<()> {
        if self.config.mode == InstagramMode::Webhook {
            return self.serve(tx).await;
        }
        let mut pause = 5;
        loop {
            let started = std::time::Instant::now();
            match self.poll(&tx).await {
                Ok(()) => return Ok(()),
                Err(error) if error.is::<Unauthorized>() => return Err(error),
                Err(error) => {
                    if started.elapsed() > Duration::from_secs(120) {
                        pause = 5;
                    }
                    tracing::warn!("{error:#}; next try in {pause} s");
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                    pause = (pause * 2).min(300);
                }
            }
        }
    }

    async fn send_text(&self, to: &str, text: &str) -> Result<Vec<String>> {
        let url = format!(
            "{}/{}/me/messages",
            self.config.api_base, self.config.api_version
        );
        let mut ids = vec![];
        for part in split_message(text, TEXT_LIMIT, str::len) {
            let body = json!({ "recipient": { "id": to }, "message": { "text": part } });
            let sent = self.send(self.http.post(&url).json(&body)).await?;
            ids.extend(sent["message_id"].as_str().map(String::from));
        }
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_shared_reel_from_a_webhook() {
        let event = json!({ "object": "instagram", "entry": [{ "messaging": [
            { "sender": { "id": "7" }, "message": { "mid": "m1", "attachments": [
                { "type": "ig_reel", "payload": { "reel_video_id": "1", "title": "Lamp", "url": "https://lookaside.fbsbx.com/x" } }
            ] } },
            { "sender": { "id": "9" }, "message": { "mid": "m2", "text": "echo", "is_echo": true } },
            { "sender": { "id": "7" }, "read": { "mid": "m1" } }
        ] }] });
        let found = from_webhook(&event);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].media,
            [Source::Direct("https://lookaside.fbsbx.com/x".into())]
        );
    }

    #[test]
    fn a_post_that_arrives_twice_counts_once() {
        let url = "https://lookaside.fbsbx.com/x";
        let event = json!({ "entry": [{ "messaging": [{ "sender": { "id": "7" }, "message": { "mid": "m",
            "attachments": [
                { "type": "share", "payload": { "url": url } },
                { "type": "ig_post", "payload": { "url": url } }
            ] } }] }] });
        assert_eq!(from_webhook(&event)[0].media.len(), 1);
    }

    #[test]
    fn reads_messages_from_the_api_but_not_our_own() {
        let message = json!({
            "id": "m1", "created_time": "2026-12-22T10:00:00+0000",
            "from": { "id": "7", "username": "kim" }, "message": "",
            "shares": { "data": [{ "link": "https://www.instagram.com/reel/ABC/" }] },
            "attachments": { "data": [{ "video_data": { "url": "https://cdn.example/v.mp4" } }] }
        });
        let incoming = from_api(&message, "1").unwrap();
        assert_eq!(
            incoming.media,
            [
                Source::Link("https://www.instagram.com/reel/ABC/".into()),
                Source::Direct("https://cdn.example/v.mp4".into())
            ]
        );
        assert!(from_api(&message, "7").is_none());
        assert!(created(&message).is_some());
    }

    #[test]
    fn only_signed_webhooks_are_accepted() {
        let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
        mac.update(b"body");
        let header = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
        assert!(signature_is_valid("secret", &header, b"body"));
        assert!(!signature_is_valid("secret", &header, b"other"));
        assert!(!signature_is_valid("", &header, b"body"));
        assert!(!signature_is_valid("secret", "", b"body"));
    }
}

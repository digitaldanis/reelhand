//! Telegram bot, using long polling: no public address needed.
//!
//! The bot token is part of every URL, so no error may ever show one.

use super::{Channel, split_message, utf16_len};
use crate::{
    model::{ChannelKind, Incoming, Peer, Source},
    watch,
};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::mpsc;

const TEXT_LIMIT: usize = 4096;
/// Hard limit of the Bot API for downloads.
const MAX_DOWNLOAD: u64 = 20 * 1024 * 1024;

pub struct Telegram {
    http: reqwest::Client,
    token: String,
}

#[derive(Deserialize)]
struct Response<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
    error_code: Option<i64>,
    parameters: Option<Parameters>,
}
#[derive(Deserialize)]
struct Parameters {
    retry_after: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Update {
    update_id: i64,
    message: Option<Message>,
}
#[derive(Debug, Deserialize)]
struct Message {
    message_id: i64,
    from: Option<User>,
    chat: Chat,
    text: Option<String>,
    caption: Option<String>,
    video: Option<File>,
    animation: Option<File>,
    video_note: Option<File>,
    document: Option<File>,
    #[serde(default)]
    photo: Vec<File>,
    reply_to_message: Option<Box<Message>>,
}
#[derive(Debug, Deserialize)]
struct User {
    id: i64,
    first_name: String,
}
#[derive(Debug, Deserialize)]
struct Chat {
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Debug, Deserialize)]
struct File {
    file_id: String,
    mime_type: Option<String>,
}

/// Telegram said no, and trying again will not change that.
#[derive(Debug)]
struct Rejected(String);
impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Telegram: {}", self.0)
    }
}
impl std::error::Error for Rejected {}

impl Telegram {
    pub fn new(http: reqwest::Client, token: String) -> Self {
        Self { http, token }
    }

    async fn request<T: DeserializeOwned>(&self, builder: reqwest::RequestBuilder) -> Result<T> {
        let response: Response<T> = builder
            .send()
            .await
            .map_err(|e| e.without_url())?
            .json()
            .await
            .map_err(|e| e.without_url())?;
        if let Some(seconds) = response.parameters.and_then(|p| p.retry_after) {
            tokio::time::sleep(Duration::from_secs(seconds.min(60))).await;
        }
        match response.result {
            Some(result) if response.ok => Ok(result),
            _ => {
                let text = response
                    .description
                    .unwrap_or_else(|| "unknown error".into());
                match response.error_code {
                    Some(401 | 404) => bail!(Rejected(text)),
                    _ => bail!("Telegram: {text}"),
                }
            }
        }
    }

    async fn call<T: DeserializeOwned>(&self, method: &str, body: Value) -> Result<T> {
        let url = format!("https://api.telegram.org/bot{}/{method}", self.token);
        // Longer than the long poll, which waits for 50 seconds.
        let builder = self
            .http
            .post(url)
            .json(&body)
            .timeout(Duration::from_secs(70));
        self.request(builder).await
    }

    /// Checks the token and returns the bot's user name.
    pub async fn check(&self) -> Result<String> {
        let me: Value = self.call("getMe", json!({})).await?;
        Ok(me["username"].as_str().unwrap_or_default().into())
    }
}

fn convert(message: Message) -> Option<Incoming> {
    // In groups everybody could drive the agent of the one person we know.
    if message.chat.kind != "private" {
        return None;
    }
    let from = message.from?;
    let mut media: Vec<Source> = [message.video, message.animation, message.video_note]
        .into_iter()
        .flatten()
        .map(|f| Source::ChannelFile(f.file_id))
        .collect();
    if let Some(document) = message.document.filter(|d| {
        let mime = d.mime_type.as_deref().unwrap_or("");
        mime.starts_with("video/") || mime.starts_with("image/")
    }) {
        // An animation is also listed as a document.
        if media.is_empty() {
            media.push(Source::ChannelFile(document.file_id));
        }
    }
    // The same photo in several sizes, the largest comes last.
    if let Some(photo) = message.photo.into_iter().next_back() {
        media.push(Source::ChannelFile(photo.file_id));
    }
    Some(Incoming {
        peer: Peer {
            channel: ChannelKind::Telegram,
            id: from.id.to_string(),
        },
        name: from.first_name,
        message_id: message.message_id.to_string(),
        text: message.text.or(message.caption).unwrap_or_default(),
        media,
        reply_to: message.reply_to_message.map(|m| m.message_id.to_string()),
    })
}

#[async_trait]
impl Channel for Telegram {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Telegram
    }

    async fn listen(self: Arc<Self>, tx: mpsc::Sender<Incoming>) -> Result<()> {
        let mut offset = 0;
        let mut pause = 1;
        loop {
            let body = json!({ "offset": offset, "timeout": 50, "allowed_updates": ["message"] });
            match self.call::<Vec<Update>>("getUpdates", body).await {
                Ok(updates) => {
                    pause = 1;
                    for update in updates {
                        offset = update.update_id + 1;
                        if let Some(incoming) = update.message.and_then(convert)
                            && tx.send(incoming).await.is_err()
                        {
                            return Ok(());
                        }
                    }
                }
                Err(error) if error.is::<Rejected>() => return Err(error),
                Err(error) => {
                    tracing::warn!("{error:#}; next try in {pause} s");
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                    pause = (pause * 2).min(60);
                }
            }
        }
    }

    async fn send_text(&self, to: &str, text: &str) -> Result<Vec<String>> {
        let mut ids = vec![];
        for part in split_message(text, TEXT_LIMIT, utf16_len) {
            let sent: Value = self
                .call(
                    "sendMessage",
                    json!({
                        "chat_id": to,
                        "text": part,
                        "link_preview_options": { "is_disabled": true },
                    }),
                )
                .await?;
            ids.extend(sent["message_id"].as_i64().map(|id| id.to_string()));
        }
        Ok(ids)
    }

    async fn send_file(&self, to: &str, file: &Path) -> Result<()> {
        let extension = file
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let (method, field) = match extension.as_str() {
            "jpg" | "jpeg" | "png" => ("sendPhoto", "photo"),
            "mp4" => ("sendVideo", "video"),
            _ => ("sendDocument", "document"),
        };
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let data = tokio::fs::read(file).await?;
        let form = Form::new()
            .text("chat_id", to.to_string())
            .part(field, Part::bytes(data).file_name(name));
        let url = format!("https://api.telegram.org/bot{}/{method}", self.token);
        let builder = self
            .http
            .post(url)
            .multipart(form)
            .timeout(Duration::from_secs(300));
        self.request::<Value>(builder).await?;
        Ok(())
    }

    fn can_send_files(&self) -> bool {
        true
    }

    async fn typing(&self, to: &str) {
        let body = json!({ "chat_id": to, "action": "typing" });
        let _ = self.call::<Value>("sendChatAction", body).await;
    }

    async fn fetch(&self, handle: &str, file: &Path, max_bytes: u64) -> Result<()> {
        let info: Value = self.call("getFile", json!({ "file_id": handle })).await?;
        let path = info["file_path"].as_str().context("Telegram: no file")?;
        let url = format!("https://api.telegram.org/file/bot{}/{path}", self.token);
        watch::download(&self.http, &url, file, max_bytes.min(MAX_DOWNLOAD)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(extra: Value, kind: &str) -> Option<Incoming> {
        let mut m = json!({
            "message_id": 5,
            "from": { "id": 42, "first_name": "Kim", "is_bot": false },
            "chat": { "id": 42, "type": kind },
            "date": 0
        });
        m.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        convert(serde_json::from_value(m).unwrap())
    }

    #[test]
    fn understands_text_replies_and_captions() {
        let reply = json!({ "message_id": 3, "chat": { "id": 42, "type": "private" }, "date": 0 });
        let m = message(
            json!({ "text": "hi", "reply_to_message": reply }),
            "private",
        )
        .unwrap();
        assert_eq!((m.text.as_str(), m.reply_to.as_deref()), ("hi", Some("3")));
        let m = message(
            json!({ "caption": "build", "video": { "file_id": "v" } }),
            "private",
        )
        .unwrap();
        assert_eq!((m.text.as_str(), m.media.len()), ("build", 1));
    }

    #[test]
    fn takes_the_largest_photo_and_each_animation_once() {
        let m = message(
            json!({ "photo": [{ "file_id": "s" }, { "file_id": "l" }] }),
            "private",
        )
        .unwrap();
        assert_eq!(m.media, [Source::ChannelFile("l".into())]);
        let gif = json!({ "file_id": "g", "mime_type": "video/mp4" });
        let m = message(json!({ "animation": gif, "document": gif }), "private").unwrap();
        assert_eq!(m.media.len(), 1);
    }

    #[test]
    fn groups_are_ignored() {
        assert!(message(json!({ "text": "hi" }), "group").is_none());
    }

    #[tokio::test]
    async fn network_errors_do_not_contain_the_token() {
        let http = reqwest::Client::builder()
            .resolve("api.telegram.org", "127.0.0.1:9".parse().unwrap())
            .build()
            .unwrap();
        let bot = Telegram::new(http, "do-not-print".into());
        let error = bot.check().await.unwrap_err();
        assert!(!format!("{error:#} {error:?}").contains("do-not-print"));
    }
}

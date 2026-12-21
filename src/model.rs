//! Types shared by the channels, the watcher and the engine.

use serde::{Deserialize, Serialize};
use std::{fmt, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelKind {
    Telegram,
    Instagram,
    Local,
}

impl fmt::Display for ChannelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Telegram => "telegram",
            Self::Instagram => "instagram",
            Self::Local => "local",
        })
    }
}

/// Somebody who talks to us through a channel.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Peer {
    pub channel: ChannelKind,
    pub id: String,
}

impl Peer {
    pub fn key(&self) -> String {
        format!("{}:{}", self.channel, self.id)
    }
}

/// Where a video (or picture) can be fetched from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A public page such as `instagram.com/reel/…`, resolved by yt-dlp.
    Link(String),
    /// A direct media URL handed to us by the platform itself.
    Direct(String),
    /// An opaque handle only the channel can resolve. Used when the real URL
    /// contains a credential, so it never reaches logs or disk.
    ChannelFile(String),
    /// A file on this machine (`reelhand try ./clip.mp4`).
    File(PathBuf),
}

impl Source {
    /// Something safe to show and store.
    pub fn label(&self) -> String {
        match self {
            Self::Link(url) => url.clone(),
            Self::Direct(_) => "shared media".into(),
            Self::ChannelFile(_) => "uploaded file".into(),
            Self::File(path) => path.display().to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Incoming {
    pub peer: Peer,
    pub name: String,
    pub message_id: String,
    pub text: String,
    pub media: Vec<Source>,
    pub reply_to: Option<String>,
}

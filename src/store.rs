//! Everything Reelhand has to remember, in one small JSON file.

use crate::{config, model::Peer};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Mutex,
};

const REMEMBERED_MESSAGES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoStatus {
    /// Being downloaded, or waiting for somebody to say what to do with it.
    Pending,
    /// Belongs to a chat.
    Used,
    /// Somebody moved on to something newer. A reply still brings it back.
    Aside,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Video {
    pub id: u64,
    pub owner: Peer,
    pub label: String,
    pub received: DateTime<Utc>,
    pub status: VideoStatus,
    pub dir: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatStatus {
    Working,
    Idle,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    pub id: u64,
    pub owner: Peer,
    pub title: String,
    pub agent: String,
    /// The agent's own session id, once it has one.
    pub session: Option<String>,
    pub workspace: PathBuf,
    pub videos: Vec<u64>,
    pub status: ChatStatus,
    pub updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct User {
    pub name: String,
    pub active_chat: Option<u64>,
    /// Overrides the default agent.
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Chat(u64),
    Video(u64),
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub users: BTreeMap<String, User>,
    pub videos: BTreeMap<u64, Video>,
    pub chats: BTreeMap<u64, Chat>,
    pub last_video: u64,
    pub last_chat: u64,
    /// Messages already handled, so nothing runs twice.
    pub seen: VecDeque<String>,
    /// Which message belongs to which chat, for replies.
    pub targets: VecDeque<(String, Target)>,
    pub instagram_since: Option<DateTime<Utc>>,
    pub instagram_refreshed: Option<DateTime<Utc>>,
}

pub struct Store {
    path: PathBuf,
    state: Mutex<State>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<Self> {
        let state = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data)
                .with_context(|| format!("{} is damaged", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        Ok(Self {
            path,
            state: Mutex::new(state),
        })
    }

    /// For messages that did not come with an id.
    pub fn new_id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    pub fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        f(&self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Changes the state and saves it before anybody else can see it.
    pub fn update<T>(&self, f: impl FnOnce(&mut State) -> T) -> Result<T> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let result = f(&mut state);
        config::write_private(&self.path, &serde_json::to_vec_pretty(&*state)?)?;
        Ok(result)
    }

    /// True the first time a message shows up.
    pub fn first_time(&self, key: &str) -> Result<bool> {
        if self.read(|s| s.seen.iter().any(|k| k == key)) {
            return Ok(false);
        }
        self.update(|s| {
            s.seen.push_back(key.into());
            while s.seen.len() > REMEMBERED_MESSAGES {
                s.seen.pop_front();
            }
        })?;
        Ok(true)
    }

    pub fn remember_target(&self, keys: Vec<String>, target: Target) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        self.update(|s| {
            s.targets.extend(keys.into_iter().map(|k| (k, target)));
            while s.targets.len() > REMEMBERED_MESSAGES {
                s.targets.pop_front();
            }
        })
    }

    pub fn target(&self, key: &str) -> Option<Target> {
        self.read(|s| {
            s.targets
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, t)| *t)
        })
    }
}

impl State {
    /// Videos waiting for an instruction. Only the most recent bundle counts:
    /// a reel from last week should not sneak into today's request.
    pub fn pending_videos(&self, owner: &Peer, bundle_minutes: i64) -> Vec<u64> {
        let mut pending: Vec<_> = self
            .videos
            .values()
            .filter(|v| v.owner == *owner && v.status == VideoStatus::Pending)
            .collect();
        pending.sort_by_key(|v| v.received);
        let Some(newest) = pending.last().map(|v| v.received) else {
            return vec![];
        };
        pending
            .into_iter()
            .filter(|v| (newest - v.received).num_minutes() <= bundle_minutes)
            .map(|v| v.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ChannelKind;
    use chrono::Duration;

    fn peer(id: &str) -> Peer {
        Peer {
            channel: ChannelKind::Local,
            id: id.into(),
        }
    }

    fn video(id: u64, owner: &str, age_minutes: i64, status: VideoStatus) -> (u64, Video) {
        let video = Video {
            id,
            owner: peer(owner),
            label: String::new(),
            received: Utc::now() - Duration::minutes(age_minutes),
            status,
            dir: PathBuf::new(),
        };
        (id, video)
    }

    #[test]
    fn only_the_latest_bundle_of_the_same_person_is_pending() {
        let state = State {
            videos: BTreeMap::from([
                video(1, "me", 600, VideoStatus::Pending),
                video(2, "me", 105, VideoStatus::Pending),
                video(3, "me", 100, VideoStatus::Pending),
                video(4, "me", 99, VideoStatus::Used),
                video(5, "you", 1, VideoStatus::Pending),
            ]),
            ..Default::default()
        };
        assert_eq!(state.pending_videos(&peer("me"), 30), vec![2, 3]);
        assert!(state.pending_videos(&peer("nobody"), 30).is_empty());
    }

    #[test]
    fn state_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let store = Store::open(path.clone()).unwrap();
        assert!(store.first_time("a").unwrap());
        store
            .remember_target(vec!["m1".into()], Target::Chat(7))
            .unwrap();
        let store = Store::open(path).unwrap();
        assert!(!store.first_time("a").unwrap());
        assert_eq!(store.target("m1"), Some(Target::Chat(7)));
    }

    #[test]
    fn a_damaged_file_is_not_silently_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, "{").unwrap();
        assert!(Store::open(path).is_err());
    }
}

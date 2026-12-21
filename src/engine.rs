//! Decides what happens with a message.
//!
//! * video, no message  → watch it, describe it, keep it ready
//! * video and message  → new chat
//! * message only       → goes to waiting videos, otherwise to the current chat

use crate::{
    agents::{self, Turn},
    channels::Channel,
    config::{Access, Config, Paths, Secrets},
    model::{ChannelKind, Incoming, Peer, Source},
    pairing,
    proc::Interrupted,
    prompt,
    store::{Chat, ChatStatus, Store, Target, User, Video, VideoStatus},
    text::Lang,
    watch::{self, links},
};
use anyhow::{Context, Result, bail, ensure};
use chrono::Utc;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};
use tokio::sync::{Mutex as AsyncMutex, Semaphore, watch as signal};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

const MAX_OUTBOX_FILES: usize = 8;
const MAX_OUTBOX_BYTES: u64 = 45 * 1024 * 1024;

/// `None` while a video is being prepared.
type Prepared = Option<Result<(), String>>;

#[derive(Clone, Default)]
struct Running {
    /// One turn at a time per chat, in the order they were sent.
    turn: Arc<AsyncMutex<()>>,
    cancel: CancellationToken,
}

pub struct Engine {
    config: Config,
    secrets: Secrets,
    paths: Paths,
    store: Arc<Store>,
    http: reqwest::Client,
    lang: Lang,
    channels: HashMap<ChannelKind, Arc<dyn Channel>>,
    slots: Semaphore,
    preparing: Mutex<HashMap<u64, signal::Receiver<Prepared>>>,
    running: Mutex<HashMap<u64, Running>>,
    pub tasks: TaskTracker,
}

impl Engine {
    pub fn new(
        config: Config,
        secrets: Secrets,
        paths: Paths,
        store: Arc<Store>,
        http: reqwest::Client,
        channels: Vec<Arc<dyn Channel>>,
    ) -> Result<Arc<Self>> {
        // Whatever was going on when we were stopped is not going on any more.
        store.update(|s| {
            for chat in s.chats.values_mut() {
                if chat.status == ChatStatus::Working {
                    chat.status = ChatStatus::Stopped;
                }
            }
            for video in s.videos.values_mut() {
                if video.status == VideoStatus::Pending && !video.dir.join(watch::MANIFEST).exists()
                {
                    video.status = VideoStatus::Failed;
                }
            }
        })?;
        Ok(Arc::new(Self {
            lang: Lang::parse(&config.language),
            slots: Semaphore::new(config.max_parallel.max(1)),
            channels: channels.into_iter().map(|c| (c.kind(), c)).collect(),
            preparing: Default::default(),
            running: Default::default(),
            tasks: TaskTracker::new(),
            config,
            secrets,
            paths,
            store,
            http,
        }))
    }

    /// Handles one message. Slow work continues in the background.
    pub async fn handle(self: &Arc<Self>, incoming: Incoming) {
        let peer = incoming.peer.clone();
        if let Err(error) = self.process(incoming).await {
            tracing::error!("{error:#}");
            self.say(&peer, &format!("⚠️ {error:#}"), None).await;
        }
    }

    async fn process(self: &Arc<Self>, incoming: Incoming) -> Result<()> {
        let message_key = format!("{}:{}", incoming.peer.key(), incoming.message_id);
        if !self.store.first_time(&message_key)? {
            return Ok(());
        }
        let peer = incoming.peer;
        if !self.store.read(|s| s.users.contains_key(&peer.key())) {
            return self.greet(&peer, &incoming.name, &incoming.text).await;
        }
        let text = incoming.text.trim();
        if incoming.media.is_empty() && text.starts_with('/') {
            return self.command(&peer, text).await;
        }

        let (found, note) = links::split(text, &self.config.watch.extra_hosts);
        let mut sources = incoming.media;
        for source in found.into_iter().map(Source::Link) {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        let mut videos = vec![];
        for source in sources {
            videos.push(self.add_video(&peer, source)?);
        }
        if let Some(video) = videos.last() {
            self.store
                .remember_target(vec![message_key], Target::Video(*video))?;
        }

        if note.is_empty() {
            if !videos.is_empty() {
                let ids = self.say(&peer, &self.lang.watching(), None).await;
                self.store
                    .remember_target(ids, Target::Video(videos[videos.len() - 1]))?;
            }
            for video in videos {
                self.tasks.spawn(self.clone().describe(peer.clone(), video));
            }
            return Ok(());
        }

        let reply_to = incoming
            .reply_to
            .and_then(|id| self.store.target(&format!("{}:{id}", peer.key())));
        let chat = match reply_to {
            Some(Target::Chat(chat)) => Some(chat),
            Some(Target::Video(video)) => {
                let used = self.store.read(|s| {
                    s.chats
                        .values()
                        .rev()
                        .find(|c| c.videos.contains(&video))
                        .map(|c| c.id)
                });
                if used.is_none() && !videos.contains(&video) {
                    videos.insert(0, video);
                }
                used
            }
            None => {
                let pending = self
                    .store
                    .read(|s| s.pending_videos(&peer, self.config.watch.bundle_minutes));
                if !videos.is_empty() {
                    // It is about the video it came with, not about older ones.
                    None
                } else if pending.is_empty() {
                    self.active_chat(&peer)
                } else {
                    videos = pending;
                    None
                }
            }
        };
        match chat {
            Some(chat) => self.continue_chat(&peer, chat, note, videos),
            None => self.open_chat(&peer, note, videos).await,
        }
    }

    async fn greet(&self, peer: &Peer, name: &str, text: &str) -> Result<()> {
        if !pairing::redeem(&self.paths, text)? {
            // No answer: strangers do not need to know what this is.
            tracing::info!("ignored a message from an unknown {} account", peer.channel);
            return Ok(());
        }
        self.add_user(peer, name)?;
        tracing::info!("paired a new {} account", peer.channel);
        self.say(peer, &self.lang.paired(name), None).await;
        Ok(())
    }

    pub fn add_user(&self, peer: &Peer, name: &str) -> Result<()> {
        self.store.update(|s| {
            s.users.entry(peer.key()).or_insert_with(|| User {
                name: name.into(),
                ..Default::default()
            });
        })
    }

    async fn command(self: &Arc<Self>, peer: &Peer, text: &str) -> Result<()> {
        let (command, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let rest = rest.trim();
        let number = |text: &str| text.trim_start_matches('#').parse::<u64>().ok();
        let own_chat = |id: u64| {
            self.store
                .read(|s| s.chats.get(&id).filter(|c| c.owner == *peer).cloned())
        };
        let answer = match command.to_lowercase().as_str() {
            "/chats" => self.list_chats(peer),
            "/new" if !rest.is_empty() => {
                return self.open_chat(peer, rest.into(), vec![]).await;
            }
            "/use" => {
                let (id, message) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match number(id).and_then(own_chat) {
                    None => self.lang.no_such_chat(),
                    Some(chat) => {
                        self.activate(peer, chat.id)?;
                        if !message.trim().is_empty() {
                            return self.continue_chat(
                                peer,
                                chat.id,
                                message.trim().into(),
                                vec![],
                            );
                        }
                        self.lang.switched(chat.id, &chat.title)
                    }
                }
            }
            "/agent" => {
                let name = agents::canonical(rest);
                if !rest.is_empty() && agents::by_name(&name, &self.config).is_ok() {
                    self.store.update(|s| {
                        if let Some(user) = s.users.get_mut(&peer.key()) {
                            user.agent = Some(name.clone());
                        }
                    })?;
                    self.lang.agent_set(&name)
                } else {
                    let mut known: Vec<&str> = agents::BUILT_IN.into();
                    known.extend(
                        self.config
                            .agents
                            .iter()
                            .filter(|(n, a)| {
                                a.bin.is_some() && !agents::BUILT_IN.contains(&n.as_str())
                            })
                            .map(|(n, _)| n.as_str()),
                    );
                    self.lang.agent_unknown(&known.join(", "))
                }
            }
            "/skip" => {
                let count = self.store.update(|s| {
                    let mut count = 0;
                    for video in s.videos.values_mut() {
                        if video.owner == *peer && video.status == VideoStatus::Pending {
                            video.status = VideoStatus::Used;
                            count += 1;
                        }
                    }
                    count
                })?;
                self.lang.skipped(count)
            }
            "/status" => self.store.read(|s| {
                let working = s
                    .chats
                    .values()
                    .filter(|c| c.owner == *peer && c.status == ChatStatus::Working)
                    .count();
                let waiting = s.pending_videos(peer, i64::MAX).len();
                self.lang.status(working, waiting)
            }),
            "/stop" => {
                let id = if rest.is_empty() {
                    self.active_chat(peer)
                } else {
                    number(rest)
                };
                let working = id
                    .and_then(own_chat)
                    .filter(|c| c.status == ChatStatus::Working);
                match working {
                    // The turn itself reports that it was stopped.
                    Some(chat) => {
                        self.stop(chat.id);
                        return Ok(());
                    }
                    None => self.lang.nothing_to_stop(),
                }
            }
            _ => self.lang.help(),
        };
        self.say(peer, &answer, None).await;
        Ok(())
    }

    fn list_chats(&self, peer: &Peer) -> String {
        let active = self.active_chat(peer);
        let lines: Vec<_> = self.store.read(|s| {
            s.chats
                .values()
                .rev()
                .filter(|c| c.owner == *peer)
                .take(20)
                .map(|c| {
                    let icon = match c.status {
                        ChatStatus::Working => "🛠",
                        ChatStatus::Idle => "✅",
                        ChatStatus::Failed => "⚠️",
                        ChatStatus::Stopped => "⏹",
                    };
                    let here = if active == Some(c.id) { " 👈" } else { "" };
                    format!("{icon} #{} {} ({}){here}", c.id, c.title, c.agent)
                })
                .collect()
        });
        if lines.is_empty() {
            self.lang.no_chats()
        } else {
            lines.join("\n")
        }
    }

    fn active_chat(&self, peer: &Peer) -> Option<u64> {
        self.store
            .read(|s| s.users.get(&peer.key()).and_then(|u| u.active_chat))
    }

    fn activate(&self, peer: &Peer, chat: u64) -> Result<()> {
        self.store.update(|s| {
            if let Some(user) = s.users.get_mut(&peer.key()) {
                user.active_chat = Some(chat);
            }
        })
    }

    /// Stops the current turn of a chat and everything queued behind it.
    fn stop(&self, chat: u64) {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = running.get_mut(&chat) {
            entry.cancel.cancel();
            entry.cancel = CancellationToken::new();
        }
    }

    pub fn stop_all(&self) {
        let running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        running.values().for_each(|r| r.cancel.cancel());
    }

    // ── videos ──────────────────────────────────────────────────────────

    fn add_video(self: &Arc<Self>, peer: &Peer, source: Source) -> Result<u64> {
        let id = self.store.update(|s| {
            s.last_video += 1;
            let id = s.last_video;
            let video = Video {
                id,
                owner: peer.clone(),
                label: source.label(),
                received: Utc::now(),
                status: VideoStatus::Pending,
                dir: self.paths.videos().join(format!("v{id}")),
            };
            s.videos.insert(id, video);
            id
        })?;
        let (done, receiver) = signal::channel(None);
        self.preparing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, receiver);
        let (engine, peer) = (self.clone(), peer.clone());
        self.tasks.spawn(async move {
            let dir = engine.paths.videos().join(format!("v{id}"));
            let channel = engine.channels.get(&peer.channel).map(|c| c.as_ref());
            let result = watch::prepare(
                &source,
                &dir,
                &engine.config,
                &engine.secrets,
                &engine.http,
                channel,
            )
            .await;
            if let Err(error) = &result {
                tracing::warn!("video {id}: {error:#}");
                let _ = fs::remove_dir_all(&dir);
                let _ = engine.store.update(|s| {
                    if let Some(video) = s.videos.get_mut(&id) {
                        video.status = VideoStatus::Failed;
                    }
                });
            }
            let _ = done.send(Some(result.map_err(|e| format!("{e:#}"))));
            engine
                .preparing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        });
        Ok(id)
    }

    async fn video_ready(&self, id: u64) -> Result<PathBuf> {
        let receiver = self
            .preparing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .cloned();
        if let Some(mut receiver) = receiver {
            let result = receiver
                .wait_for(Option::is_some)
                .await
                .context("the download was interrupted")?
                .clone();
            if let Some(Err(error)) = result {
                bail!(error);
            }
        }
        let dir = self
            .store
            .read(|s| s.videos.get(&id).map(|v| v.dir.clone()));
        dir.filter(|d| d.join(watch::MANIFEST).exists())
            .context("the video is not available any more")
    }

    fn still_waiting(&self, video: u64) -> bool {
        self.store.read(|s| {
            s.videos
                .get(&video)
                .is_some_and(|v| matches!(v.status, VideoStatus::Pending | VideoStatus::Aside))
        })
    }

    /// Tells what is in a video, unless a message arrives first.
    async fn describe(self: Arc<Self>, peer: Peer, video: u64) {
        let grace = tokio::time::sleep(Duration::from_secs(self.config.watch.grace_seconds));
        let (ready, ()) = tokio::join!(self.video_ready(video), grace);
        let dir = match ready {
            Ok(dir) => dir,
            Err(error) => {
                // If it went into a chat, the chat reports the problem.
                let claimed = self
                    .store
                    .read(|s| s.chats.values().any(|c| c.videos.contains(&video)));
                if !claimed {
                    self.say(&peer, &self.lang.video_failed(&format!("{error:#}")), None)
                        .await;
                }
                return;
            }
        };
        if !self.still_waiting(video) {
            return;
        }
        let answer = if self.config.watch.summary {
            let Ok(_slot) = self.slots.acquire().await else {
                return;
            };
            if !self.still_waiting(video) {
                return;
            }
            let _typing = self.typing(&peer);
            let images = watch::overview_images(&dir);
            let turn = Turn {
                prompt: &prompt::summary(&self.config.language),
                workspace: &dir,
                session: None,
                title: "Reelhand: watching",
                access: Access::Read,
                images: &images,
            };
            let agent = self.agent_for(&peer);
            match agents::run(&agent, &self.config, &turn, &CancellationToken::new()).await {
                Ok(reply) => {
                    let _ = fs::write(dir.join(watch::SUMMARY), &reply.text);
                    self.lang.watched(reply.text.trim())
                }
                Err(error) => format!("{}\n({error:#})", self.lang.ready()),
            }
        } else {
            self.lang.ready()
        };
        if self.still_waiting(video) {
            self.say(&peer, &answer, Some(Target::Video(video))).await;
        }
    }

    // ── chats ───────────────────────────────────────────────────────────

    fn agent_for(&self, peer: &Peer) -> String {
        self.store
            .read(|s| s.users.get(&peer.key()).and_then(|u| u.agent.clone()))
            .filter(|name| agents::by_name(name, &self.config).is_ok())
            .unwrap_or_else(|| agents::canonical(&self.config.agent))
    }

    async fn open_chat(
        self: &Arc<Self>,
        peer: &Peer,
        note: String,
        videos: Vec<u64>,
    ) -> Result<()> {
        let agent = self.agent_for(peer);
        let title = title(&note);
        let id = self.store.update(|s| {
            s.last_chat += 1;
            s.last_chat
        })?;
        let workspace = create_workspace(&self.config.workspace_dir(), id, &title)?;
        self.store.update(|s| {
            for video in s.videos.values_mut().filter(|v| v.owner == *peer) {
                if videos.contains(&video.id) && video.status != VideoStatus::Failed {
                    video.status = VideoStatus::Used;
                } else if video.status == VideoStatus::Pending {
                    // Otherwise the next message would go to this one.
                    video.status = VideoStatus::Aside;
                }
            }
            s.chats.insert(
                id,
                Chat {
                    id,
                    owner: peer.clone(),
                    title: title.clone(),
                    agent: agent.clone(),
                    session: None,
                    workspace,
                    videos: videos.clone(),
                    status: ChatStatus::Working,
                    updated: Utc::now(),
                },
            );
        })?;
        self.activate(peer, id)?;
        self.say(
            peer,
            &self.lang.chat_opened(id, &title, &agent),
            Some(Target::Chat(id)),
        )
        .await;
        self.queue_turn(peer, id, note, videos);
        Ok(())
    }

    fn continue_chat(
        self: &Arc<Self>,
        peer: &Peer,
        chat: u64,
        note: String,
        videos: Vec<u64>,
    ) -> Result<()> {
        self.store.update(|s| {
            for video in &videos {
                if let Some(video) = s.videos.get_mut(video)
                    && video.status != VideoStatus::Failed
                {
                    video.status = VideoStatus::Used;
                }
            }
            if let Some(chat) = s.chats.get_mut(&chat) {
                chat.videos.extend(&videos);
                chat.status = ChatStatus::Working;
            }
        })?;
        self.activate(peer, chat)?;
        self.queue_turn(peer, chat, note, videos);
        Ok(())
    }

    fn queue_turn(self: &Arc<Self>, peer: &Peer, chat: u64, note: String, videos: Vec<u64>) {
        let running = self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(chat)
            .or_default()
            .clone();
        let (engine, peer) = (self.clone(), peer.clone());
        // Queue up before spawning, so messages keep their order.
        let turn = running.turn.clone().lock_owned();
        let mut turn = Box::pin(turn);
        let early = futures_util::FutureExt::now_or_never(turn.as_mut());
        self.tasks.spawn(async move {
            let _guard = match early {
                Some(guard) => guard,
                None => turn.await,
            };
            let result = tokio::select! {
                result = engine.turn(&peer, chat, &note, &videos, &running.cancel) => result,
                // Covers waiting for a download or a free slot. A running agent
                // is taken down when the other branch is dropped.
                _ = running.cancel.cancelled() => Err(Interrupted::Stopped.into()),
            };
            engine.finish_turn(&peer, chat, result).await;
        });
    }

    async fn turn(
        &self,
        peer: &Peer,
        id: u64,
        note: &str,
        videos: &[u64],
        cancel: &CancellationToken,
    ) -> Result<()> {
        let chat = self
            .store
            .read(|s| s.chats.get(&id).cloned())
            .context("this chat is gone")?;
        let _typing = self.typing(peer);
        let mut images = vec![];
        let mut available = vec![];
        // Without a session the agent does not know about earlier videos.
        let wanted = if chat.session.is_none() {
            &chat.videos
        } else {
            videos
        };
        for video in wanted {
            let dir = match self.video_ready(*video).await {
                Ok(dir) => dir,
                // Already reported when it was sent.
                Err(_) if !videos.contains(video) => continue,
                Err(e) => bail!(self.lang.video_failed(&format!("{e:#}"))),
            };
            let target = chat.workspace.join(prompt::video_dir(*video));
            watch::copy_into(&dir, &target)?;
            images.extend(watch::overview_images(&target));
            available.push(*video);
        }
        let _slot = self.slots.acquire().await?;
        self.store.update(|s| {
            if let Some(chat) = s.chats.get_mut(&id) {
                chat.status = ChatStatus::Working;
            }
        })?;
        let started = SystemTime::now();
        let text = match chat.session {
            None => prompt::first_turn(note, &available),
            Some(_) => prompt::later_turn(note, videos),
        };
        let turn = Turn {
            prompt: &text,
            workspace: &chat.workspace,
            session: chat.session.as_deref(),
            title: &chat.title,
            access: self.config.agent(&chat.agent).access,
            images: &images,
        };
        let reply = agents::run(&chat.agent, &self.config, &turn, cancel).await?;
        self.store.update(|s| {
            if let Some(chat) = s.chats.get_mut(&id) {
                chat.session = reply.session.clone().or(chat.session.take());
            }
        })?;
        let text = format!("#{id} · {}\n\n{}", chat.title, reply.text.trim());
        self.say(peer, &text, Some(Target::Chat(id))).await;
        self.send_outbox(peer, &chat.workspace.join("outbox"), started)
            .await;
        Ok(())
    }

    async fn finish_turn(&self, peer: &Peer, id: u64, result: Result<()>) {
        let status = match &result {
            Ok(()) => ChatStatus::Idle,
            Err(e) if e.is::<Interrupted>() => ChatStatus::Stopped,
            Err(_) => ChatStatus::Failed,
        };
        let saved = self.store.update(|s| {
            if let Some(chat) = s.chats.get_mut(&id) {
                chat.status = status;
                chat.updated = Utc::now();
            }
        });
        if let Err(error) = saved {
            tracing::error!("{error:#}");
        }
        if let Err(error) = result {
            let text = match error.downcast_ref::<Interrupted>() {
                Some(Interrupted::Stopped) => self.lang.stopped(id),
                Some(Interrupted::TimedOut) => {
                    self.lang.timed_out(id, self.config.turn_timeout_minutes)
                }
                None => {
                    tracing::warn!("chat {id}: {error:#}");
                    self.lang.failed(id, &format!("{error:#}"))
                }
            };
            self.say(peer, &text, Some(Target::Chat(id))).await;
        }
    }

    async fn send_outbox(&self, peer: &Peer, outbox: &Path, since: SystemTime) {
        let files = outbox_files(outbox, since);
        let Some(channel) = self.channels.get(&peer.channel) else {
            return;
        };
        let mut left = vec![];
        for file in files {
            if channel.can_send_files() {
                match channel.send_file(&peer.id, &file).await {
                    Ok(()) => continue,
                    Err(error) => tracing::warn!("{}: {error:#}", file.display()),
                }
            }
            left.push(file.display().to_string());
        }
        if !left.is_empty() {
            self.say(peer, &self.lang.files_on_disk(&left.join("\n")), None)
                .await;
        }
    }

    // ── talking ─────────────────────────────────────────────────────────

    /// Sends a message and returns the keys under which replies to it arrive.
    async fn say(&self, peer: &Peer, text: &str, about: Option<Target>) -> Vec<String> {
        let Some(channel) = self.channels.get(&peer.channel) else {
            return vec![];
        };
        let mut result = channel.send_text(&peer.id, text).await;
        if result.is_err() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            result = channel.send_text(&peer.id, text).await;
        }
        match result {
            Ok(ids) => {
                let keys: Vec<_> = ids
                    .into_iter()
                    .map(|id| format!("{}:{id}", peer.key()))
                    .collect();
                if let Some(target) = about
                    && let Err(error) = self.store.remember_target(keys.clone(), target)
                {
                    tracing::error!("{error:#}");
                }
                keys
            }
            Err(error) => {
                tracing::error!("could not answer: {error:#}");
                vec![]
            }
        }
    }

    /// Shows "typing…" until the returned guard is dropped.
    fn typing(&self, peer: &Peer) -> Option<TypingGuard> {
        let channel = self.channels.get(&peer.channel)?.clone();
        let to = peer.id.clone();
        Some(TypingGuard(tokio::spawn(async move {
            loop {
                channel.typing(&to).await;
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        })))
    }
}

struct TypingGuard(tokio::task::JoinHandle<()>);
impl Drop for TypingGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The first line of a message, short enough for a list.
fn title(note: &str) -> String {
    let line = note.lines().next().unwrap_or_default().trim();
    let mut title: String = line.chars().take(48).collect();
    if line.chars().count() > 48 {
        if let Some(cut) = title.rfind(' ').filter(|c| *c > 20) {
            title.truncate(cut);
        }
        title.push('…');
    }
    title
}

fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.to_lowercase().chars() {
        match c {
            'ä' => slug.push_str("ae"),
            'ö' => slug.push_str("oe"),
            'ü' => slug.push_str("ue"),
            'ß' => slug.push_str("ss"),
            c if c.is_ascii_alphanumeric() => slug.push(c),
            _ if !slug.ends_with('-') && !slug.is_empty() => slug.push('-'),
            _ => {}
        }
    }
    slug.truncate(32);
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "chat".into()
    } else {
        slug.into()
    }
}

fn create_workspace(root: &Path, id: u64, title: &str) -> Result<PathBuf> {
    fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    let name = format!("{id:04}-{}", slug(title));
    // Never reuse a folder, somebody's work might be in it.
    for attempt in 1..100 {
        let dir = match attempt {
            1 => root.join(&name),
            n => root.join(format!("{name}-{n}")),
        };
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("creating {}", dir.display())),
        }
    }
    bail!("too many folders called {name}")
}

/// New regular files only. Links are skipped, they could point anywhere.
fn outbox_files(outbox: &Path, since: SystemTime) -> Vec<PathBuf> {
    // Some file systems only store full seconds.
    let since = since - Duration::from_secs(2);
    let mut files: Vec<_> = fs::read_dir(outbox)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            !entry.file_name().to_string_lossy().starts_with('.')
                && entry.path().symlink_metadata().is_ok_and(|m| {
                    m.is_file()
                        && m.len() > 0
                        && m.len() <= MAX_OUTBOX_BYTES
                        && m.modified().is_ok_and(|t| t >= since)
                })
        })
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files.truncate(MAX_OUTBOX_FILES);
    files
}

/// Two instances would overwrite each other's state.
pub fn lock(paths: &Paths) -> Result<fs::File> {
    crate::config::private_dir(&paths.data_dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(paths.lock())?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: valid descriptor, released when the file is closed.
        let result = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        ensure!(result == 0, "Reelhand is already running");
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_folders_are_short_and_safe() {
        assert_eq!(title("Bau mir das\nin rot"), "Bau mir das");
        assert!(title(&"word ".repeat(40)).chars().count() <= 49);
        assert_eq!(slug("../../Größe & Farbe?!"), "groesse-farbe");
        assert_eq!(slug("🎬🎬"), "chat");
    }

    #[test]
    fn folders_are_never_reused() {
        let root = tempfile::tempdir().unwrap();
        let a = create_workspace(root.path(), 1, "x").unwrap();
        let b = create_workspace(root.path(), 1, "x").unwrap();
        assert_ne!(a, b);
    }

    #[cfg(unix)]
    #[test]
    fn the_outbox_does_not_follow_links() {
        let dir = tempfile::tempdir().unwrap();
        let start = SystemTime::now();
        fs::write(dir.path().join("shot.png"), "x").unwrap();
        fs::write(dir.path().join(".hidden"), "x").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("p.txt")).unwrap();
        assert_eq!(
            outbox_files(dir.path(), start),
            [dir.path().join("shot.png")]
        );
        assert!(outbox_files(dir.path(), start + Duration::from_secs(60)).is_empty());
    }
}

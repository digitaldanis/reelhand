//! Whole conversations, with a fake messenger and a shell script as agent.
//! The video part is real, so ffmpeg has to be installed. On Windows run them
//! from Git Bash, which brings the shell.

use anyhow::Result;
use async_trait::async_trait;
use reelhand::{
    channels::Channel,
    config::{AgentConfig, Config, Paths, Secrets},
    engine::Engine,
    model::{ChannelKind, Incoming, Peer, Source},
    pairing,
    store::{ChatStatus, Store},
};
use std::{
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// Remembers what it was asked, writes a file and answers.
const AGENT: &str = r#"
prompt=$(cat)
printf '%s' "$prompt" > last-prompt.txt
case "$prompt" in
  *"without a message"*) echo "A lamp made of wood." ;;
  *"take your time"*) sleep 60 ;;
  *) mkdir -p outbox; echo hi > outbox/result.txt; echo "Built it ($1)." ;;
esac
"#;

#[derive(Default)]
struct Fake {
    sent: Mutex<Vec<(String, String)>>,
    files: Mutex<Vec<String>>,
    next: AtomicU64,
}

#[async_trait]
impl Channel for Fake {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Telegram
    }
    async fn listen(self: Arc<Self>, _tx: mpsc::Sender<Incoming>) -> Result<()> {
        Ok(())
    }
    async fn send_text(&self, _to: &str, text: &str) -> Result<Vec<String>> {
        let id = format!("out{}", self.next.fetch_add(1, Ordering::SeqCst));
        self.sent.lock().unwrap().push((id.clone(), text.into()));
        Ok(vec![id])
    }
    async fn send_file(&self, _to: &str, file: &Path) -> Result<()> {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        self.files.lock().unwrap().push(name);
        Ok(())
    }
    fn can_send_files(&self) -> bool {
        true
    }
    async fn fetch(&self, handle: &str, file: &Path, _max: u64) -> Result<()> {
        anyhow::ensure!(handle == "clip", "gone");
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=3:size=360x640:rate=10")
            .args(["-pix_fmt", "yuv420p"])
            .arg(file)
            .status()?;
        anyhow::ensure!(status.success(), "ffmpeg is needed for this test");
        Ok(())
    }
}

struct World {
    _dir: tempfile::TempDir,
    paths: Paths,
    fake: Arc<Fake>,
    store: Arc<Store>,
    engine: Arc<Engine>,
}

impl World {
    async fn new(grace_seconds: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_dir: dir.path().join("config"),
            data_dir: dir.path().join("data"),
        };
        let mut config = Config {
            agent: "script".into(),
            workspace: dir.path().join("work").display().to_string(),
            ..Default::default()
        };
        config.watch.grace_seconds = grace_seconds;
        let args = |word: &str| ["-c", AGENT, "sh", word].map(String::from).to_vec();
        config.agents.insert(
            "script".into(),
            AgentConfig {
                bin: Some("sh".into()),
                args: args("first"),
                resume_args: args("again"),
                ..Default::default()
            },
        );
        let fake = Arc::new(Fake::default());
        let store = Arc::new(Store::open(paths.state()).unwrap());
        let engine = Engine::new(
            config,
            Secrets::default(),
            paths.clone(),
            store.clone(),
            reqwest::Client::new(),
            vec![fake.clone()],
        )
        .unwrap();
        Self {
            _dir: dir,
            paths,
            fake,
            store,
            engine,
        }
    }

    async fn paired(grace_seconds: u64) -> Self {
        let world = Self::new(grace_seconds).await;
        world.engine.add_user(&peer("me"), "Kim").unwrap();
        world
    }

    async fn send(&self, from: &str, text: &str, clip: Option<&str>, reply_to: Option<String>) {
        self.engine
            .handle(Incoming {
                peer: peer(from),
                name: "Kim".into(),
                message_id: Store::new_id(),
                text: text.into(),
                media: clip
                    .map(|c| Source::ChannelFile(c.into()))
                    .into_iter()
                    .collect(),
                reply_to,
            })
            .await;
    }

    async fn message(&self, containing: &str) -> String {
        let start = Instant::now();
        loop {
            let hit = self
                .fake
                .sent
                .lock()
                .unwrap()
                .iter()
                .find(|(_, t)| t.contains(containing))
                .cloned();
            if let Some((id, _)) = hit {
                return id;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no message with {containing:?} in {:#?}",
                self.fake.sent.lock().unwrap()
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    async fn idle(&self) {
        self.engine.tasks.close();
        tokio::time::timeout(Duration::from_secs(20), self.engine.tasks.wait())
            .await
            .unwrap();
        self.engine.tasks.reopen();
    }

    fn count(&self, containing: &str) -> usize {
        self.fake
            .sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, t)| t.contains(containing))
            .count()
    }
}

fn peer(id: &str) -> Peer {
    Peer {
        channel: ChannelKind::Telegram,
        id: id.into(),
    }
}

#[tokio::test]
async fn strangers_get_silence_until_they_know_the_code() {
    let w = World::new(0).await;
    w.send("me", "build me a virus", Some("clip"), None).await;
    assert!(w.fake.sent.lock().unwrap().is_empty());
    assert!(w.store.read(|s| s.videos.is_empty() && s.chats.is_empty()));
    let code = pairing::create(&w.paths).unwrap();
    w.send("me", &code, None, None).await;
    w.message("connected").await;
    w.send("other", &code, None, None).await;
    assert_eq!(w.store.read(|s| s.users.len()), 1);
}

#[tokio::test]
async fn a_silent_video_is_described_and_then_built_on_request() {
    let w = World::paired(0).await;
    w.send("me", "", Some("clip"), None).await;
    w.message("A lamp made of wood.").await;
    assert!(w.store.read(|s| s.chats.is_empty()));

    w.send("me", "can you build me this?", None, None).await;
    w.message("Built it (first).").await;
    w.idle().await;
    let chat = w.store.read(|s| s.chats[&1].clone());
    assert_eq!(
        (chat.status, chat.videos.as_slice()),
        (ChatStatus::Idle, &[1][..])
    );
    let video = chat.workspace.join("videos/v1");
    for file in [
        "VIDEO.md",
        "SUMMARY.md",
        "video.mp4",
        "frames/008.jpg",
        "sheets/02.jpg",
    ] {
        assert!(video.join(file).is_file(), "{file}");
    }
    let prompt = std::fs::read_to_string(chat.workspace.join("last-prompt.txt")).unwrap();
    assert!(prompt.contains("videos/v1/") && prompt.ends_with("can you build me this?"));
    assert_eq!(*w.fake.files.lock().unwrap(), ["result.txt"]);

    // The next message continues, it does not start over.
    w.send("me", "make it red", None, None).await;
    w.message("Built it (again).").await;
    assert_eq!(w.store.read(|s| s.chats.len()), 1);
}

#[tokio::test]
async fn a_quick_message_skips_the_description() {
    let w = World::paired(2).await;
    w.send("me", "", Some("clip"), None).await;
    w.send("me", "build it", None, None).await;
    w.message("Built it").await;
    w.idle().await;
    assert_eq!(w.count("A lamp"), 0);
}

#[tokio::test]
async fn every_video_with_a_request_gets_its_own_chat_and_replies_find_it() {
    let w = World::paired(0).await;
    w.send("me", "first idea", Some("clip"), None).await;
    let first = w.message("#1 · first idea").await;
    w.send("me", "second idea", Some("clip"), None).await;
    w.message("#2 · second idea").await;
    w.idle().await;
    w.send("me", "more of this", None, Some(first)).await;
    w.idle().await;
    let prompt = |id: u64| {
        let dir = w.store.read(|s| s.chats[&id].workspace.clone());
        std::fs::read_to_string(dir.join("last-prompt.txt")).unwrap()
    };
    assert_eq!(prompt(1), "more of this");
    assert!(prompt(2).ends_with("second idea"));
}

#[tokio::test]
async fn stop_ends_the_work_and_the_queue() {
    let w = World::paired(0).await;
    w.send("me", "take your time", None, None).await;
    w.send("me", "and then this", None, None).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let start = Instant::now();
    w.send("me", "/stop", None, None).await;
    w.idle().await;
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!((w.count("stopped"), w.count("Built it")), (2, 0));
    // Afterwards the chat is usable again.
    w.send("me", "go on", None, None).await;
    w.message("Built it").await;
}

#[tokio::test]
async fn broken_videos_are_reported_once() {
    let w = World::paired(0).await;
    w.send("me", "", Some("missing"), None).await;
    w.idle().await;
    w.send("me", "build this", Some("missing"), None).await;
    w.idle().await;
    assert_eq!(w.count("couldn't load"), 2);
    assert_eq!(w.store.read(|s| s.chats[&1].status), ChatStatus::Failed);
}

#[tokio::test]
async fn people_cannot_reach_each_others_chats() {
    let w = World::paired(0).await;
    w.engine.add_user(&peer("you"), "Alex").unwrap();
    w.send("me", "my secret plan", None, None).await;
    w.message("Built it").await;
    w.send("you", "/use 1 show me", None, None).await;
    w.message("can't find that chat").await;
    w.send("you", "/chats", None, None).await;
    w.message("No chats yet").await;
}

#[tokio::test]
async fn older_videos_stay_out_of_it_but_a_reply_brings_them_back() {
    let w = World::paired(0).await;
    w.send("me", "", Some("clip"), None).await;
    let described = w.message("A lamp made of wood.").await;
    w.send("me", "build this one", Some("clip"), None).await;
    w.message("#1 · build this one").await;
    w.send("me", "bigger please", None, None).await;
    w.idle().await;
    assert_eq!(w.store.read(|s| s.chats.len()), 1);
    assert_eq!(w.store.read(|s| s.chats[&1].videos.clone()), [2]);

    w.send("me", "now the lamp", None, Some(described)).await;
    w.idle().await;
    assert_eq!(w.store.read(|s| s.chats[&2].videos.clone()), [1]);
}

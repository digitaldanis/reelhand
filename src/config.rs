//! Settings (`config.toml`) and credentials (`secrets.toml`, mode 0600).
//!
//! They live in two files on purpose: the first one can be shared in a bug
//! report, the second one never should.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Language of Reelhand's own messages: `en` or `de`.
    /// (The agent answers in whatever language you write.)
    pub language: String,
    /// Agent used for new chats.
    pub agent: String,
    /// Every chat gets its own folder in here.
    pub workspace: String,
    pub max_parallel: usize,
    pub turn_timeout_minutes: u64,
    pub watch: WatchConfig,
    pub transcribe: TranscribeConfig,
    pub telegram: TelegramConfig,
    pub instagram: InstagramConfig,
    pub agents: BTreeMap<String, AgentConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "en".into(),
            agent: "claude".into(),
            workspace: "~/reelhand".into(),
            max_parallel: 2,
            turn_timeout_minutes: 60,
            watch: Default::default(),
            transcribe: Default::default(),
            telegram: Default::default(),
            instagram: Default::default(),
            agents: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WatchConfig {
    /// Let the agent describe videos that arrive without a message.
    pub summary: bool,
    /// How long to wait for a follow-up message before describing a video.
    pub grace_seconds: u64,
    /// Videos sent this close together are used as one bundle.
    pub bundle_minutes: i64,
    pub max_frames: u32,
    pub max_duration_minutes: u64,
    pub max_megabytes: u64,
    /// Additional sites whose links count as videos.
    pub extra_hosts: Vec<String>,
    /// Passed to `yt-dlp --cookies-from-browser`, e.g. `firefox`.
    pub cookies_from_browser: Option<String>,
    pub yt_dlp: String,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            summary: true,
            grace_seconds: 15,
            bundle_minutes: 5,
            max_frames: 36,
            max_duration_minutes: 20,
            max_megabytes: 300,
            extra_hosts: vec![],
            cookies_from_browser: None,
            yt_dlp: "yt-dlp".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscribeMode {
    Off,
    /// whisper.cpp on this machine.
    Local,
    /// Any OpenAI-compatible `/audio/transcriptions` endpoint.
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TranscribeConfig {
    pub mode: TranscribeMode,
    pub command: String,
    /// ggml model file for whisper.cpp.
    pub model_path: String,
    /// `auto` or a code such as `en`.
    pub language: String,
    pub api_url: String,
    pub api_model: String,
}

impl Default for TranscribeConfig {
    fn default() -> Self {
        Self {
            mode: TranscribeMode::Off,
            command: "whisper-cli".into(),
            model_path: String::new(),
            language: "auto".into(),
            api_url: "https://api.openai.com/v1".into(),
            api_model: "whisper-1".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TelegramConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstagramMode {
    /// Ask Instagram for new messages. Works behind any router.
    Poll,
    /// Let Instagram call us. Needs a public HTTPS address.
    Webhook,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstagramConfig {
    pub enabled: bool,
    pub mode: InstagramMode,
    pub poll_seconds: u64,
    pub webhook_bind: String,
    pub api_base: String,
    pub api_version: String,
}

impl Default for InstagramConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: InstagramMode::Poll,
            poll_seconds: 6,
            webhook_bind: "127.0.0.1:8788".into(),
            api_base: "https://graph.instagram.com".into(),
            api_version: "v27.0".into(),
        }
    }
}

/// What an agent may do while it works on a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Look, but do not touch.
    Read,
    /// Edit files and run commands, inside the agent's own guard rails.
    #[default]
    Build,
    /// No guard rails. Only for throw-away machines.
    Full,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    /// Program to start, if it is not simply on the PATH.
    pub bin: Option<String>,
    pub model: Option<String>,
    pub access: Access,
    /// Appended to the command line as they are.
    pub extra_args: Vec<String>,
    /// Only for custom agents: arguments of the first / of later turns.
    pub args: Vec<String>,
    pub resume_args: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    pub telegram_token: Option<String>,
    pub instagram_token: Option<String>,
    pub instagram_app_secret: Option<String>,
    pub instagram_verify_token: Option<String>,
    pub transcribe_api_key: Option<String>,
}

/// Never print credentials, not even by accident in a debug log.
impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secrets(…)")
    }
}

pub const SECRET_ENV: [&str; 5] = [
    "REELHAND_TELEGRAM_TOKEN",
    "REELHAND_INSTAGRAM_TOKEN",
    "REELHAND_INSTAGRAM_APP_SECRET",
    "REELHAND_INSTAGRAM_VERIFY_TOKEN",
    "REELHAND_TRANSCRIBE_API_KEY",
];

impl Secrets {
    pub fn load(paths: &Paths) -> Result<Self> {
        let mut secrets: Self = match fs::read_to_string(paths.secrets()) {
            Ok(text) => {
                // The parser quotes the offending line in its message, so only
                // the fact is reported here.
                toml::from_str(&text).map_err(|_| {
                    anyhow::anyhow!("{} is not valid TOML", paths.secrets().display())
                })?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e).context("reading secrets.toml"),
        };
        let slots = [
            &mut secrets.telegram_token,
            &mut secrets.instagram_token,
            &mut secrets.instagram_app_secret,
            &mut secrets.instagram_verify_token,
            &mut secrets.transcribe_api_key,
        ];
        for (name, slot) in SECRET_ENV.iter().zip(slots) {
            if let Ok(value) = std::env::var(name)
                && !value.is_empty()
            {
                *slot = Some(value);
            }
        }
        Ok(secrets)
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        write_private(&paths.secrets(), toml::to_string_pretty(self)?.as_bytes())
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Paths {
    /// `REELHAND_HOME` puts everything into one folder (tests, containers).
    pub fn discover() -> Result<Self> {
        if let Some(home) = std::env::var_os("REELHAND_HOME") {
            let home = PathBuf::from(home);
            return Ok(Self {
                config_dir: home.clone(),
                data_dir: home.join("data"),
            });
        }
        Ok(Self {
            config_dir: dirs::config_dir()
                .context("no config directory")?
                .join("reelhand"),
            data_dir: dirs::data_dir()
                .context("no data directory")?
                .join("reelhand"),
        })
    }
    pub fn config(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
    pub fn secrets(&self) -> PathBuf {
        self.config_dir.join("secrets.toml")
    }
    pub fn state(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }
    pub fn pairing(&self) -> PathBuf {
        self.data_dir.join("pairing.json")
    }
    pub fn lock(&self) -> PathBuf {
        self.data_dir.join("reelhand.lock")
    }
    pub fn videos(&self) -> PathBuf {
        self.data_dir.join("videos")
    }
}

impl Config {
    pub fn load(paths: &Paths) -> Result<Self> {
        match fs::read_to_string(paths.config()) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("in {}", paths.config().display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).context("reading config.toml"),
        }
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        write_private(&paths.config(), toml::to_string_pretty(self)?.as_bytes())
    }

    pub fn workspace_dir(&self) -> PathBuf {
        match self
            .workspace
            .strip_prefix(['~'])
            .and_then(|p| p.strip_prefix(['/', '\\']))
        {
            Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
            None => PathBuf::from(&self.workspace),
        }
    }

    pub fn agent(&self, name: &str) -> AgentConfig {
        self.agents.get(name).cloned().unwrap_or_default()
    }
}

pub fn private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Replaces a file in one step, readable only by its owner from the start.
pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().context("path without a parent")?;
    private_dir(dir)?;
    let tmp = dir.join(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = (|| -> Result<()> {
        let mut file = options.open(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written.with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(dir: &Path) -> Paths {
        Paths {
            config_dir: dir.into(),
            data_dir: dir.join("data"),
        }
    }

    #[test]
    fn config_survives_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        let mut config = Config::default();
        config.agents.insert(
            "codex".into(),
            AgentConfig {
                access: Access::Full,
                ..Default::default()
            },
        );
        config.save(&p).unwrap();
        let back = Config::load(&p).unwrap();
        assert_eq!(back.agent("codex").access, Access::Full);
        assert_eq!(back.agent("claude").access, Access::Build);
    }

    #[test]
    fn typos_in_the_config_are_reported() {
        assert!(toml::from_str::<Config>("langauge = \"de\"").is_err());
    }

    #[test]
    fn the_shipped_example_is_valid() {
        let config: Config = toml::from_str(include_str!("../config.example.toml")).unwrap();
        assert_eq!(config.agent, "claude");
    }

    #[cfg(unix)]
    #[test]
    fn secrets_are_private_and_never_printed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        let secrets = Secrets {
            telegram_token: Some("do-not-print".into()),
            ..Default::default()
        };
        secrets.save(&p).unwrap();
        let mode = fs::metadata(p.secrets()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!format!("{secrets:?}").contains("do-not-print"));
    }

    #[test]
    fn broken_secrets_file_does_not_leak_into_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        fs::write(p.secrets(), "telegram_token = do-not-print").unwrap();
        let error = format!("{:?}", Secrets::load(&p).unwrap_err());
        assert!(!error.contains("do-not-print"));
    }
}

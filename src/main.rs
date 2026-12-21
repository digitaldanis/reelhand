use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use reelhand::{
    agents,
    channels::{Channel, instagram::Instagram, local::Local, telegram::Telegram},
    config::{Config, Paths, Secrets, TranscribeMode},
    engine::{self, Engine},
    model::{ChannelKind, Incoming, Peer, Source},
    pairing,
    store::Store,
};
use std::{io::Write, path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinSet};

#[derive(Parser)]
#[command(version, about = "Send a reel. Get it for real.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Set everything up, step by step
    Init,
    /// Check programs, accounts and settings
    Doctor,
    /// Start listening for messages
    Run,
    /// Create a one-time code that connects your phone
    Pair,
    /// List connected people, or disconnect one
    People {
        /// For example telegram:12345
        #[arg(long)]
        remove: Option<String>,
    },
    /// List all chats
    Chats,
    /// Continue a chat here, in the agent's own interface
    Open { chat: u64 },
    /// Try it without a messenger: reelhand try <link or file> "build me this"
    Try {
        #[arg(required = true)]
        words: Vec<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let filter = tracing_subscriber::EnvFilter::try_from_env("REELHAND_LOG")
        .unwrap_or_else(|_| "reelhand=info".into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();
    let paths = Paths::discover()?;
    match cli.command {
        Command::Init => init(&paths).await,
        Command::Doctor => doctor(&paths).await,
        Command::Run => run(&paths).await,
        Command::Pair => pair(&paths),
        Command::People { remove } => people(&paths, remove),
        Command::Chats => chats(&paths),
        Command::Open { chat } => open(&paths, chat),
        Command::Try { words } => try_it(paths, words).await,
    }
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("reelhand/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .build()?)
}

async fn run(paths: &Paths) -> Result<()> {
    let config = Config::load(paths)?;
    let secrets = Secrets::load(paths)?;
    agents::by_name(&agents::canonical(&config.agent), &config)?;
    let _lock = engine::lock(paths)?;
    let store = Arc::new(Store::open(paths.state())?);
    let http = http()?;
    let mut channels: Vec<Arc<dyn Channel>> = vec![];
    if config.telegram.enabled {
        let token = secrets
            .telegram_token
            .clone()
            .context("no Telegram token, run `reelhand init`")?;
        channels.push(Arc::new(Telegram::new(http.clone(), token)));
    }
    if config.instagram.enabled {
        channels.push(Arc::new(Instagram::new(
            http.clone(),
            config.instagram.clone(),
            secrets.clone(),
            paths.clone(),
            store.clone(),
        )?));
    }
    ensure!(
        !channels.is_empty(),
        "no channel is enabled, run `reelhand init`"
    );
    if store.read(|s| s.users.is_empty()) {
        tracing::info!("nobody is connected yet; run `reelhand pair` in another terminal");
    }

    let engine = Engine::new(
        config,
        secrets,
        paths.clone(),
        store,
        http,
        channels.clone(),
    )?;
    let (tx, mut rx) = mpsc::channel(64);
    let mut listeners = JoinSet::new();
    for channel in channels {
        let (kind, tx) = (channel.kind(), tx.clone());
        tracing::info!("listening on {kind}");
        listeners.spawn(async move { (kind, channel.listen(tx).await) });
    }
    drop(tx);
    let mut stop = std::pin::pin!(shutdown());
    let mut result = Ok(());
    loop {
        tokio::select! {
            Some(incoming) = rx.recv() => engine.handle(incoming).await,
            Some(ended) = listeners.join_next() => {
                // One broken channel should not take the other one down.
                if let Ok((kind, Err(error))) = ended {
                    tracing::error!("{kind} stopped: {error:#}");
                }
                if listeners.is_empty() {
                    result = Err(anyhow::anyhow!("no channel is left"));
                    break;
                }
            }
            _ = &mut stop => break,
        }
    }
    tracing::info!("stopping");
    engine.stop_all();
    engine.tasks.close();
    let _ = tokio::time::timeout(Duration::from_secs(8), engine.tasks.wait()).await;
    result
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

async fn try_it(mut paths: Paths, words: Vec<String>) -> Result<()> {
    let mut config = Config::load(&paths)?;
    let secrets = Secrets::load(&paths)?;
    // Own state, so this also works next to a running instance.
    paths.data_dir = paths.data_dir.join("try");
    config.watch.grace_seconds = 0;
    let _lock = engine::lock(&paths)?;
    let store = Arc::new(Store::open(paths.state())?);
    let engine = Engine::new(
        config,
        secrets,
        paths,
        store,
        http()?,
        vec![Arc::new(Local)],
    )?;
    let peer = Peer {
        channel: ChannelKind::Local,
        id: "me".into(),
    };
    engine.add_user(&peer, "me")?;
    let (mut media, mut text) = (vec![], vec![]);
    for word in words {
        let path = PathBuf::from(&word);
        if path.is_file() {
            media.push(Source::File(path));
        } else {
            text.push(word);
        }
    }
    engine
        .handle(Incoming {
            peer,
            name: "me".into(),
            message_id: Store::new_id(),
            text: text.join(" "),
            media,
            reply_to: None,
        })
        .await;
    engine.tasks.close();
    tokio::select! {
        _ = engine.tasks.wait() => {}
        _ = shutdown() => {
            engine.stop_all();
            let _ = tokio::time::timeout(Duration::from_secs(8), engine.tasks.wait()).await;
        }
    }
    Ok(())
}

fn pair(paths: &Paths) -> Result<()> {
    let code = pairing::create(paths)?;
    println!("Send this code to your bot or your agent's Instagram account:\n");
    println!("    {code}\n");
    println!("It works once, for 15 minutes. Whoever sends it can use your agent,");
    println!("so keep it to yourself. `reelhand run` has to be running.");
    Ok(())
}

fn people(paths: &Paths, remove: Option<String>) -> Result<()> {
    if let Some(key) = remove {
        let _lock = engine::lock(paths).context("stop `reelhand run` first")?;
        let store = Store::open(paths.state())?;
        ensure!(
            store.update(|s| s.users.remove(&key))?.is_some(),
            "{key} is not connected"
        );
        println!("Disconnected {key}.");
        return Ok(());
    }
    let store = Store::open(paths.state())?;
    store.read(|s| {
        if s.users.is_empty() {
            println!("Nobody yet. `reelhand pair` connects your phone.");
        }
        for (key, user) in &s.users {
            println!("{key}  {}", user.name);
        }
    });
    Ok(())
}

fn chats(paths: &Paths) -> Result<()> {
    Store::open(paths.state())?.read(|s| {
        if s.chats.is_empty() {
            println!("No chats yet.");
        }
        for chat in s.chats.values() {
            println!("#{:<4} {:<12} {}", chat.id, chat.agent, chat.title);
            println!("      {}", chat.workspace.display());
        }
    });
    Ok(())
}

fn open(paths: &Paths, id: u64) -> Result<()> {
    let config = Config::load(paths)?;
    let chat = Store::open(paths.state())?
        .read(|s| s.chats.get(&id).cloned())
        .context("there is no such chat")?;
    let agent = agents::by_name(&chat.agent, &config)?;
    let session = chat.session.context("this chat has not started yet")?;
    let Some(args) = agent.open_args(&session) else {
        bail!(
            "{} has no interface to open; the files are in {}",
            chat.agent,
            chat.workspace.display()
        );
    };
    let status = std::process::Command::new(reelhand::proc::program(&agents::binary(
        agent.as_ref(),
        &config.agent(&chat.agent),
    )))
    .args(args)
    .current_dir(&chat.workspace)
    .status()?;
    std::process::exit(status.code().unwrap_or(1));
}

// ── setup ───────────────────────────────────────────────────────────────

fn ask(question: &str, default: &str) -> Result<String> {
    print!("{question} [{default}]: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    ensure!(std::io::stdin().read_line(&mut line)? > 0, "cancelled");
    let line = line.trim();
    Ok(if line.is_empty() { default } else { line }.into())
}

fn yes(question: &str, default: bool) -> Result<bool> {
    let answer = ask(question, if default { "y" } else { "n" })?.to_lowercase();
    Ok(answer.starts_with('y') || answer.starts_with('j'))
}

/// Not shown while typing. Empty keeps what is already there.
fn ask_secret(question: &str, current: &Option<String>) -> Result<Option<String>> {
    let hint = if current.is_some() {
        " (Enter keeps the current one)"
    } else {
        ""
    };
    let value = rpassword::prompt_password(format!("{question}{hint}: "))?;
    let value = value.trim();
    Ok(if value.is_empty() {
        current.clone()
    } else {
        Some(value.into())
    })
}

async fn init(paths: &Paths) -> Result<()> {
    let mut config = Config::load(paths)?;
    let mut secrets = Secrets::load(paths)?;
    let http = http()?;
    println!("Welcome to Reelhand! Press Enter to accept the suggestion in brackets.\n");

    config.language = ask("Language (en/de)", &config.language)?;
    let installed: Vec<_> = agents::BUILT_IN
        .into_iter()
        .filter(|name| {
            agents::by_name(name, &config).is_ok_and(|a| {
                which::which(agents::binary(a.as_ref(), &config.agent(name))).is_ok()
            })
        })
        .collect();
    println!(
        "\nAgents on this computer: {}",
        if installed.is_empty() {
            "none yet, see docs/agents.md".into()
        } else {
            installed.join(", ")
        }
    );
    let suggestion = if installed.contains(&config.agent.as_str()) {
        config.agent.clone()
    } else {
        installed
            .first()
            .map_or(config.agent.clone(), |s| s.to_string())
    };
    let agent = agents::canonical(&ask("Agent (claude, chatgpt, gemini)", &suggestion)?);
    agents::by_name(&agent, &config)?;
    config.agent = agent;
    config.workspace = ask("Folder for everything it builds", &config.workspace)?;

    println!("\nTelegram: for TikTok, Shorts and everything with a share button.");
    println!("Create a bot with @BotFather (/newbot), it gives you a token.");
    config.telegram.enabled = yes("Use Telegram? (y/n)", true)?;
    if config.telegram.enabled {
        secrets.telegram_token = ask_secret("Bot token", &secrets.telegram_token)?;
        let token = secrets
            .telegram_token
            .clone()
            .context("a token is needed")?;
        let name = Telegram::new(http.clone(), token).check().await?;
        println!("✓ connected to @{name}");
    }

    println!("\nInstagram: your agent gets its own account you can DM reels to.");
    println!("Setup takes about ten minutes: docs/instagram.md");
    config.instagram.enabled = yes("Use Instagram? (y/n)", config.instagram.enabled)?;
    if config.instagram.enabled {
        secrets.instagram_token = ask_secret("Instagram access token", &secrets.instagram_token)?;
        let store = Arc::new(Store::open(paths.state())?);
        let channel = Instagram::new(
            http.clone(),
            config.instagram.clone(),
            secrets.clone(),
            paths.clone(),
            store,
        )?;
        println!("✓ connected to @{}", channel.check().await?.1);
    }

    config.save(paths)?;
    secrets.save(paths)?;
    println!("\nSaved in {}\n", paths.config_dir.display());
    doctor(paths).await?;
    println!("\nNext: `reelhand run`, then `reelhand pair` in a second terminal.");
    Ok(())
}

async fn doctor(paths: &Paths) -> Result<()> {
    let config = Config::load(paths)?;
    let secrets = Secrets::load(paths)?;
    let mut problems = 0;
    let mut report = |ok: bool, what: &str, hint: &str| {
        println!(
            "{} {what}{}",
            if ok { "✓" } else { "✗" },
            if ok {
                String::new()
            } else {
                format!(" – {hint}")
            }
        );
        problems += usize::from(!ok);
    };
    let exists = |program: &str| which::which(program).is_ok();
    report(
        exists("ffmpeg") && exists("ffprobe"),
        "ffmpeg",
        "install the ffmpeg package",
    );
    report(
        exists(&config.watch.yt_dlp),
        "yt-dlp",
        "https://github.com/yt-dlp/yt-dlp#installation",
    );

    let name = agents::canonical(&config.agent);
    match agents::by_name(&name, &config) {
        Ok(agent) => {
            let program = agents::binary(agent.as_ref(), &config.agent(&name));
            report(
                exists(&program),
                &format!("agent {name} (`{program}`)"),
                "not found; install it and sign in once",
            );
        }
        Err(error) => report(false, &name, &error.to_string()),
    }
    match config.transcribe.mode {
        TranscribeMode::Off => println!("– speech is not transcribed (see docs/speech.md)"),
        TranscribeMode::Local => report(
            exists(&config.transcribe.command)
                && PathBuf::from(&config.transcribe.model_path).is_file(),
            "whisper.cpp",
            "program or model file not found",
        ),
        TranscribeMode::Api => println!("– speech is sent to {}", config.transcribe.api_url),
    }
    let http = http()?;
    if config.telegram.enabled {
        let token = secrets.telegram_token.clone().unwrap_or_default();
        match Telegram::new(http.clone(), token).check().await {
            Ok(bot) => report(true, &format!("Telegram @{bot}"), ""),
            Err(error) => report(false, "Telegram", &format!("{error:#}")),
        }
    }
    if config.instagram.enabled {
        let store = Arc::new(Store::open(paths.state())?);
        let account = async {
            Instagram::new(
                http,
                config.instagram.clone(),
                secrets,
                paths.clone(),
                store,
            )?
            .check()
            .await
        };
        match account.await {
            Ok((_, name)) => report(true, &format!("Instagram @{name}"), ""),
            Err(error) => report(false, "Instagram", &format!("{error:#}")),
        }
    }
    if !config.telegram.enabled && !config.instagram.enabled {
        println!("– no messenger yet, only `reelhand try` works");
    }
    ensure!(problems == 0, "{problems} problem(s) found");
    Ok(())
}

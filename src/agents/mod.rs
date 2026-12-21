//! Drives the command line agents people already have.
//!
//! Reelhand never sees your Claude, ChatGPT or Google login. It starts the
//! official program, which uses whatever account you signed in with.

mod antigravity;
mod claude;
mod codex;
mod custom;

use crate::{
    config::{Access, AgentConfig, Config},
    proc::{self, tail},
};
use anyhow::{Context, Result, bail};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

pub struct Turn<'a> {
    pub prompt: &'a str,
    pub workspace: &'a Path,
    /// Session of an earlier turn that should be continued.
    pub session: Option<&'a str>,
    /// Shown by agents that support names for sessions.
    pub title: &'a str,
    pub access: Access,
    /// For agents that take pictures on the command line.
    pub images: &'a [PathBuf],
}

#[derive(Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub session: Option<String>,
}

/// What to start, kept as plain data so it can be tested.
#[derive(Debug, PartialEq)]
pub struct Invocation {
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

pub trait Agent: Send + Sync {
    fn default_bin(&self) -> &str;
    fn invocation(&self, turn: &Turn, config: &AgentConfig) -> Invocation;
    fn parse(&self, stdout: &str) -> Result<Reply>;
    /// Command that opens the chat on this machine.
    fn open_args(&self, session: &str) -> Option<Vec<String>>;
}

pub const BUILT_IN: [&str; 3] = ["claude", "codex", "antigravity"];

pub fn by_name(name: &str, config: &Config) -> Result<Box<dyn Agent>> {
    Ok(match name {
        "claude" => Box::new(claude::Claude),
        "codex" => Box::new(codex::Codex),
        "antigravity" => Box::new(antigravity::Antigravity),
        other if config.agents.get(other).is_some_and(|a| a.bin.is_some()) => {
            Box::new(custom::Custom)
        }
        other => bail!("unknown agent `{other}`"),
    })
}

/// People say ChatGPT and Gemini, the programs are called differently.
pub fn canonical(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "chatgpt" | "gpt" | "openai" => "codex".into(),
        "gemini" | "agy" | "google" => "antigravity".into(),
        other => other.into(),
    }
}

pub fn binary(agent: &dyn Agent, config: &AgentConfig) -> String {
    config
        .bin
        .clone()
        .unwrap_or_else(|| agent.default_bin().into())
}

pub async fn run(
    name: &str,
    config: &Config,
    turn: &Turn<'_>,
    cancel: &CancellationToken,
) -> Result<Reply> {
    let agent = by_name(name, config)?;
    let settings = config.agent(name);
    let invocation = agent.invocation(turn, &settings);
    let mut cmd = Command::new(proc::program(&binary(agent.as_ref(), &settings)));
    cmd.args(&invocation.args).current_dir(turn.workspace);
    let timeout = Duration::from_secs(config.turn_timeout_minutes * 60);
    let out = proc::run(cmd, invocation.stdin, timeout, cancel).await?;
    match agent.parse(&out.stdout) {
        Ok(reply) if out.success => Ok(reply),
        // Agents report "not signed in" or "limit reached" on either stream.
        Ok(reply) => bail!("{name}: {}", first_text(&[&reply.text, &out.stderr])),
        Err(error) => {
            let reason = first_text(&[&out.stderr, &out.stdout]);
            Err(error).with_context(|| format!("{name}: {reason}"))
        }
    }
}

fn first_text(options: &[&str]) -> String {
    options
        .iter()
        .map(|t| tail(t, 400))
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "it stopped without saying why".into())
}

#[cfg(test)]
pub(crate) fn test_turn<'a>(
    access: Access,
    session: Option<&'a str>,
    images: &'a [PathBuf],
) -> Turn<'a> {
    Turn {
        prompt: "build it",
        workspace: Path::new("/work"),
        session,
        title: "Red button",
        access,
        images,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyday_names_work() {
        assert_eq!(canonical("ChatGPT"), "codex");
        assert_eq!(canonical("Gemini"), "antigravity");
        assert_eq!(canonical("claude"), "claude");
    }

    #[test]
    fn custom_agents_need_a_program() {
        let mut config = Config::default();
        assert!(by_name("mine", &config).is_err());
        config.agents.insert(
            "mine".into(),
            AgentConfig {
                bin: Some("my-agent".into()),
                ..Default::default()
            },
        );
        assert!(by_name("mine", &config).is_ok());
    }
}

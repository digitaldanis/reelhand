use super::{Agent, Invocation, Reply, Turn};
use crate::config::AgentConfig;
use anyhow::{Result, ensure};

/// Anything that reads a prompt from stdin and prints an answer.
pub struct Custom;

impl Agent for Custom {
    fn default_bin(&self) -> &str {
        ""
    }

    fn invocation(&self, turn: &Turn, config: &AgentConfig) -> Invocation {
        let template = match turn.session {
            Some(_) if !config.resume_args.is_empty() => &config.resume_args,
            _ => &config.args,
        };
        // The folder is unique per chat and never changes, so it is a good
        // session name for programs that let the caller choose one.
        let session = turn
            .workspace
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let args = template
            .iter()
            .chain(&config.extra_args)
            .map(|arg| {
                arg.replace("{session}", &session)
                    .replace("{workspace}", &turn.workspace.display().to_string())
                    .replace("{model}", config.model.as_deref().unwrap_or(""))
            })
            .collect();
        Invocation {
            args,
            stdin: Some(turn.prompt.into()),
        }
    }

    fn parse(&self, stdout: &str) -> Result<Reply> {
        let text = stdout.trim();
        ensure!(!text.is_empty(), "no answer");
        Ok(Reply {
            text: text.into(),
            session: Some("custom".into()),
        })
    }

    fn open_args(&self, _session: &str) -> Option<Vec<String>> {
        None
    }
}

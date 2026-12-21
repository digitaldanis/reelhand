use super::{Agent, Invocation, Reply, Turn};
use crate::config::{Access, AgentConfig};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

pub struct Claude;

impl Agent for Claude {
    fn default_bin(&self) -> &str {
        "claude"
    }

    fn invocation(&self, turn: &Turn, config: &AgentConfig) -> Invocation {
        let mut args: Vec<String> = ["-p", "--output-format", "json"].map(String::from).into();
        let extra: &[&str] = match turn.access {
            // `=` matters: the plain form would swallow the next argument.
            Access::Read => &[
                "--tools=Read,Glob,Grep",
                "--permission-mode",
                "dontAsk",
                "--strict-mcp-config",
            ],
            Access::Build => &["--permission-mode", "auto", "--permission-prompts", "none"],
            Access::Full => &["--permission-mode", "bypassPermissions"],
        };
        args.extend(extra.iter().map(|s| s.to_string()));
        if let Some(model) = &config.model {
            args.extend(["--model".into(), model.clone()]);
        }
        match turn.session {
            Some(id) => args.extend(["--resume".into(), id.into()]),
            None => args.extend(["--name".into(), turn.title.into()]),
        }
        args.extend(config.extra_args.iter().cloned());
        Invocation {
            args,
            stdin: Some(turn.prompt.into()),
        }
    }

    fn parse(&self, stdout: &str) -> Result<Reply> {
        #[derive(Deserialize)]
        struct Out {
            #[serde(default)]
            result: String,
            session_id: Option<String>,
            #[serde(default)]
            is_error: bool,
        }
        let line = stdout
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with('{'))
            .context("no answer")?;
        let out: Out = serde_json::from_str(line).context("unexpected answer")?;
        ensure!(!out.is_error, "{}", out.result);
        Ok(Reply {
            text: out.result,
            session: out.session_id,
        })
    }

    fn open_args(&self, session: &str) -> Option<Vec<String>> {
        Some(vec!["--resume".into(), session.into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::test_turn;

    #[test]
    fn watching_cannot_run_commands() {
        let inv = Claude.invocation(&test_turn(Access::Read, None, &[]), &Default::default());
        assert!(inv.args.contains(&"--tools=Read,Glob,Grep".into()));
        assert!(
            !inv.args
                .iter()
                .any(|a| a.contains("Bash") || a.contains("bypass"))
        );
        assert_eq!(inv.stdin.as_deref(), Some("build it"));
    }

    #[test]
    fn later_messages_continue_the_session() {
        let inv = Claude.invocation(
            &test_turn(Access::Build, Some("abc"), &[]),
            &Default::default(),
        );
        assert!(inv.args.windows(2).any(|w| w == ["--resume", "abc"]));
        assert!(!inv.args.contains(&"--name".into()));
    }

    #[test]
    fn reads_result_and_errors() {
        let ok = r#"{"type":"result","is_error":false,"result":"Done","session_id":"s1"}"#;
        assert_eq!(
            Claude.parse(ok).unwrap(),
            Reply {
                text: "Done".into(),
                session: Some("s1".into())
            }
        );
        let bad = r#"{"is_error":true,"result":"limit reached"}"#;
        assert!(Claude.parse(bad).unwrap_err().to_string().contains("limit"));
        assert!(Claude.parse("").is_err());
    }
}

use super::{Agent, Invocation, Reply, Turn};
use crate::config::{Access, AgentConfig};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

/// Google's Antigravity CLI (`agy`), the home of Gemini.
pub struct Antigravity;

impl Agent for Antigravity {
    fn default_bin(&self) -> &str {
        "agy"
    }

    fn invocation(&self, turn: &Turn, config: &AgentConfig) -> Invocation {
        let mut args: Vec<String> = match turn.access {
            Access::Read => vec!["--mode".into(), "plan".into()],
            Access::Build => vec!["--mode".into(), "auto".into(), "--sandbox".into()],
            Access::Full => vec!["--dangerously-skip-permissions".into()],
        };
        args.extend(["--output-format".into(), "json".into()]);
        if let Some(model) = &config.model {
            args.extend(["--model".into(), model.clone()]);
        }
        if let Some(id) = turn.session {
            args.extend(["--conversation".into(), id.into()]);
        }
        args.extend(config.extra_args.iter().cloned());
        // A message like "--help" must not turn into an option.
        let dash = if turn.prompt.starts_with('-') {
            " "
        } else {
            ""
        };
        args.extend(["-p".into(), format!("{dash}{}", turn.prompt)]);
        Invocation { args, stdin: None }
    }

    fn parse(&self, stdout: &str) -> Result<Reply> {
        #[derive(Deserialize)]
        struct Out {
            conversation_id: Option<String>,
            status: String,
            #[serde(default)]
            response: String,
            error: Option<String>,
        }
        let start = stdout.find('{').context("no answer")?;
        let out: Out = serde_json::from_str(stdout[start..].trim()).context("unexpected answer")?;
        ensure!(
            out.status == "SUCCESS",
            "{}",
            out.error.unwrap_or(out.status)
        );
        Ok(Reply {
            text: out.response,
            session: out.conversation_id.filter(|id| !id.is_empty()),
        })
    }

    fn open_args(&self, session: &str) -> Option<Vec<String>> {
        Some(vec!["--conversation".into(), session.into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::test_turn;

    #[test]
    fn building_is_sandboxed() {
        let inv = Antigravity.invocation(
            &test_turn(Access::Build, Some("c1"), &[]),
            &Default::default(),
        );
        assert_eq!(
            inv.args,
            [
                "--mode",
                "auto",
                "--sandbox",
                "--output-format",
                "json",
                "--conversation",
                "c1",
                "-p",
                "build it"
            ]
        );
    }

    #[test]
    fn reads_the_envelope() {
        let ok = r#"{"conversation_id":"c1","status":"SUCCESS","response":"done\n"}"#;
        assert_eq!(
            Antigravity.parse(ok).unwrap().session.as_deref(),
            Some("c1")
        );
        let bad =
            r#"{"conversation_id":"","status":"ERROR","response":"","error":"unknown model"}"#;
        assert_eq!(
            Antigravity.parse(bad).unwrap_err().to_string(),
            "unknown model"
        );
    }
}

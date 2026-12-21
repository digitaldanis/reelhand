use super::{Agent, Invocation, Reply, Turn};
use crate::config::{Access, AgentConfig};
use anyhow::{Result, bail};
use serde_json::Value;

pub struct Codex;

impl Agent for Codex {
    fn default_bin(&self) -> &str {
        "codex"
    }

    fn invocation(&self, turn: &Turn, config: &AgentConfig) -> Invocation {
        let sandbox = match turn.access {
            Access::Read => "read-only",
            Access::Build => "workspace-write",
            Access::Full => "danger-full-access",
        };
        // Sandbox options have to come before `resume`.
        let mut args: Vec<String> = ["exec", "--skip-git-repo-check", "--sandbox", sandbox]
            .map(String::from)
            .into();
        if let Some(model) = &config.model {
            args.extend(["--model".into(), model.clone()]);
        }
        args.extend(config.extra_args.iter().cloned());
        if turn.session.is_some() {
            args.push("resume".into());
        }
        for image in turn.images {
            args.extend(["--image".into(), image.display().to_string()]);
        }
        args.push("--json".into());
        args.extend(turn.session.map(String::from));
        args.push("-".into());
        Invocation {
            args,
            stdin: Some(turn.prompt.into()),
        }
    }

    fn parse(&self, stdout: &str) -> Result<Reply> {
        let (mut text, mut session, mut error) = (None, None, None);
        for line in stdout.lines() {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("thread.started") => {
                    session = event["thread_id"].as_str().map(String::from);
                }
                Some("item.completed") if event["item"]["type"] == "agent_message" => {
                    text = event["item"]["text"].as_str().map(String::from);
                }
                Some("turn.failed") => {
                    error = event["error"]["message"].as_str().map(String::from);
                }
                // Also used for reconnects, so it only counts without an answer.
                Some("error") if error.is_none() => {
                    error = event["message"].as_str().map(String::from);
                }
                _ => {}
            }
        }
        match (text, error) {
            (Some(text), _) => Ok(Reply { text, session }),
            (None, Some(error)) => bail!(error),
            (None, None) => bail!("no answer"),
        }
    }

    fn open_args(&self, session: &str) -> Option<Vec<String>> {
        Some(vec!["resume".into(), session.into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::test_turn;

    #[test]
    fn sandbox_comes_before_resume() {
        let images = ["/work/01.jpg".into()];
        let inv = Codex.invocation(
            &test_turn(Access::Build, Some("t1"), &images),
            &Default::default(),
        );
        assert_eq!(
            inv.args,
            [
                "exec",
                "--skip-git-repo-check",
                "--sandbox",
                "workspace-write",
                "resume",
                "--image",
                "/work/01.jpg",
                "--json",
                "t1",
                "-"
            ]
        );
    }

    #[test]
    fn takes_the_last_message() {
        let out = r#"{"type":"thread.started","thread_id":"t1"}
{"type":"item.completed","item":{"type":"agent_message","text":"working"}}
{"type":"error","message":"reconnecting"}
{"type":"item.completed","item":{"type":"agent_message","text":"done"}}
{"type":"turn.completed"}"#;
        assert_eq!(
            Codex.parse(out).unwrap(),
            Reply {
                text: "done".into(),
                session: Some("t1".into())
            }
        );
        let failed = r#"{"type":"turn.failed","error":{"message":"not signed in"}}"#;
        assert_eq!(
            Codex.parse(failed).unwrap_err().to_string(),
            "not signed in"
        );
    }
}

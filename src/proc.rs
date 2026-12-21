//! Runs child processes that can be timed out and stopped as a whole tree.

use crate::config::SECRET_ENV;
use anyhow::{Context, Result, bail};
use std::{
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

const MAX_OUTPUT: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum Interrupted {
    Stopped,
    TimedOut,
}

impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Stopped => "stopped",
            Self::TimedOut => "timed out",
        })
    }
}
impl std::error::Error for Interrupted {}

/// Takes the whole process group down, whatever happens to us.
struct Group(Option<u32>);

impl Group {
    fn signal(&self, signal: i32) {
        #[cfg(unix)]
        if let Some(pid) = self.0 {
            // SAFETY: plain syscall. The child was started as leader of its
            // own group, so this can never hit our own processes.
            unsafe { libc::killpg(pid as i32, signal) };
        }
        #[cfg(not(unix))]
        let _ = signal;
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGKILL);
    }
}

pub async fn run(
    mut cmd: Command,
    stdin: Option<String>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Output> {
    let program = cmd.as_std().get_program().to_string_lossy().into_owned();
    for name in SECRET_ENV {
        cmd.env_remove(name);
    }
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("could not start `{program}`"))?;
    let group = Group(child.id());

    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // On its own task: a child that talks before it reads must not block us.
        tokio::spawn(async move {
            let _ = pipe.write_all(text.as_bytes()).await;
        });
    }
    let (stdout, out_task) = collect(child.stdout.take());
    let (stderr, err_task) = collect(child.stderr.take());

    let ended = tokio::select! {
        status = child.wait() => Ok(status?),
        _ = cancel.cancelled() => Err(Interrupted::Stopped),
        _ = tokio::time::sleep(timeout) => Err(Interrupted::TimedOut),
    };
    let status = match ended {
        Ok(status) => status,
        Err(reason) => {
            #[cfg(unix)]
            group.signal(libc::SIGTERM);
            let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            bail!(reason);
        }
    };
    // A forgotten background process may keep the pipes open. Do not wait for it.
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = out_task.await;
        let _ = err_task.await;
    })
    .await;
    drop(group);
    Ok(Output {
        success: status.success(),
        stdout: text(&stdout),
        stderr: text(&stderr),
    })
}

type Shared = Arc<Mutex<Vec<u8>>>;

fn text(buffer: &Shared) -> String {
    String::from_utf8_lossy(&buffer.lock().unwrap_or_else(|e| e.into_inner())).into_owned()
}

fn collect(pipe: Option<impl AsyncRead + Unpin + Send + 'static>) -> (Shared, JoinHandle<()>) {
    let buffer = Shared::default();
    let sink = buffer.clone();
    let task = tokio::spawn(async move {
        let Some(mut pipe) = pipe else { return };
        let mut chunk = vec![0; 16 * 1024];
        while let Ok(n) = pipe.read(&mut chunk).await {
            if n == 0 {
                break;
            }
            let mut sink = sink.lock().unwrap_or_else(|e| e.into_inner());
            if sink.len() + n <= MAX_OUTPUT {
                sink.extend_from_slice(&chunk[..n]);
            }
        }
    });
    (buffer, task)
}

/// The last bit of an error output, which is where the reason usually is.
pub fn tail(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    let skip = text.chars().count().saturating_sub(max_chars);
    text.chars().skip(skip).collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Instant;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }

    #[tokio::test]
    async fn passes_stdin_and_collects_output() {
        let big = "x".repeat(500_000);
        let out = run(
            sh("cat; echo oops >&2"),
            Some(big.clone()),
            Duration::from_secs(20),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(out.success);
        assert_eq!(out.stdout, big);
        assert_eq!(out.stderr.trim(), "oops");
    }

    #[tokio::test]
    async fn stopping_kills_grandchildren_too() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("alive");
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            stop.cancel();
        });
        let script = format!("(sleep 2; touch '{}') & wait", marker.display());
        let error = run(sh(&script), None, Duration::from_secs(20), &cancel)
            .await
            .unwrap_err();
        assert!(matches!(error.downcast_ref(), Some(Interrupted::Stopped)));
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn a_leftover_server_does_not_block_the_answer() {
        let start = Instant::now();
        let out = run(
            sh("sleep 60 & echo done"),
            None,
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(out.stdout.trim(), "done");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn slow_programs_time_out() {
        let error = run(
            sh("sleep 60"),
            None,
            Duration::from_millis(200),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error.downcast_ref(), Some(Interrupted::TimedOut)));
    }
}

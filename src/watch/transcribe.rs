//! Speech to text, either with whisper.cpp or an OpenAI-compatible API.

use super::ffmpeg;
use crate::{
    config::{Config, Secrets, TranscribeMode},
    proc::{self, tail},
};
use anyhow::{Context, Result, ensure};
use reqwest::multipart::{Form, Part};
use std::{fs, path::Path, time::Duration};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

const TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Writes `transcript.txt`. Returns false if there is nothing to read.
pub async fn run(
    file: &Path,
    dir: &Path,
    config: &Config,
    secrets: &Secrets,
    http: &reqwest::Client,
) -> Result<bool> {
    let name = match config.transcribe.mode {
        TranscribeMode::Off => return Ok(false),
        TranscribeMode::Local => "audio.wav",
        TranscribeMode::Api => "audio.m4a",
    };
    let audio = dir.join(name);
    let result = async {
        ffmpeg([
            "-protocol_whitelist".into(),
            "file".into(),
            "-i".into(),
            file.into(),
            "-vn".into(),
            "-ac".into(),
            "1".into(),
            "-ar".into(),
            "16000".into(),
            audio.clone().into(),
        ])
        .await?;
        match config.transcribe.mode {
            TranscribeMode::Local => local(&audio, dir, config).await,
            _ => api(&audio, config, secrets, http).await,
        }
    }
    .await;
    let _ = fs::remove_file(&audio);
    let text = result?;
    if text.trim().is_empty() {
        return Ok(false);
    }
    fs::write(dir.join("transcript.txt"), text)?;
    Ok(true)
}

async fn local(audio: &Path, dir: &Path, config: &Config) -> Result<String> {
    let t = &config.transcribe;
    ensure!(!t.model_path.is_empty(), "transcribe.model_path is not set");
    let out_base = dir.join("whisper");
    let mut cmd = Command::new(proc::program(&t.command));
    cmd.args([
        "-m",
        &t.model_path,
        "-l",
        &t.language,
        "-np",
        "-otxt",
        "-of",
    ])
    .arg(&out_base)
    .arg("-f")
    .arg(audio);
    let out = proc::run(cmd, None, TIMEOUT, &CancellationToken::new()).await?;
    ensure!(out.success, "{}: {}", t.command, tail(&out.stderr, 300));
    let file = out_base.with_extension("txt");
    let text = fs::read_to_string(&file).context("whisper wrote no text")?;
    let _ = fs::remove_file(file);
    Ok(text)
}

async fn api(
    audio: &Path,
    config: &Config,
    secrets: &Secrets,
    http: &reqwest::Client,
) -> Result<String> {
    let t = &config.transcribe;
    let mut form = Form::new()
        .text("model", t.api_model.clone())
        .text("response_format", "text")
        .part("file", Part::bytes(fs::read(audio)?).file_name("audio.m4a"));
    if t.language != "auto" {
        form = form.text("language", t.language.clone());
    }
    let mut request = http
        .post(format!(
            "{}/audio/transcriptions",
            t.api_url.trim_end_matches('/')
        ))
        .timeout(TIMEOUT)
        .multipart(form);
    if let Some(key) = &secrets.transcribe_api_key {
        request = request.bearer_auth(key);
    }
    Ok(request.send().await?.error_for_status()?.text().await?)
}

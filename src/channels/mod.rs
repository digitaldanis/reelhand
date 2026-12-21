//! Places where you can send things to your agent.

pub mod instagram;
pub mod local;
pub mod telegram;

use crate::model::{ChannelKind, Incoming};
use anyhow::{Result, bail};
use async_trait::async_trait;
use std::{path::Path, sync::Arc};
use tokio::sync::mpsc;

#[async_trait]
pub trait Channel: Send + Sync {
    fn kind(&self) -> ChannelKind;

    /// Delivers messages until something is broken for good.
    async fn listen(self: Arc<Self>, tx: mpsc::Sender<Incoming>) -> Result<()>;

    /// Returns the ids of the messages that were sent.
    async fn send_text(&self, to: &str, text: &str) -> Result<Vec<String>>;

    async fn send_file(&self, _to: &str, _file: &Path) -> Result<()> {
        bail!("this channel cannot send files")
    }

    fn can_send_files(&self) -> bool {
        false
    }

    async fn typing(&self, _to: &str) {}

    async fn fetch(&self, _handle: &str, _file: &Path, _max_bytes: u64) -> Result<()> {
        bail!("this channel cannot fetch files")
    }
}

/// Cuts a long answer into messages, preferably between paragraphs or words.
pub fn split_message(text: &str, limit: usize, size: fn(&str) -> usize) -> Vec<String> {
    let mut parts = vec![];
    let mut rest = text.trim();
    while size(rest) > limit {
        let mut end = 0;
        let mut used = 0;
        for (i, c) in rest.char_indices() {
            used += size(c.encode_utf8(&mut [0; 4]));
            if used > limit {
                break;
            }
            end = i + c.len_utf8();
        }
        let head = &rest[..end];
        let cut = ["\n\n", "\n", " "]
            .iter()
            .filter_map(|sep| head.rfind(sep))
            .find(|cut| *cut > end / 2)
            .unwrap_or(end);
        parts.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        parts.push(rest.into());
    }
    parts
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_answers_are_cut_at_words_and_nothing_gets_lost() {
        let text = "größer 🎬 schneller ".repeat(400);
        for (limit, size) in [(1000, str::len as fn(&str) -> usize), (4096, utf16_len)] {
            let parts = split_message(&text, limit, size);
            assert!(parts.len() > 1);
            assert!(parts.iter().all(|p| size(p) <= limit && !p.is_empty()));
            assert_eq!(parts.join(" "), text.trim());
        }
    }

    #[test]
    fn text_without_spaces_still_ends() {
        let parts = split_message(&"ü".repeat(1500), 1000, str::len);
        assert_eq!(parts.concat(), "ü".repeat(1500));
        assert!(split_message("  ", 10, str::len).is_empty());
    }
}

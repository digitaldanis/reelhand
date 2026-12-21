//! The terminal as a channel, for `reelhand try`.

use super::Channel;
use crate::model::{ChannelKind, Incoming};
use anyhow::Result;
use async_trait::async_trait;
use std::{path::Path, sync::Arc};
use tokio::sync::mpsc;

pub struct Local;

#[async_trait]
impl Channel for Local {
    fn kind(&self) -> ChannelKind {
        ChannelKind::Local
    }
    async fn listen(self: Arc<Self>, _tx: mpsc::Sender<Incoming>) -> Result<()> {
        Ok(())
    }
    async fn send_text(&self, _to: &str, text: &str) -> Result<Vec<String>> {
        println!("\n{text}");
        Ok(vec![])
    }
    async fn send_file(&self, _to: &str, file: &Path) -> Result<()> {
        println!("📎 {}", file.display());
        Ok(())
    }
    fn can_send_files(&self) -> bool {
        true
    }
}

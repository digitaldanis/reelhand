//! Reelhand: send a reel, get it for real.
//!
//! ```text
//! channel ──▶ engine ──▶ watch (download, frames, transcript)
//!    ▲           │
//!    └── answer ─┴─────▶ agent (Claude Code, Codex, Antigravity, …)
//! ```

pub mod agents;
pub mod channels;
pub mod config;
pub mod engine;
pub mod model;
pub mod pairing;
pub mod proc;
mod prompt;
pub mod store;
mod text;
pub mod watch;

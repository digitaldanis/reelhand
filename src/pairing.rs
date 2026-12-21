//! Nobody can talk to your agent until you hand them a one-time code.

use crate::config::{Paths, write_private};
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

const VALID_MINUTES: i64 = 15;
/// Wrong guesses, over all senders, before the code is thrown away.
const MAX_ATTEMPTS: u32 = 10;

#[derive(Serialize, Deserialize)]
struct Pairing {
    code: String,
    expires: DateTime<Utc>,
    attempts: u32,
}

/// Creates a new code; an older one stops working.
pub fn create(paths: &Paths) -> Result<String> {
    let raw = uuid::Uuid::new_v4().simple().to_string().to_uppercase();
    // The first digits of a v4 UUID are all random.
    let code = format!("{}-{}", &raw[..4], &raw[4..8]);
    save(
        paths,
        &Pairing {
            code: code.clone(),
            expires: Utc::now() + Duration::minutes(VALID_MINUTES),
            attempts: 0,
        },
    )?;
    Ok(code)
}

fn save(paths: &Paths, pairing: &Pairing) -> Result<()> {
    write_private(&paths.pairing(), &serde_json::to_vec(pairing)?)
}

fn looks_like_code(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 9
        && b[4] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || c.is_ascii_hexdigit())
}

/// Checks a message from a stranger. A correct code works exactly once.
pub fn redeem(paths: &Paths, text: &str) -> Result<bool> {
    let text = text.trim().trim_start_matches("/start").trim();
    if !looks_like_code(text) {
        return Ok(false);
    }
    let Ok(data) = std::fs::read(paths.pairing()) else {
        return Ok(false);
    };
    let mut pairing: Pairing = serde_json::from_slice(&data)?;
    let correct = text.eq_ignore_ascii_case(&pairing.code) && Utc::now() < pairing.expires;
    pairing.attempts += 1;
    if correct || pairing.attempts >= MAX_ATTEMPTS || Utc::now() >= pairing.expires {
        std::fs::remove_file(paths.pairing())?;
    } else {
        save(paths, &pairing)?;
    }
    Ok(correct)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_dir: dir.path().into(),
            data_dir: dir.path().join("data"),
        };
        (dir, paths)
    }

    #[test]
    fn a_code_works_once() {
        let (_dir, p) = paths();
        let code = create(&p).unwrap();
        assert!(!redeem(&p, "hello").unwrap());
        assert!(redeem(&p, &format!("/start {}", code.to_lowercase())).unwrap());
        assert!(!redeem(&p, &code).unwrap());
    }

    #[test]
    fn guessing_burns_the_code() {
        let (_dir, p) = paths();
        let code = create(&p).unwrap();
        let wrong = if code == "0000-0000" {
            "0000-0001"
        } else {
            "0000-0000"
        };
        for _ in 0..MAX_ATTEMPTS {
            assert!(!redeem(&p, wrong).unwrap());
        }
        assert!(!redeem(&p, &code).unwrap());
    }
}

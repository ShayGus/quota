//! The one-time code that pairs a phone, and the key a paired phone keeps.

use chrono::{DateTime, Duration, Utc};
use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};

/// How long a code works. Long enough to walk to a phone and type it.
const CODE_LIFETIME_MINUTES: i64 = 10;
/// How many wrong codes end a pairing: five guesses at 100,000,000 codes.
const MAX_ATTEMPTS: u8 = 5;
const CODE_DIGITS: usize = 8;
const CODE_COUNT: u32 = 100_000_000;

/// The system's random source refused to answer.
#[derive(Debug, thiserror::Error)]
#[error("the system random source is unavailable")]
pub(super) struct NoRandomness;

/// The code now waiting for a phone, if any. Only one waits at a time.
#[derive(Debug, Default)]
pub(super) struct Pairing {
    waiting: Option<Waiting>,
}

struct Waiting {
    code_hash: String,
    expires_at: DateTime<Utc>,
    attempts_left: u8,
}

impl std::fmt::Debug for Waiting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Eight digits are few enough to find from their hash, so the hash is
        // not printed either.
        f.debug_struct("Waiting")
            .field("expires_at", &self.expires_at)
            .field("attempts_left", &self.attempts_left)
            .finish_non_exhaustive()
    }
}

impl Pairing {
    /// Issues a fresh code, which replaces any code still waiting.
    pub(super) fn start(
        &mut self,
        now: DateTime<Utc>,
    ) -> Result<(String, DateTime<Utc>), NoRandomness> {
        let code = new_code()?;
        let expires_at = now + Duration::minutes(CODE_LIFETIME_MINUTES);
        self.waiting = Some(Waiting {
            code_hash: hash(&code),
            expires_at,
            attempts_left: MAX_ATTEMPTS,
        });
        Ok((code, expires_at))
    }

    /// Withdraws the waiting code.
    pub(super) fn cancel(&mut self) {
        self.waiting = None;
    }

    /// When the waiting code runs out, or `None` when no code can be used.
    pub(super) fn expires_at(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.waiting
            .as_ref()
            .map(|waiting| waiting.expires_at)
            .filter(|expires_at| *expires_at > now)
    }

    /// Uses up the code when `typed` is right. A wrong one costs an attempt,
    /// and the last wrong one, like the expiry, ends the pairing.
    pub(super) fn redeem(&mut self, typed: &str, now: DateTime<Utc>) -> bool {
        let Some(mut waiting) = self.waiting.take() else {
            return false;
        };
        if waiting.expires_at <= now {
            return false;
        }
        if hash(typed) == waiting.code_hash {
            return true;
        }
        waiting.attempts_left = waiting.attempts_left.saturating_sub(1);
        if waiting.attempts_left > 0 {
            self.waiting = Some(waiting);
        }
        false
    }
}

/// Eight uniformly random digits.
fn new_code() -> Result<String, NoRandomness> {
    // Values past the last whole multiple would make the low codes likelier.
    let limit = u32::MAX - u32::MAX % CODE_COUNT;
    loop {
        let value = u32::from_le_bytes(random()?);
        if value < limit {
            return Ok(format!("{:0CODE_DIGITS$}", value % CODE_COUNT));
        }
    }
}

/// A new phone key: 256 random bits as lowercase hexadecimal.
pub(super) fn new_key() -> Result<String, NoRandomness> {
    Ok(hex(&random::<32>()?))
}

/// The SHA-256 of a phone key or a code, as lowercase hexadecimal.
pub(super) fn hash(secret: &str) -> String {
    hex(digest(&SHA256, secret.as_bytes()).as_ref())
}

fn random<const N: usize>() -> Result<[u8; N], NoRandomness> {
    let mut bytes = [0_u8; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| NoRandomness)?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a `String` cannot fail.
        let _infallible = write!(text, "{byte:02x}");
        text
    })
}

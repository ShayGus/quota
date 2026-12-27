//! Whether the page really answers at the address a phone would open.

use std::time::Duration;

use quota_contracts::PhoneProblem;
use reqwest::header::HOST;
use reqwest::redirect::Policy;
use serde::Deserialize;

use super::tailscale::Tailscale;

/// The first visit waits while Tailscale fetches the name's certificate.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long one try may take, the certificate included.
const ONE_TRY: Duration = Duration::from_secs(20);
const BETWEEN_TRIES: Duration = Duration::from_secs(1);
/// The page's refusals are a few bytes. A longer answer is not one of them.
const LONGEST_REFUSAL: u64 = 256;

/// How the page's private address is set up and tried.
#[derive(Clone, Debug)]
pub(super) struct Reach {
    pub(super) tailscale: Tailscale,
    /// Where requests for the address are sent instead, by tests alone.
    pub(super) door: Option<String>,
    pub(super) patience: Duration,
}

impl Default for Reach {
    fn default() -> Self {
        let reach = Self {
            tailscale: Tailscale::default(),
            door: None,
            patience: PATIENCE,
        };
        #[cfg(feature = "sample-data")]
        let reach = stand_in::apply(reach);
        reach
    }
}

impl Reach {
    /// Opens `address` the way a phone would, until the page itself answers.
    pub(super) async fn answers(&self, address: &str) -> bool {
        quota_providers::install_crypto_provider();
        let client = reqwest::Client::builder()
            // The answer must come over the private network, not from a proxy.
            .no_proxy()
            .redirect(Policy::none())
            .timeout(ONE_TRY)
            .build();
        let Ok(client) = client else {
            return false;
        };
        let origin = self
            .door
            .clone()
            .unwrap_or_else(|| format!("https://{address}"));
        let url = format!("{origin}/api/snapshot");
        let tries = async {
            while !is_the_page(client.get(&url).header(HOST, address)).await {
                tokio::time::sleep(BETWEEN_TRIES).await;
            }
        };
        tokio::time::timeout(self.patience, tries).await.is_ok()
    }
}

/// Whether the answer is the page's own refusal of a visitor with no key.
async fn is_the_page(request: reqwest::RequestBuilder) -> bool {
    #[derive(Deserialize)]
    struct Refusal {
        error: String,
    }
    let Ok(answer) = request.send().await else {
        return false;
    };
    let status = answer.status().as_u16();
    if answer
        .content_length()
        .is_none_or(|length| length > LONGEST_REFUSAL)
    {
        return false;
    }
    let Ok(body) = answer.bytes().await else {
        return false;
    };
    serde_json::from_slice::<Refusal>(&body).is_ok_and(|refusal| {
        matches!(
            (status, refusal.error.as_str()),
            (401, "unpaired") | (403, "other_login")
        )
    })
}

pub(super) fn public() -> PhoneProblem {
    unusable(
        "This computer's address is public through Tailscale Funnel, so Quota will not use it.",
    )
}

pub(super) fn ports_taken() -> PhoneProblem {
    unusable(
        "Other programs already use ports 443 and 8443 in Tailscale, so Quota left them alone.",
    )
}

pub(super) fn no_answer() -> PhoneProblem {
    unusable("This computer's address does not answer yet. A new one can take a few minutes.")
}

pub(super) fn unusable(reason: &str) -> PhoneProblem {
    PhoneProblem::NoAddress {
        reason: reason.to_owned(),
    }
}

#[cfg(feature = "sample-data")]
pub use stand_in::retarget_for_tests;

/// A test-only way to put a stand-in where the Tailscale program is.
///
/// Compiled only with the `sample-data` feature, which no release builds.
#[cfg(feature = "sample-data")]
mod stand_in {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use super::{Reach, Tailscale};

    static CHOSEN: OnceLock<(PathBuf, Option<String>)> = OnceLock::new();

    /// Uses `program` as Tailscale, and sends requests for the address it gives
    /// to `door`, for the real-app suite only. The first call wins.
    pub fn retarget_for_tests(program: PathBuf, door: Option<String>) {
        if CHOSEN.set((program, door)).is_err() {
            tracing::debug!("the stand-in for Tailscale was already set");
        }
    }

    pub(super) fn apply(mut reach: Reach) -> Reach {
        if let Some((program, door)) = CHOSEN.get() {
            reach.tailscale = Tailscale::At(program.clone());
            reach.door.clone_from(door);
        }
        reach
    }
}

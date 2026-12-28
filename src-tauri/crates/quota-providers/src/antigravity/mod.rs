//! The Google Antigravity adapter: the usage limits of a Google AI plan in
//! Antigravity.
//!
//! Google documents `agy usage --json`, a command of Antigravity's own
//! program, for scripts. Quota runs that program and reads its answer. The
//! program signs in to Google and keeps the sign-in; Quota never opens, copies
//! or renews it.
//!
//! The answer names no account and no plan, so Quota claims neither: the person
//! names the account.

mod home;
mod mapping;
mod places;
mod run;
mod version;
pub(crate) mod wire;

use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;
pub(crate) use mapping::decode;
use quota_core::ports::{
    ClientProblem, ConnectionBinding, DiscoveredAccount, FetchOutcome, ProviderAdapter,
    ProviderError, ProviderFuture, ReadContext,
};
use quota_domain::account::{
    AccountCardinality, ConnectionState, CredentialOwnership, VerifiedIdentity,
};
use quota_domain::polling::{FixedIntervalPolicy, PollingStrategy, ProviderPollingPolicy};
use quota_domain::provider::{ProviderCapabilities, ProviderId};
use quota_domain::quota::window::SourceKind;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::credentials::process_lookup;
use crate::platform::{self, Lookup};
use crate::{decode as decoding, keyed};

use home::{EmptyHome, Home};
use places::Places;

/// The program's name, as a person types it.
const PROGRAM: &str = "agy";

/// The shortest interval between reads. Each one starts a whole program.
const MINIMUM_SECONDS: u32 = 900;

/// How much longer than a web request the host waits for one read.
const HELPER_SECONDS: u32 = 30;

/// How long one read may take, its place in the queue included. It is shorter
/// than the host's own limit, so the program is ended here, in order, rather
/// than by the host dropping the read.
const RUN_LIMIT: Duration = Duration::from_secs(25);

/// The pool every reading belongs to: the report names no account, and the
/// program keeps one sign-in.
const POOL_SEED: &str = "agy";

/// The adapter for Google Antigravity.
#[derive(Debug)]
pub(crate) struct AntigravityAdapter {
    /// Where to look, when a test decides it. Otherwise the process
    /// environment is read again on each run, so a new install is found.
    places: Option<Places>,
    limit: Duration,
    /// Held for a whole read, so two runs never overlap.
    turn: Mutex<()>,
}

impl AntigravityAdapter {
    /// Builds the adapter over this computer's own places.
    pub(crate) fn new() -> Self {
        Self {
            places: None,
            limit: RUN_LIMIT,
            turn: Mutex::new(()),
        }
    }

    /// Builds the adapter over other places, with another time limit.
    #[cfg(feature = "test-fixtures")]
    pub(crate) fn within(lookup: Lookup<'_>, limit: Duration) -> Self {
        Self {
            places: Some(Places::of(platform::system(), lookup)),
            limit,
            turn: Mutex::new(()),
        }
    }

    fn places(&self) -> Places {
        let lookup: Lookup<'_> = &process_lookup;
        self.places
            .clone()
            .unwrap_or_else(|| Places::of(platform::system(), lookup))
    }

    /// The limits, from one run of the program at a time.
    async fn usage(&self) -> Result<wire::Report, ProviderError> {
        self.with_program(async |program, places, home, limit| {
            let answer = report(program, Home::Empty(home), limit).await;
            match (answer, places.home_with_sign_in_file()) {
                // The empty home hides a sign-in the program keeps in a file.
                // It is found by running in the person's own home, never by
                // Quota opening the file.
                (
                    Err(ProviderError::Client {
                        problem: ClientProblem::SignedOut,
                        ..
                    }),
                    Some(person),
                ) => {
                    let home = Home::Person {
                        start: home,
                        home: person,
                    };
                    report(program, home, limit).await
                }
                (answer, _) => answer,
            }
        })
        .await
    }

    /// Finds the program, checks its version, and runs `work` with it alone in
    /// an empty home that is removed afterwards.
    async fn with_program<T>(
        &self,
        work: impl AsyncFnOnce(&Path, &Places, &EmptyHome, Instant) -> Result<T, ProviderError>,
    ) -> Result<T, ProviderError> {
        let limit = Instant::now() + self.limit;
        let places = self.places();
        let program = places
            .program(Path::is_file)
            .ok_or_else(|| problem(ClientProblem::Missing))?;
        let _turn = tokio::time::timeout_at(limit, self.turn.lock())
            .await
            .map_err(|_| problem(ClientProblem::TimedOut))?;
        let home = EmptyHome::create(&places).await?;
        let answer = async {
            version::check(&program, &home, limit).await?;
            work(&program, &places, &home, limit).await
        }
        .await;
        home.remove().await;
        answer
    }

    #[tracing::instrument(
        skip_all,
        fields(provider = ProviderId::Antigravity.as_str(), connection = %binding.connection_id)
    )]
    async fn read(&self, binding: &ConnectionBinding) -> Result<FetchOutcome, ProviderError> {
        decoding::ensure_binding(binding, ProviderId::Antigravity, None, None)?;
        let report = self.usage().await?;
        let pool = decoding::pool_id(ProviderId::Antigravity, POOL_SEED);
        let decoded = mapping::decode(&report, &pool, Timestamp::now())?;
        Ok(decoded.into_outcome(identity()))
    }
}

/// Asks the program for its usage report once.
async fn report(
    program: &Path,
    home: Home<'_>,
    limit: Instant,
) -> Result<wire::Report, ProviderError> {
    let finished = run::run(program, &["usage", "--json"], home, limit).await?;
    wire::Report::read(&finished)
}

/// A failure of the program itself, rather than of Google's answer.
const fn problem(problem: ClientProblem) -> ProviderError {
    ProviderError::Client {
        program: PROGRAM,
        problem,
    }
}

/// What the person confirms: that a sign-in answered, and nothing about whose.
fn identity() -> VerifiedIdentity {
    VerifiedIdentity {
        principal_label: "Antigravity sign-in".to_owned(),
        workspace_label: None,
        plan_label: None,
        source: SourceKind::DocumentedCliProtocol,
    }
}

impl ProviderAdapter for AntigravityAdapter {
    fn provider_id(&self) -> ProviderId {
        ProviderId::Antigravity
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            provider_id: ProviderId::Antigravity,
            cardinality: AccountCardinality::SingleProfile,
            supports_app_owned_authorization: false,
            supports_external_profile: true,
            reports_monthly_window: false,
            minimum_interval_seconds: MINIMUM_SECONDS,
        }
    }

    fn policy(&self) -> ProviderPollingPolicy {
        let mut policy = keyed::policy(ProviderId::Antigravity);
        policy.strategy = PollingStrategy::FixedInterval(FixedIntervalPolicy {
            visible_seconds: MINIMUM_SECONDS,
            background_seconds: MINIMUM_SECONDS,
            battery_saver_seconds: 2 * MINIMUM_SECONDS,
            minimum_seconds: MINIMUM_SECONDS,
        });
        policy.helper_timeout_seconds = HELPER_SECONDS;
        policy
    }

    /// Finds a program Quota can use. Whether it is signed in is left to the
    /// first reading, so adding an account asks Google once rather than twice.
    fn discover_accounts(
        &self,
    ) -> ProviderFuture<'_, Result<Vec<DiscoveredAccount>, ProviderError>> {
        Box::pin(async move {
            self.with_program(async |_, _, _, _| Ok(())).await?;
            Ok(vec![DiscoveredAccount {
                principal_id: None,
                workspace_id: None,
                entitlement_id: None,
                profile_label: None,
                pool_id: decoding::pool_id(ProviderId::Antigravity, POOL_SEED),
                identity: identity(),
                cardinality: AccountCardinality::SingleProfile,
                credential_ownership: CredentialOwnership::ExternalClient,
                state: ConnectionState::Connecting,
                nickname: "Antigravity".to_owned(),
            }])
        })
    }

    fn read_quota(
        &self,
        binding: &ConnectionBinding,
        _context: ReadContext,
    ) -> ProviderFuture<'_, Result<FetchOutcome, ProviderError>> {
        let binding = binding.clone();
        Box::pin(async move { self.read(&binding).await })
    }
}

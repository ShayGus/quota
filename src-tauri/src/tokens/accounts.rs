//! Asking providers for the tokens they counted themselves.

use jiff::{SignedDuration, Timestamp};
use quota_contracts::CommandError;
use quota_contracts::commands::PastedCredential;
use quota_core::ports::{ConnectionBinding, ProviderError, ReadContext, Secret};
use quota_domain::ids::{AccountId, ConnectionAttemptId, ConnectionId};
use quota_domain::provider::ProviderId;
use quota_domain::tokens::{AccountTokens, TokenProblem, TokenScope};

use super::{TokenService, invalid, persistence};

/// How long one account's counts stand before they are asked for again. No
/// provider here counts more often than a day at a time.
const EVERY: SignedDuration = SignedDuration::from_hours(1);

/// The deadline of one request.
const LIMIT: SignedDuration = SignedDuration::from_secs(10);

/// How the last request for one account went.
#[derive(Clone, Copy)]
pub(super) struct Attempt {
    pub(super) problem: Option<TokenProblem>,
    next_at: Timestamp,
}

/// Whether a provider's tokens need a key other than the account's own.
pub(super) const fn takes_key(provider: ProviderId) -> bool {
    matches!(provider, ProviderId::Openrouter)
}

/// The credential store entry of an account's token key, beside its own.
fn key_entry(connection: &ConnectionId) -> Option<ConnectionId> {
    ConnectionId::new(format!("{connection}-activity")).ok()
}

struct Asked {
    account: AccountId,
    binding: ConnectionBinding,
}

impl TokenService {
    /// Asks every account that is due.
    pub(super) async fn ask_accounts(&self) {
        if self.paused().await {
            return;
        }
        let now = self.parts.clock.now();
        let asked: Vec<Asked> = self
            .parts
            .registry
            .read()
            .await
            .iter()
            .filter(|account| account.stored.monitoring_enabled)
            .map(|account| Asked {
                account: account.account_id().clone(),
                binding: account.binding.clone(),
            })
            .collect();
        let kept = self.parts.repository.accounts().await.unwrap_or_default();
        for Asked { account, binding } in asked {
            let next_at = self
                .looked
                .read()
                .await
                .accounts
                .get(&account)
                .map(|attempt| attempt.next_at)
                .or_else(|| {
                    let kept = kept.iter().find(|kept| kept.account_id == account)?;
                    Some(kept.read_at + EVERY)
                });
            if next_at.is_none_or(|next_at| next_at <= now) {
                self.ask(&account, &binding, now).await;
            }
        }
    }

    async fn ask(&self, account: &AccountId, binding: &ConnectionBinding, now: Timestamp) {
        let attempt = match self.answer(account, binding, now).await {
            Ok(tokens) => {
                if let Some(tokens) = tokens {
                    self.keep_account(account, &tokens, now).await;
                }
                Attempt {
                    problem: None,
                    next_at: now + EVERY,
                }
            }
            Err(error) => failed(binding.provider_id, &error, now),
        };
        self.note_problem(account, attempt).await;
    }

    async fn keep_account(&self, account: &AccountId, tokens: &AccountTokens, now: Timestamp) {
        let saved = self.parts.repository.save_account(account, tokens, now);
        if let Err(error) = saved.await {
            tracing::warn!(owner = %error.owner, "an account's token counts could not be saved");
        }
    }

    async fn answer(
        &self,
        account: &AccountId,
        binding: &ConnectionBinding,
        now: Timestamp,
    ) -> Result<Option<AccountTokens>, ProviderError> {
        let Some(adapter) = self.parts.providers.provider(binding.provider_id) else {
            return Ok(None);
        };
        if !takes_key(binding.provider_id) {
            return adapter.read_tokens(binding, context(now)).await;
        }
        let unavailable = || ProviderError::Transient {
            detail: "the token key could not be read".to_owned(),
        };
        let scopes = self.parts.repository.key_scopes().await;
        let scopes = scopes.map_err(|_unreadable| unavailable())?;
        let (Some(scope), Some(entry)) = (scopes.get(account), key_entry(&binding.connection_id))
        else {
            return Ok(None);
        };
        let key = self.parts.providers.secrets().read(&entry).await;
        let key = key
            .map_err(|_unreadable| unavailable())?
            .ok_or(ProviderError::Authentication)?;
        adapter
            .read_tokens_with(&key, *scope, context(now))
            .await
            .map(Some)
    }

    pub(super) async fn store_key(
        &self,
        account: &AccountId,
        key: PastedCredential,
        scope: TokenScope,
    ) -> Result<(), CommandError> {
        if key.expose().is_empty() {
            return Err(invalid("key", "Paste the management key."));
        }
        if scope == TokenScope::ThisComputer {
            return Err(invalid("scope", "Say what the key covers."));
        }
        let (connection, provider) = self.connection_of(account).await?;
        let adapter = self
            .parts
            .providers
            .provider(provider)
            .filter(|_| takes_key(provider))
            .ok_or_else(|| invalid("account", "This account's tokens need no key."))?;
        let entry = key_entry(&connection).ok_or(CommandError::AccountNotFound)?;
        let secret = Secret::new(key.expose().to_owned());
        let now = self.parts.clock.now();
        let tokens = adapter
            .read_tokens_with(&secret, scope, context(now))
            .await
            .map_err(|error| CommandError::ProviderRefused {
                reason: refusal(&error).to_owned(),
            })?;
        let _change = self.settings.lock().await;
        self.parts
            .providers
            .secrets()
            .write(&entry, &secret)
            .await
            .map_err(|_unwritable| CommandError::SecureStoreUnavailable)?;
        let repository = &self.parts.repository;
        // Another key may cover less, so its counts never join the last one's.
        repository
            .remove_account(account)
            .await
            .map_err(|error| persistence(&error))?;
        repository
            .save_key_scope(account, scope)
            .await
            .map_err(|error| persistence(&error))?;
        repository
            .save_account(account, &tokens, now)
            .await
            .map_err(|error| persistence(&error))?;
        self.note_problem(
            account,
            Attempt {
                problem: None,
                next_at: now + EVERY,
            },
        )
        .await;
        Ok(())
    }

    pub(super) async fn drop_key(&self, account: &AccountId) -> Result<(), CommandError> {
        let (connection, provider) = self.connection_of(account).await?;
        if !takes_key(provider) {
            return Err(invalid("account", "This account's tokens need no key."));
        }
        let _change = self.settings.lock().await;
        self.forget_key(&connection, provider).await;
        self.parts
            .repository
            .remove_account(account)
            .await
            .map_err(|error| persistence(&error))
    }

    /// Removes a token key from the credential store. An account that is
    /// disconnected calls this once its rows are gone.
    pub(crate) async fn forget_key(&self, connection: &ConnectionId, provider: ProviderId) {
        if takes_key(provider)
            && let Some(entry) = key_entry(connection)
        {
            crate::monitoring::credentials::forget(self.parts.providers.secrets(), entry).await;
        }
    }

    /// Asks for a newly added account now rather than at the next turn.
    pub(crate) fn account_added(&self) {
        self.account_change.notify_one();
    }

    async fn connection_of(
        &self,
        account: &AccountId,
    ) -> Result<(ConnectionId, ProviderId), CommandError> {
        self.parts
            .registry
            .read()
            .await
            .get(account)
            .map(|account| &account.stored.connection)
            .map(|connection| (connection.id.clone(), connection.provider_id))
            .ok_or(CommandError::AccountNotFound)
    }
}

fn context(now: Timestamp) -> ReadContext {
    ReadContext {
        attempt_id: ConnectionAttemptId::generate(),
        deadline: Some(now + LIMIT),
    }
}

fn failed(provider: ProviderId, error: &ProviderError, now: Timestamp) -> Attempt {
    tracing::warn!(
        provider = provider.as_str(),
        code = error.diagnostic_code(),
        "an account's token counts could not be read"
    );
    let next_at = now + EVERY;
    let asked_to_wait = match error {
        ProviderError::RateLimited { retry_after } => *retry_after,
        _ => None,
    };
    Attempt {
        problem: Some(problem(error)),
        next_at: asked_to_wait.map_or(next_at, |until| until.max(next_at)),
    }
}

const fn problem(error: &ProviderError) -> TokenProblem {
    match error {
        ProviderError::Authentication | ProviderError::Authorization => TokenProblem::Refused,
        _ => TokenProblem::Unavailable,
    }
}

const fn refusal(error: &ProviderError) -> &'static str {
    match error {
        ProviderError::Authentication => "OpenRouter does not know this key.",
        ProviderError::Authorization => {
            "This key may not read activity. Use a management key with the activity:read permission."
        }
        ProviderError::RateLimited { .. } => "OpenRouter asked to wait. Try again in a minute.",
        _ => "OpenRouter gave no usable answer. Try again.",
    }
}

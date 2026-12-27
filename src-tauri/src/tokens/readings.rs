//! Turning kept days into what the windows and the phone show.

use quota_core::ports::RepositoryError;
use quota_domain::provider::ProviderId;
use quota_domain::tokens::{
    TokenCounts, TokenDays, TokenLogSource, TokenPeriod, TokenPeriodKind, TokenProblem,
    TokenReading, TokenScope, TokenSource, models, periods,
};

use quota_contracts::tokens::TokenFolderState;

use super::{TokenService, local_day};

impl TokenService {
    /// One reading for each account with counts, in the accounts' own order.
    pub(super) async fn account_readings(&self) -> Result<Vec<TokenReading>, RepositoryError> {
        let kept = self.parts.repository.accounts().await?;
        let mut readings = Vec::with_capacity(kept.len());
        for account in self.parts.registry.read().await.iter() {
            let stored = kept
                .iter()
                .find(|kept| kept.account_id == *account.account_id());
            let source = source_of(account.stored.connection.provider_id);
            let (Some(kept), Some((source, empty))) = (stored, source) else {
                continue;
            };
            let tokens = &kept.tokens;
            let mut periods = periods(&tokens.days, tokens.through, empty);
            periods.extend(tokens.lifetime.map(|total| TokenPeriod {
                kind: TokenPeriodKind::Lifetime,
                counts: TokenCounts::total_only(total),
            }));
            readings.push((
                account.stored.connection_ordinal,
                TokenReading {
                    id: kept.account_id.to_string(),
                    name: Some(account.stored.nickname.clone()),
                    source,
                    scope: tokens.scope,
                    days: TokenDays::Utc,
                    since: tokens.days.iter().map(|day| day.day).min(),
                    through: tokens.through,
                    read_at: Some(kept.read_at),
                    problem: self.problem_of(&kept.account_id).await,
                    periods,
                    models: models(&tokens.days, tokens.through),
                },
            ));
        }
        readings.sort_by_key(|(ordinal, _)| *ordinal);
        Ok(readings.into_iter().map(|(_, reading)| reading).collect())
    }

    /// One reading for each tool whose logs hold counts, while logs are read.
    pub(super) async fn log_readings(&self) -> Result<Vec<TokenReading>, RepositoryError> {
        let settings = self.log_settings().await?;
        let looked = self.looked.read().await;
        if !settings.enabled {
            return Ok(Vec::new());
        }
        let mut readings = Vec::new();
        for tool in TokenLogSource::ALL {
            let days = self.parts.repository.log_days(tool).await?;
            let kept = || days.iter().map(|day| day.day);
            let (Some(since), Some(last)) = (kept().min(), kept().max()) else {
                continue;
            };
            let mut folders = settings
                .folders
                .iter()
                .filter(|folder| folder.source == tool)
                .peekable();
            // Counts kept from before reach only the last day they hold, until
            // the folders they come from are looked at again.
            let read_at = looked.logs_at.filter(|_| folders.peek().is_some());
            let through = read_at.map_or(last, local_day);
            let whole = read_at.is_some()
                && folders.all(|folder| {
                    looked.folders.get(&(tool, folder.path.clone()))
                        == Some(&TokenFolderState::Read)
                });
            readings.push(TokenReading {
                id: name_of(tool).to_owned(),
                name: None,
                source: TokenSource::Logs { tool },
                scope: TokenScope::ThisComputer,
                days: TokenDays::Local,
                since: Some(since),
                through,
                read_at,
                problem: (read_at.is_some() && !whole).then_some(TokenProblem::Partial),
                // A day without a reply is a known none only when every folder
                // that could hold one was read.
                periods: periods(&days, through, whole.then_some(TokenCounts::NONE_USED)),
                models: models(&days, through),
            });
        }
        Ok(readings)
    }
}

/// Where a provider's counts come from, and what a day it leaves out means.
const fn source_of(provider: ProviderId) -> Option<(TokenSource, Option<TokenCounts>)> {
    match provider {
        ProviderId::Codex => Some((TokenSource::CodexAccount, None)),
        // The report lists every day with use, and never what was written to a
        // cache.
        ProviderId::Openrouter => Some((
            TokenSource::OpenrouterActivity,
            Some(TokenCounts {
                cache_written: None,
                ..TokenCounts::NONE_USED
            }),
        )),
        _ => None,
    }
}

const fn name_of(tool: TokenLogSource) -> &'static str {
    match tool {
        TokenLogSource::ClaudeCode => "claude_code",
        TokenLogSource::Opencode => "opencode",
        TokenLogSource::Kimi => "kimi",
        TokenLogSource::Grok => "grok",
    }
}

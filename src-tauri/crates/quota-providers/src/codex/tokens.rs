//! The tokens Codex counted for the whole account, on every computer.
//!
//! The endpoint is the one behind the Codex program's own `account/usage/read`.
//! Its answer also describes the person's profile. Only the token numbers and
//! the day they reach are decoded; the types here have no field for the rest.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use quota_core::ports::{ConnectionBinding, ProviderError, ReadContext};
use quota_domain::provider::ProviderId;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenCounts, TokenScope};
use serde::Deserialize;

use super::CodexAdapter;
use crate::{credentials, decode};

const URL: &str = "https://chatgpt.com/backend-api/wham/profiles/me";

#[derive(Deserialize)]
struct Answer {
    stats: Stats,
    metadata: Option<Metadata>,
}

#[derive(Deserialize)]
struct Stats {
    lifetime_tokens: Option<u64>,
    daily_usage_buckets: Option<Vec<Bucket>>,
}

#[derive(Deserialize)]
struct Bucket {
    start_date: Date,
    tokens: Option<u64>,
}

#[derive(Deserialize)]
struct Metadata {
    stats_as_of: Option<String>,
}

impl CodexAdapter {
    pub(super) async fn read_tokens_at(
        &self,
        binding: &ConnectionBinding,
        context: &ReadContext,
    ) -> Result<AccountTokens, ProviderError> {
        let credential = credentials::codex_credential().await?;
        decode::ensure_binding(
            binding,
            ProviderId::Codex,
            credential.account_id.as_deref(),
            Some(&credential.profile_label),
        )?;
        let reply = self.get(URL, &credential, context).await?;
        decode_tokens(reply.body, Offset::UTC.to_datetime(Timestamp::now()).date())
    }
}

/// `today` is the day the counts reach only when the answer names none.
fn decode_tokens(body: serde_json::Value, today: Date) -> Result<AccountTokens, ProviderError> {
    let unsupported = || ProviderError::UnsupportedSchema {
        detail: "the payload did not match the supported Codex token shape".to_owned(),
    };
    let answer: Answer = serde_json::from_value(body).map_err(|_| unsupported())?;
    let buckets = answer.stats.daily_usage_buckets;
    if answer.stats.lifetime_tokens.is_none() && buckets.is_none() {
        return Err(unsupported());
    }
    let days: Vec<DayTokens> = buckets
        .unwrap_or_default()
        .into_iter()
        .filter_map(|bucket| {
            Some(DayTokens {
                day: bucket.start_date,
                model: None,
                counts: TokenCounts::total_only(bucket.tokens?),
            })
        })
        .collect();
    let named = answer
        .metadata
        .and_then(|metadata| metadata.stats_as_of)
        // A date, or a date with a time after it.
        .and_then(|text| text.get(..10)?.parse().ok());
    Ok(AccountTokens {
        scope: TokenScope::WholeAccount,
        through: named
            .or_else(|| days.iter().map(|day| day.day).max())
            .unwrap_or(today),
        lifetime: answer.stats.lifetime_tokens,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().expect("a day")
    }

    /// The ask: the whole account's lifetime and daily tokens, decoding only
    /// the token fields. The answer's shape is the Codex program's own test's.
    #[test]
    fn the_account_s_token_counts_are_taken_and_a_missing_one_is_unknown() {
        let body = serde_json::json!({
            "profile": {"username": "someone", "display_name": "Some One"},
            "stats": {
                "lifetime_tokens": 9_000_000_000_u64,
                "peak_daily_tokens": 400_000,
                "daily_usage_buckets": [
                    {"start_date": "2026-12-20", "tokens": 120_000},
                    {"start_date": "2026-12-22", "tokens": null}
                ]
            },
            "metadata": {"stats_as_of": "2026-12-23", "stats_error": null}
        });
        let tokens = decode_tokens(body, day("2026-12-24")).expect("it decodes");
        assert_eq!(tokens.scope, TokenScope::WholeAccount);
        assert_eq!(tokens.through, day("2026-12-23"));
        assert_eq!(tokens.lifetime, Some(9_000_000_000));
        let days: Vec<_> = tokens
            .days
            .iter()
            .map(|day| (day.day.to_string(), day.counts.total, day.counts.input))
            .collect();
        assert_eq!(days, [("2026-12-20".to_owned(), Some(120_000), None)]);
    }

    /// The ask: a missing count is unknown, never zero.
    #[test]
    fn an_answer_without_token_counts_is_refused() {
        let body = serde_json::json!({"stats": {"lifetime_tokens": null}});
        assert!(matches!(
            decode_tokens(body, day("2026-12-24")),
            Err(ProviderError::UnsupportedSchema { .. })
        ));
    }
}

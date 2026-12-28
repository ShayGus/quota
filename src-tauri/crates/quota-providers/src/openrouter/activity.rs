//! `OpenRouter`'s activity report: tokens by day, model and host.
//!
//! It covers the last thirty completed UTC days, and only a management key may
//! read it. A key that belongs to one workspace reads that workspace alone, and
//! the answer does not say which kind of key asked, so the person does.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use quota_core::ports::ProviderError;
use quota_domain::tokens::{AccountTokens, DayTokens, TokenCounts, TokenScope};
use serde::Deserialize;

pub(super) const URL: &str = "https://openrouter.ai/api/v1/activity";

#[derive(Deserialize)]
struct Answer {
    data: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    date: String,
    model: Option<String>,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    cached_tokens: Option<u64>,
}

impl Row {
    fn counts(&self) -> TokenCounts {
        let whole =
            TokenCounts::from_parts(self.prompt_tokens, self.completion_tokens, Some(0), Some(0));
        TokenCounts {
            total: whole.total,
            // The prompt includes what the cache held, except in an answer
            // replayed from a cache, where the two can be apart.
            input: self
                .prompt_tokens
                .zip(self.cached_tokens)
                .and_then(|(prompt, cached)| prompt.checked_sub(cached)),
            output: self.completion_tokens,
            cached: self.cached_tokens,
            cache_written: None,
        }
    }
}

pub(super) fn decode(
    body: serde_json::Value,
    scope: TokenScope,
    asked_at: Timestamp,
) -> Result<AccountTokens, ProviderError> {
    let unsupported = || ProviderError::UnsupportedSchema {
        detail: "the payload did not match the supported OpenRouter activity shape".to_owned(),
    };
    let answer: Answer = serde_json::from_value(body).map_err(|_| unsupported())?;
    let mut days: Vec<DayTokens> = Vec::new();
    for row in answer.data {
        // A day, or a day with a midnight after it.
        let day: Date = row
            .date
            .get(..10)
            .and_then(|day| day.parse().ok())
            .ok_or_else(unsupported)?;
        let counts = row.counts();
        // One model has a row for each host that served it.
        match days
            .iter_mut()
            .find(|kept| kept.day == day && kept.model == row.model)
        {
            Some(kept) => kept.counts = kept.counts.plus(counts),
            None => days.push(DayTokens {
                day,
                model: row.model,
                counts,
            }),
        }
    }
    let today = Offset::UTC.to_datetime(asked_at).date();
    Ok(AccountTokens {
        scope,
        through: today.yesterday().unwrap_or(today),
        lifetime: None,
        days,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked_at() -> Timestamp {
        "2026-12-24T09:00:00Z".parse().expect("a time")
    }

    /// The ask: tokens from the activity report, ending with the last completed
    /// UTC day. The rows have the shape of `OpenRouter`'s published example.
    #[test]
    fn a_model_s_hosts_add_up_and_the_counts_end_yesterday() {
        let row = |provider: &str, prompt: u64, cached: u64| {
            serde_json::json!({
                "date": "2026-12-23", "model": "openai/gpt-4.1",
                "model_permaslug": "openai/gpt-4.1-2025-04-14",
                "endpoint_id": "550e8400-e29b-41d4-a716-446655440000",
                "provider_name": provider, "usage": 0.015, "byok_usage_inference": 0.012,
                "requests": 5, "prompt_tokens": prompt, "completion_tokens": 125,
                "reasoning_tokens": 25, "cached_tokens": cached
            })
        };
        let body = serde_json::json!({"data": [row("OpenAI", 50, 10), row("Azure", 60, 20)]});
        let tokens = decode(body, TokenScope::OneWorkspace, asked_at()).expect("it decodes");
        assert_eq!(tokens.scope, TokenScope::OneWorkspace);
        assert_eq!(tokens.through.to_string(), "2026-12-23");
        assert_eq!(tokens.days.len(), 1);
        assert_eq!(
            tokens.days[0].counts,
            TokenCounts {
                total: Some(360),
                input: Some(80),
                output: Some(250),
                cached: Some(30),
                cache_written: None,
            }
        );
    }

    /// The ask: a missing count is unknown, never zero. `OpenRouter` documents
    /// that a replayed answer's cached tokens can exceed its prompt's.
    #[test]
    fn input_is_unknown_when_more_was_cached_than_sent() {
        let body = serde_json::json!({"data": [{
            "date": "2026-12-23", "model": "m", "prompt_tokens": 50,
            "completion_tokens": 5, "cached_tokens": 60
        }]});
        let tokens = decode(body, TokenScope::WholeAccount, asked_at()).expect("it decodes");
        assert_eq!(tokens.days[0].counts.input, None);
        assert_eq!(tokens.days[0].counts.total, Some(55));
    }
}

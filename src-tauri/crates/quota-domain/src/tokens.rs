//! Counted tokens, kept apart from every allowance.
//!
//! A count says what was used, never what is left, so nothing here is ranked,
//! turned into a percentage, or added to a quota window. Every reading carries
//! its scope, its period and its source, and readings of two scopes are never
//! added together. A part a source does not report is unknown, never zero.

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use specta::Type;

/// The largest count accepted: the largest integer JSON carries exactly.
pub const MAX_TOKENS: u64 = (1 << 53) - 1;

/// How many models one reading names, the most used first.
const MAX_MODELS: usize = 8;

/// Tokens in one period, with each part apart where it is known.
///
/// The parts do not overlap: `input` leaves out what came from the cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenCounts {
    /// Every token, as the source counts them.
    #[specta(type = Option<f64>)]
    pub total: Option<u64>,
    /// Input that was not read from a cache.
    #[specta(type = Option<f64>)]
    pub input: Option<u64>,
    /// Output, reasoning included.
    #[specta(type = Option<f64>)]
    pub output: Option<u64>,
    /// Input read from a cache.
    #[specta(type = Option<f64>)]
    pub cached: Option<u64>,
    /// Input written to a cache.
    #[specta(type = Option<f64>)]
    pub cache_written: Option<u64>,
}

impl TokenCounts {
    /// Known to be none at all.
    pub const NONE_USED: Self = Self {
        total: Some(0),
        input: Some(0),
        output: Some(0),
        cached: Some(0),
        cache_written: Some(0),
    };

    /// Counts from their four separate parts. The total is known only when
    /// every part is.
    #[must_use]
    pub fn from_parts(
        input: Option<u64>,
        output: Option<u64>,
        cached: Option<u64>,
        cache_written: Option<u64>,
    ) -> Self {
        Self {
            total: plus(plus(plus(input, output), cached), cache_written),
            input: known(input),
            output: known(output),
            cached: known(cached),
            cache_written: known(cache_written),
        }
    }

    /// A total whose parts the source does not tell apart.
    #[must_use]
    pub fn total_only(total: u64) -> Self {
        Self {
            total: known(Some(total)),
            ..Self::default()
        }
    }

    /// Adds two counts of one source. A part unknown in either is unknown in
    /// the sum: a sum of only the known ones would read as the whole.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            total: plus(self.total, other.total),
            input: plus(self.input, other.input),
            output: plus(self.output, other.output),
            cached: plus(self.cached, other.cached),
            cache_written: plus(self.cache_written, other.cache_written),
        }
    }

    /// Whether the source reported any token at all.
    #[must_use]
    pub fn any(&self) -> bool {
        [
            self.total,
            self.input,
            self.output,
            self.cached,
            self.cache_written,
        ]
        .into_iter()
        .flatten()
        .any(|count| count > 0)
    }
}

fn known(count: Option<u64>) -> Option<u64> {
    count.filter(|count| *count <= MAX_TOKENS)
}

fn plus(left: Option<u64>, right: Option<u64>) -> Option<u64> {
    known(left?.checked_add(right?))
}

/// A tool whose own logs on this computer can be counted.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(rename_all = "snake_case")]
pub enum TokenLogSource {
    /// Claude Code's session transcripts.
    ClaudeCode,
    /// `OpenCode`'s session database.
    Opencode,
    /// The Kimi CLI's session logs.
    Kimi,
    /// The Grok CLI's session logs.
    Grok,
}

impl TokenLogSource {
    /// Every source, in the order they are listed.
    pub const ALL: [Self; 4] = [Self::ClaudeCode, Self::Opencode, Self::Kimi, Self::Grok];
}

/// Where a count comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum TokenSource {
    /// Codex's own usage totals, from `OpenAI`.
    CodexAccount,
    /// `OpenRouter`'s activity report.
    OpenrouterActivity,
    /// One tool's logs on this computer.
    Logs {
        /// The tool.
        tool: TokenLogSource,
    },
}

/// What a count covers. Counts of two scopes are never added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TokenScope {
    /// Everything the account used, on any computer.
    WholeAccount,
    /// One workspace of the account, on any computer.
    OneWorkspace,
    /// Only what the logs on this computer hold.
    ThisComputer,
}

/// Whose midnight ends a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TokenDays {
    /// UTC, as the provider reports them.
    Utc,
    /// This computer's own time zone.
    Local,
}

/// One model's tokens on one day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayTokens {
    /// The day.
    pub day: Date,
    /// The model, when the source names one.
    pub model: Option<String>,
    /// What was used.
    pub counts: TokenCounts,
}

/// What an account reported about its own tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountTokens {
    /// What the counts cover.
    pub scope: TokenScope,
    /// The last day the counts include.
    pub through: Date,
    /// Everything ever used, when the provider says.
    pub lifetime: Option<u64>,
    /// The daily counts.
    pub days: Vec<DayTokens>,
}

/// How long a period is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TokenPeriodKind {
    /// The last day counted.
    Day,
    /// The seven days ending with it.
    Week,
    /// The thirty days ending with it.
    Month,
    /// Since the account was opened.
    Lifetime,
}

/// What was used in one period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenPeriod {
    /// How long it is.
    pub kind: TokenPeriodKind,
    /// What was used in it.
    pub counts: TokenCounts,
}

/// One model's tokens in the last thirty days.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ModelTokens {
    /// The model, as the source names it.
    pub model: String,
    /// What was used.
    pub counts: TokenCounts,
}

/// Why a reading is older than it should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TokenProblem {
    /// The provider refused the sign-in or the key.
    Refused,
    /// The last attempt got no usable answer.
    Unavailable,
    /// Some of a tool's log folders could not be read.
    Partial,
}

/// Everything one source counted, with its scope, periods and source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenReading {
    /// An identity that is stable while the source is.
    pub id: String,
    /// The account's name, for a count that belongs to an account.
    pub name: Option<String>,
    /// Where the counts come from.
    pub source: TokenSource,
    /// What they cover.
    pub scope: TokenScope,
    /// Whose midnight ends their days.
    pub days: TokenDays,
    /// The first day any count is kept for.
    #[specta(type = Option<String>)]
    pub since: Option<Date>,
    /// The last day they include.
    #[specta(type = String)]
    pub through: Date,
    /// When they were last read, or `None` when that has not happened since
    /// Quota started.
    #[specta(type = Option<String>)]
    pub read_at: Option<Timestamp>,
    /// Why they are older than they should be.
    pub problem: Option<TokenProblem>,
    /// The counts of each period.
    pub periods: Vec<TokenPeriod>,
    /// The most used models of the last thirty days.
    pub models: Vec<ModelTokens>,
}

/// The day, week and month ending with `through`.
///
/// `empty` is what a day without a row means: a known none for a source that
/// lists only days with use, and `None` for one whose missing day says nothing.
#[must_use]
pub fn periods(days: &[DayTokens], through: Date, empty: Option<TokenCounts>) -> Vec<TokenPeriod> {
    [
        (TokenPeriodKind::Day, 1),
        (TokenPeriodKind::Week, 7),
        (TokenPeriodKind::Month, 30),
    ]
    .into_iter()
    .map(|(kind, length)| TokenPeriod {
        kind,
        counts: within(days, through, length)
            .map(|day| day.counts)
            .reduce(TokenCounts::plus)
            .or(empty)
            .unwrap_or_default(),
    })
    .collect()
}

/// The most used models of the thirty days ending with `through`.
#[must_use]
pub fn models(days: &[DayTokens], through: Date) -> Vec<ModelTokens> {
    let mut models: Vec<ModelTokens> = Vec::new();
    for day in within(days, through, 30) {
        let Some(name) = &day.model else { continue };
        if let Some(model) = models.iter_mut().find(|model| model.model == *name) {
            model.counts = model.counts.plus(day.counts);
        } else {
            models.push(ModelTokens {
                model: name.clone(),
                counts: day.counts,
            });
        }
    }
    models.sort_by(|left, right| {
        (right.counts.total, &left.model).cmp(&(left.counts.total, &right.model))
    });
    models.truncate(MAX_MODELS);
    models
}

fn within(days: &[DayTokens], through: Date, length: i64) -> impl Iterator<Item = &DayTokens> {
    let from = through
        .checked_sub((length - 1).days())
        .unwrap_or(Date::MIN);
    days.iter()
        .filter(move |day| day.day >= from && day.day <= through)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;

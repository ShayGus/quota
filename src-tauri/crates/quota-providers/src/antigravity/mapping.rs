//! Turn Antigravity's usage report into quota windows.
//!
//! Each group is an allowance of its own, shared by the models Google puts in
//! it. None covers the whole account, so none is presented as the account's.

use chrono::{DateTime, Utc};
use quota_core::ports::ProviderError;
use quota_domain::ids::QuotaPoolId;
use quota_domain::provider::ProviderId;
use quota_domain::quota::issue::QuotaIssue;
use quota_domain::quota::measurement::{Measurement, UnavailableReason};
use quota_domain::quota::units::DecimalPrecision;
use quota_domain::quota::window::{
    MetricRole, QuotaCategory, QuotaWindow, SourceKind, WindowSemantics,
};

use crate::decode::{self, DecodedUsage, WindowDraft};

use super::wire::{Bucket, Group, Report, unknown_form};

const HOUR: i64 = 3600;

/// Decodes one usage report.
///
/// # Errors
/// Returns [`ProviderError::UnsupportedSchema`] when the report carries no
/// limit Quota recognises, rather than an account without limits.
pub(crate) fn decode(
    report: &Report,
    pool: &QuotaPoolId,
    received_at: DateTime<Utc>,
) -> Result<DecodedUsage, ProviderError> {
    let mut decoded = DecodedUsage::new();
    for group in report.groups() {
        for bucket in &group.buckets {
            if let Some(window) = window(group, bucket, pool, received_at)? {
                decoded.push(window);
            }
        }
    }
    if decoded.windows.is_empty() {
        return Err(unknown_form());
    }
    Ok(decoded)
}

/// One limit, or `None` for a period this build does not know.
fn window(
    group: &Group,
    bucket: &Bucket,
    pool: &QuotaPoolId,
    received_at: DateTime<Utc>,
) -> Result<Option<QuotaWindow>, ProviderError> {
    let (category, seconds) = match bucket.window.as_deref() {
        Some("5h") => (QuotaCategory::Session, 5 * HOUR),
        Some("weekly") => (QuotaCategory::Weekly, 7 * 24 * HOUR),
        _ => {
            tracing::warn!("Antigravity reported a limit over a period Quota does not know");
            return Ok(None);
        }
    };
    let draft = WindowDraft {
        provider: ProviderId::Antigravity,
        pool_id: pool,
        category,
        // Prefixed, so a group Google names "Account" is still not taken for
        // the whole account.
        resource: &format!("group {}", group.name),
        resource_label: &group.name,
        bucket_id: bucket.id.as_deref(),
        metric_role: MetricRole::IncludedAllowance,
        // Google says of both periods that they "will fully refresh" at the
        // reset time, and gives none until a period has started.
        semantics: WindowSemantics::AnchoredPeriod,
        duration_seconds: Some(seconds),
        received_at,
    };
    let mut window = measured(&draft, bucket)?;
    window.source = SourceKind::DocumentedCliProtocol;
    Ok(Some(window))
}

/// The window with the share Google reported, or with none when it did not.
fn measured(draft: &WindowDraft<'_>, bucket: &Bucket) -> Result<QuotaWindow, ProviderError> {
    // Google writes no time, or the Unix epoch, for a period not yet started.
    let resets_at = bucket
        .reset_time
        .as_ref()
        .and_then(decode::reset_instant)
        .filter(|at| *at > DateTime::UNIX_EPOCH);
    let Some(reported) = &bucket.remaining_fraction else {
        return draft.build(
            Measurement::Unavailable(UnavailableReason::NotReported),
            resets_at,
            Vec::new(),
        );
    };
    let used = reported
        .field()
        .map(|field| (1.0 - field.value) * 100.0)
        .ok_or_else(|| QuotaIssue::NonFiniteValue {
            field: "remaining_fraction".to_owned(),
        })
        .and_then(|used| decode::percentage(used, DecimalPrecision::WHOLE, "remaining_fraction"));
    match used {
        Ok(measurement) => draft.build(measurement, resets_at, Vec::new()),
        Err(issue) => draft.invalid(vec![issue]),
    }
}

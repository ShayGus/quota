//! Antigravity's usage report, decoded from sanitized fixtures.
//!
//! The fixtures follow reports of `agy` 1.5.25 that Antigravity's users
//! published in its issue tracker, without anything that names an account.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests and compiles without cfg(test)"
)]
#![expect(
    clippy::expect_used,
    reason = "fixture reads must fail loudly when a decode is wrong"
)]

use chrono::{DateTime, Utc};
use quota_core::ports::ProviderError;
use quota_domain::provider::ProviderId;
use quota_domain::quota::scope::ACCOUNT_RESOURCE;
use quota_domain::quota::window::{QuotaCategory, QuotaWindow, SourceKind};
use quota_providers::{OfflineReading, decode_offline};

const TWO_GROUPS: &str = include_str!("fixtures/antigravity_two_groups.json");
const WEEKLY_ONLY: &str = include_str!("fixtures/antigravity_weekly_only.json");

fn decoded(report: &str) -> Result<OfflineReading, ProviderError> {
    let received = DateTime::from_timestamp(1_794_500_000, 0).expect("a valid instant");
    decode_offline(ProviderId::Antigravity, report, "agy", received)
}

/// What a person sees of a window: whose it is, its period, the whole percent
/// left, and the reset.
fn seen(window: &QuotaWindow) -> (&str, QuotaCategory, Option<String>, Option<String>) {
    (
        window.scope.label(),
        window.category,
        window
            .measurement
            .remaining_percent()
            .map(|left| format!("{:.0}", left.value())),
        window.boundary.map(|reset| reset.at.to_rfc3339()),
    )
}

fn instant(text: &str) -> String {
    let at: DateTime<Utc> = text.parse().expect("a valid instant");
    at.to_rfc3339()
}

/// The accepted plan: each group keeps Google's name, a share left becomes a
/// percentage left, and a share Google leaves out stays unknown. A reset at the
/// Unix epoch is how the program writes a period that has not started.
#[test]
fn each_group_keeps_its_name_shares_and_resets() {
    let reading = decoded(TWO_GROUPS).expect("the report decodes");
    let gemini = "Gemini Models";
    let others = "Claude and GPT models";
    assert_eq!(
        reading.windows.iter().map(seen).collect::<Vec<_>>(),
        [
            (
                gemini,
                QuotaCategory::Weekly,
                Some("98".to_owned()),
                Some(instant("2026-11-19T02:32:13Z"))
            ),
            (
                gemini,
                QuotaCategory::Session,
                Some("42".to_owned()),
                Some(instant("2026-11-13T19:16:00Z"))
            ),
            (others, QuotaCategory::Weekly, Some("100".to_owned()), None),
            (
                others,
                QuotaCategory::Session,
                None,
                Some(instant("2026-11-13T19:16:00Z"))
            ),
        ]
    );
    assert!(
        !reading.is_complete(),
        "a missing share is a partial reading"
    );
}

/// The accepted plan: a Free or Plus plan has a weekly limit only, which is a
/// whole reading.
#[test]
fn a_weekly_limit_alone_is_a_complete_reading() {
    let reading = decoded(WEEKLY_ONLY).expect("the report decodes");
    let [weekly] = reading.windows.as_slice() else {
        panic!("one window: {:?}", reading.windows);
    };
    assert_eq!(weekly.category, QuotaCategory::Weekly);
    assert_eq!(weekly.duration, Some(chrono::Duration::days(7)));
    assert_eq!(weekly.source, SourceKind::DocumentedCliProtocol);
    assert!(reading.is_complete());
}

/// The accepted plan: a group is never presented as the whole account, even
/// when Google's name for it is the word Quota uses for that.
#[test]
fn a_group_is_never_the_whole_account() {
    let renamed = WEEKLY_ONLY.replace("Gemini Models", "Account");
    let reading = decoded(&renamed).expect("the report decodes");
    let weekly = reading.windows.first().expect("one window");
    assert_eq!(weekly.scope.label(), "Account");
    assert_ne!(weekly.scope.resource().as_str(), ACCOUNT_RESOURCE);
}

/// The accepted plan: an answer in an unknown form is said to be one, never
/// shown as an account without limits.
#[test]
fn an_unknown_form_is_refused() {
    for report in [
        r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[]}}}"#.to_owned(),
        r#"{"status":"SUCCESS","quota":{"gemini":0.5}}"#.to_owned(),
        WEEKLY_ONLY.replace(r#""window": "weekly""#, r#""window": "fortnight""#),
        WEEKLY_ONLY.replace(r#""name": "Gemini Models","#, ""),
    ] {
        let refused = decoded(&report);
        assert!(
            matches!(refused, Err(ProviderError::UnsupportedSchema { .. })),
            "{report} gave {refused:?}"
        );
    }
}

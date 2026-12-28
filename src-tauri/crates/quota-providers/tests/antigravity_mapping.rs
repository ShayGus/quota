//! Antigravity's usage report, decoded from sanitized fixtures.
//!
//! `antigravity_signed_in.json` has the form `agy` 1.6.4 answered with on Linux,
//! with other numbers. The others follow reports of 1.5.25 that Antigravity's
//! users published in its issue tracker. None names an account.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests and compiles without cfg(test)"
)]
#![expect(
    clippy::expect_used,
    reason = "fixture reads must fail loudly when a decode is wrong"
)]

use jiff::Timestamp;
use quota_core::ports::ProviderError;
use quota_domain::instant::offset_text;
use quota_domain::provider::ProviderId;
use quota_domain::quota::scope::ACCOUNT_RESOURCE;
use quota_domain::quota::window::{BoundaryKind, QuotaCategory, QuotaWindow, SourceKind};
use quota_providers::{OfflineReading, decode_offline};

const SIGNED_IN: &str = include_str!("fixtures/antigravity_signed_in.json");
const TWO_GROUPS: &str = include_str!("fixtures/antigravity_two_groups.json");
const WEEKLY_ONLY: &str = include_str!("fixtures/antigravity_weekly_only.json");

fn decoded(report: &str) -> Result<OfflineReading, ProviderError> {
    let received = Timestamp::constant(1_794_500_000, 0);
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
        window.boundary.map(|reset| offset_text(reset.at)),
    )
}

fn instant(text: &str) -> String {
    let at: Timestamp = text.parse().expect("a valid instant");
    offset_text(at)
}

/// A share Google leaves out stays unknown, never zero. A reset at the Unix
/// epoch is how the program writes a period that has not started.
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

/// Google says of the 5-hour limit too that it "will fully refresh", and gives no
/// reset for a period nobody has started.
#[test]
fn every_started_period_ends_in_a_full_reset() {
    let reading = decoded(SIGNED_IN).expect("the report decodes");
    let resets = reading
        .windows
        .iter()
        .map(|window| (seen(window).2, window.boundary.map(|reset| reset.kind)))
        .collect::<Vec<_>>();
    assert_eq!(
        resets,
        [
            (Some("61".to_owned()), Some(BoundaryKind::FullReset)),
            (Some("34".to_owned()), Some(BoundaryKind::FullReset)),
            (Some("100".to_owned()), None),
            (Some("100".to_owned()), None),
        ]
    );
    assert!(reading.is_complete());
}

/// A Free or Plus plan has a weekly limit only.
#[test]
fn a_weekly_limit_alone_is_a_complete_reading() {
    let reading = decoded(WEEKLY_ONLY).expect("the report decodes");
    let [weekly] = reading.windows.as_slice() else {
        panic!("one window: {:?}", reading.windows);
    };
    assert_eq!(weekly.category, QuotaCategory::Weekly);
    assert_eq!(weekly.duration, Some(jiff::SignedDuration::from_hours(168)));
    assert_eq!(weekly.source, SourceKind::DocumentedCliProtocol);
    assert!(reading.is_complete());
}

/// Not even when Google's name for the group is the word Quota uses for the
/// whole account.
#[test]
fn a_group_is_never_the_whole_account() {
    let renamed = WEEKLY_ONLY.replace("Gemini Models", "Account");
    let reading = decoded(&renamed).expect("the report decodes");
    let weekly = reading.windows.first().expect("one window");
    assert_eq!(weekly.scope.label(), "Account");
    assert_ne!(weekly.scope.resource().as_str(), ACCOUNT_RESOURCE);
}

/// The other way to read these would be an account without limits.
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

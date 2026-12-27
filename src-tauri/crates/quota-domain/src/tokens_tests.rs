//! Intent, from the request for token counts: a missing count is unknown and
//! never zero, input, output and cached tokens stay apart, and every period
//! says only what its own days hold.

use super::*;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn used(date: &str, model: &str, input: u64, output: u64, cached: Option<u64>) -> DayTokens {
    DayTokens {
        day: day(date),
        model: Some(model.to_owned()),
        counts: TokenCounts::from_parts(Some(input), Some(output), cached, Some(0)),
    }
}

#[test]
fn a_part_one_day_leaves_out_is_unknown_in_every_period_that_holds_the_day() {
    let days = [
        used("2026-03-09", "opus", 100, 20, Some(5000)),
        used("2026-03-05", "opus", 10, 2, None),
    ];
    let periods = periods(&days, day("2026-03-09"), None);
    let counts: Vec<_> = periods
        .iter()
        .map(|period| {
            (
                period.counts.input,
                period.counts.cached,
                period.counts.total,
            )
        })
        .collect();
    assert_eq!(
        counts,
        [
            (Some(100), Some(5000), Some(5120)),
            (Some(110), None, None),
            (Some(110), None, None),
        ]
    );
}

#[test]
fn a_period_holds_exactly_its_own_days() {
    let days = [
        used("2026-03-31", "opus", 1, 0, Some(0)),
        used("2026-03-25", "opus", 10, 0, Some(0)),
        used("2026-03-24", "opus", 100, 0, Some(0)),
        used("2026-03-02", "opus", 1000, 0, Some(0)),
        used("2026-03-01", "opus", 10_000, 0, Some(0)),
    ];
    let totals: Vec<_> = periods(&days, day("2026-03-31"), None)
        .iter()
        .map(|period| period.counts.total)
        .collect();
    assert_eq!(totals, [Some(1), Some(11), Some(1111)]);
}

#[test]
fn a_day_without_a_row_is_none_used_only_when_the_source_says_so() {
    let through = day("2026-03-09");
    assert_eq!(periods(&[], through, None)[0].counts.total, None);
    assert_eq!(
        periods(&[], through, Some(TokenCounts::NONE_USED))[0]
            .counts
            .total,
        Some(0)
    );
}

#[test]
fn a_count_too_large_to_send_exactly_is_unknown() {
    let huge = TokenCounts::total_only(9_007_199_254_740_991);
    assert_eq!(huge.total, Some(9_007_199_254_740_991));
    assert_eq!(huge.plus(TokenCounts::total_only(1)).total, None);
}

#[test]
fn models_are_listed_most_used_first() {
    let days = [
        used("2026-03-09", "haiku", 5, 0, Some(0)),
        used("2026-03-08", "opus", 4, 0, Some(0)),
        used("2026-03-07", "opus", 4, 0, Some(0)),
    ];
    let named: Vec<_> = models(&days, day("2026-03-09"))
        .into_iter()
        .map(|model| (model.model, model.counts.total))
        .collect();
    assert_eq!(
        named,
        [("opus".to_owned(), Some(8)), ("haiku".to_owned(), Some(5))]
    );
}

//! When one account may next be read.
//!
//! The strategy is pure data owned by the provider; this turns it into the one
//! instant the supervisor schedules against. Every source of a refresh, whether
//! a timer tick or a user pressing refresh, goes through here, so a saved
//! interval, the provider's floor, a reported boundary and a stale reading all
//! constrain the next read the same way.

use jiff::{SignedDuration, Timestamp};
use quota_domain::polling::{PollingStrategy, ProviderPollingPolicy};

use quota_domain::snapshot::MonitoringState;

use super::RefreshReason;

/// What the supervisor knows when it decides.
pub(crate) struct ReadSchedule<'a> {
    /// The policy the provider or the user saved.
    pub policy: &'a ProviderPollingPolicy,
    /// When this account last sent a real read, if it ever has.
    pub last_attempt: Option<Timestamp>,
    /// When the last accepted reading arrived, if there was one.
    pub last_success: Option<Timestamp>,
    /// When the current reading stops being current, if it expires.
    pub valid_until: Option<Timestamp>,
    /// Now.
    pub now: Timestamp,
    pub reason: RefreshReason,
    pub backoff_until: Option<Timestamp>,
}

/// The earliest instant this account may be read again.
///
/// Ordinary reads respect strategy spacing, the provider's minimum measured
/// from the later of the last attempt and success, and persisted backoff. An
/// upcoming expiry or a boundary-aware early check may shorten strategy spacing,
/// but never the provider minimum or backoff. Callers use `Reconnect` only for
/// its first verification, which bypasses these deadlines; retries use ordinary
/// reasons.
///
/// The strategy's spacing is measured from the last real attempt, never from
/// `now`. Measuring it from `now` would make every check move the next read
/// another whole interval into the future, so an account would never become due
/// at all. An account that has never been read is due immediately.
pub(crate) fn next_read_at(schedule: &ReadSchedule<'_>) -> Timestamp {
    let ReadSchedule {
        policy,
        last_attempt,
        last_success,
        valid_until,
        now,
        reason,
        backoff_until,
    } = schedule;
    if *reason == RefreshReason::Reconnect {
        return *now;
    }
    let now = *now;
    let valid_until = *valid_until;

    let strategy_delay = match &policy.strategy {
        PollingStrategy::FixedInterval(fixed) => {
            SignedDuration::from_secs(fixed.visible_seconds.into())
        }
        PollingStrategy::Adaptive(adaptive) => {
            SignedDuration::from_secs(adaptive.step_seconds.into())
        }
        PollingStrategy::EventAssisted(assisted) => {
            SignedDuration::from_secs(assisted.verification_seconds.into())
        }
        PollingStrategy::BoundaryAware(boundary) => {
            let base = SignedDuration::from_secs(boundary.base.visible_seconds.into());
            match valid_until {
                // A boundary inside the grace period earns one early check, so
                // the reported reset is verified rather than assumed.
                Some(reset)
                    if reset > now
                        && reset - now
                            <= SignedDuration::from_secs(
                                boundary.boundary_grace_seconds.into(),
                            ) =>
                {
                    SignedDuration::ZERO
                }
                _ => base,
            }
        }
    };

    let anchor = last_attempt.or(*last_success);
    let strategy_floor = match anchor {
        Some(anchor) => anchor + strategy_delay.max(SignedDuration::ZERO),
        None => now,
    };

    // A failed attempt still consumes the provider's minimum interval, so a
    // repeated manual refresh cannot outrun it by failing before acceptance.
    let provider_floor = last_attempt
        .iter()
        .chain(last_success)
        .max()
        .map_or(now, |last| {
            *last
                + jiff::SignedDuration::try_from(policy.strategy.minimum_interval())
                    .unwrap_or_default()
        });

    let mut next = strategy_floor.max(provider_floor);

    // A reading that is going stale is worth re-reading before the strategy says
    // to, so the overview never shows a value the backend already excludes.
    if let Some(valid_until) = valid_until
        && valid_until > now
        && next > valid_until
    {
        next = valid_until;
    }

    let next = next.max(provider_floor);
    backoff_until.map_or(next, |deadline| next.max(deadline))
}

pub(super) fn read_is_due(
    reason: RefreshReason,
    monitoring: &MonitoringState,
    enabled: bool,
    next: Timestamp,
    now: Timestamp,
) -> bool {
    (reason == RefreshReason::Reconnect || (*monitoring != MonitoringState::Paused && enabled))
        && next <= now
}

/// How long one read of a provider may take: a web request's time, and what the
/// adapter declares for starting a program of the provider's own.
pub(super) fn read_limit(adapter: &dyn quota_core::ports::ProviderAdapter) -> std::time::Duration {
    super::REMOTE_TIMEOUT
        + std::time::Duration::from_secs(u64::from(adapter.policy().helper_timeout_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use quota_domain::polling::{
        AdaptivePolicy, BoundaryAwarePolicy, EventAssistedPolicy, FixedIntervalPolicy,
    };

    /// The policy every production adapter uses: five minutes, no variation.
    fn policy() -> ProviderPollingPolicy {
        ProviderPollingPolicy {
            provider_id: quota_domain::provider::ProviderId::Codex,
            strategy: PollingStrategy::EventAssisted(EventAssistedPolicy {
                minimum_seconds: 300,
                verification_seconds: 300,
            }),
            request_timeout_seconds: 10,
            helper_timeout_seconds: 0,
            backoff_minutes: Vec::new(),
            max_concurrent_remote_reads: 1,
            version: 1,
        }
    }

    /// The five-minute fixed-interval shape, shared by every fixture that needs it.
    fn fixed_interval() -> FixedIntervalPolicy {
        FixedIntervalPolicy {
            visible_seconds: 300,
            background_seconds: 300,
            battery_saver_seconds: 900,
            minimum_seconds: 300,
        }
    }

    /// A fixed-interval policy, for the same five-minute spacing.
    fn fixed_policy() -> ProviderPollingPolicy {
        ProviderPollingPolicy {
            strategy: PollingStrategy::FixedInterval(fixed_interval()),
            ..policy()
        }
    }

    fn all_policies() -> [ProviderPollingPolicy; 4] {
        let base = fixed_interval();
        [
            policy(),
            fixed_policy(),
            ProviderPollingPolicy {
                strategy: PollingStrategy::Adaptive(AdaptivePolicy {
                    minimum_seconds: 300,
                    maximum_seconds: 900,
                    step_seconds: 30,
                }),
                ..policy()
            },
            ProviderPollingPolicy {
                strategy: PollingStrategy::BoundaryAware(BoundaryAwarePolicy {
                    base,
                    boundary_grace_seconds: 60,
                    max_boundary_attempts: 1,
                }),
                ..policy()
            },
        ]
    }

    fn base() -> Timestamp {
        Timestamp::from_second(1_789_000_000).expect("a fixed instant")
    }

    /// A schedule whose last real read and last accepted reading are both at the
    /// base instant, checked `elapsed_seconds` later.
    fn schedule(policy: &ProviderPollingPolicy, elapsed_seconds: i64) -> ReadSchedule<'_> {
        ReadSchedule {
            policy,
            last_attempt: Some(base()),
            last_success: Some(base()),
            valid_until: None,
            now: base() + SignedDuration::from_secs(elapsed_seconds),
            reason: RefreshReason::Scheduled,
            backoff_until: None,
        }
    }

    /// The reproduced defect: every check pushed the next read one interval on.
    #[test]
    fn a_repeated_check_does_not_move_the_due_time() {
        for elapsed in [0, 300, 3_600, 86_400] {
            let event_assisted = policy();
            let fixed = fixed_policy();
            assert_eq!(
                next_read_at(&schedule(&event_assisted, elapsed)),
                base() + SignedDuration::from_secs(300),
                "the due time stays one interval after the last real read"
            );
            assert_eq!(
                next_read_at(&schedule(&fixed, elapsed)),
                base() + SignedDuration::from_secs(300)
            );
        }
    }

    /// The second check after a due read is not due again.
    #[test]
    fn an_account_is_due_exactly_one_interval_after_its_last_read() {
        let fixed = fixed_policy();
        let mut current = ReadSchedule {
            policy: &fixed,
            last_attempt: None,
            last_success: None,
            valid_until: None,
            now: base(),
            reason: RefreshReason::Scheduled,
            backoff_until: None,
        };
        // An account that has never been read is due now, not in five minutes.
        assert_eq!(next_read_at(&current), base());
        current.last_attempt = Some(base());
        current.last_success = Some(base());
        current.now = base() + SignedDuration::from_secs(299);
        assert_eq!(
            next_read_at(&current),
            base() + SignedDuration::from_secs(300)
        );
        current.now = base() + SignedDuration::from_secs(300);
        assert_eq!(
            next_read_at(&current),
            base() + SignedDuration::from_secs(300)
        );
        current.now = base() + SignedDuration::from_secs(301);
        assert!(
            next_read_at(&current) <= current.now,
            "one second past the interval the account is due again"
        );
    }
    #[test]
    fn ordinary_refreshes_respect_the_minimum_even_before_expiry() {
        for reason in [
            RefreshReason::UserRequested,
            RefreshReason::Scheduled,
            RefreshReason::BoundaryVerification,
            RefreshReason::OverviewOpened,
            RefreshReason::Resumed,
        ] {
            for policy in all_policies() {
                let mut current = schedule(&policy, 1);
                current.reason = reason;
                current.valid_until = Some(base() + SignedDuration::from_secs(2));
                assert_eq!(
                    next_read_at(&current),
                    base() + SignedDuration::from_secs(300)
                );
                assert!(next_read_at(&current) > current.now);
            }
        }
    }

    #[test]
    fn reconnect_is_due_inside_the_minimum_interval() {
        for policy in all_policies() {
            let mut current = schedule(&policy, 1);
            current.reason = RefreshReason::Reconnect;
            assert_eq!(next_read_at(&current), current.now);
        }
    }

    #[test]
    fn first_connection_verification_is_due_without_a_previous_read() {
        for policy in all_policies() {
            let current = ReadSchedule {
                policy: &policy,
                last_attempt: None,
                last_success: None,
                valid_until: None,
                now: base(),
                reason: RefreshReason::UserRequested,
                backoff_until: None,
            };
            assert_eq!(next_read_at(&current), current.now);
        }
    }
    #[test]
    fn failed_reconnect_retries_obey_the_saved_deadline_and_pause() {
        let policy = policy();
        let mut current = schedule(&policy, 1);
        current.reason = RefreshReason::Reconnect;
        assert!(read_is_due(
            current.reason,
            &MonitoringState::Paused,
            false,
            next_read_at(&current),
            current.now
        ));
        current.last_attempt = Some(current.now);
        current.backoff_until = Some(current.now + SignedDuration::from_hours(1));
        for reason in [
            RefreshReason::Scheduled,
            RefreshReason::UserRequested,
            RefreshReason::BoundaryVerification,
            RefreshReason::OverviewOpened,
            RefreshReason::Resumed,
        ] {
            current.reason = reason;
            for elapsed in [300, 3599, 3600] {
                current.now = base() + SignedDuration::from_secs(1 + elapsed);
                let deadline = next_read_at(&current);
                assert_eq!(deadline, base() + SignedDuration::from_secs(3601));
                assert_eq!(
                    read_is_due(
                        reason,
                        &MonitoringState::Running,
                        true,
                        deadline,
                        current.now
                    ),
                    elapsed == 3600
                );
                assert!(!read_is_due(
                    reason,
                    &MonitoringState::Paused,
                    true,
                    deadline,
                    current.now
                ));
                assert!(!read_is_due(
                    reason,
                    &MonitoringState::Running,
                    false,
                    deadline,
                    current.now
                ));
            }
        }
    }

    #[test]
    fn a_short_retry_deadline_never_understates_policy_spacing() {
        for policy in all_policies() {
            let mut current = schedule(&policy, 0);
            current.backoff_until = Some(base() + SignedDuration::from_secs(60));
            assert_eq!(
                next_read_at(&current),
                base() + SignedDuration::from_secs(300)
            );
            current.now = base() + SignedDuration::from_secs(60);
            assert!(!read_is_due(
                current.reason,
                &MonitoringState::Running,
                true,
                next_read_at(&current),
                current.now
            ));
            current.now = base() + SignedDuration::from_secs(300);
            assert!(read_is_due(
                current.reason,
                &MonitoringState::Running,
                true,
                next_read_at(&current),
                current.now
            ));
        }
    }
}

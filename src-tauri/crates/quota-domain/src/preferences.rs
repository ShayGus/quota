//! Non-transactional presentation preferences.
//!
//! These live in the typed store repository. They are deliberately separate
//! from monitoring and alert state, which belongs to `SQLite`.

use serde::{Deserialize, Serialize};
use specta::Type;

/// The store document schema version this build writes.
pub const PREFERENCES_SCHEMA_VERSION: u32 = 1;

/// The colour scheme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the operating system.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// How a remaining allowance is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorStyle {
    /// A small draining ring.
    #[default]
    Ring,
    /// A horizontal bar. The same values, a different indicator.
    Bar,
}

/// The order accounts are listed in, in the overview and the widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AccountSort {
    /// Whatever needs checking first, then the least remaining allowance.
    #[default]
    LeastRemaining,
    /// The order the person arranged, which readings never change.
    Manual,
    /// By provider, then in the order the accounts were added.
    Provider,
}

/// The most accounts an arranged order lists.
pub const MAX_ACCOUNT_ORDER_LEN: usize = 512;

/// Where the overview lives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OverviewMode {
    /// A freely movable window that stays open.
    #[default]
    Floating,
    /// A window anchored beside the tray.
    Tray,
}

/// How Quota presents itself: the full window, or the mini widget instead.
///
/// The two never show together. The widget is another way to present the app,
/// not a companion to the full window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AppView {
    /// The full window: the overview, docked to the tray or floating.
    #[default]
    Overview,
    /// The mini widget, always on top and always on screen.
    Widget,
}

/// Where the mini widget was last left: its top-left corner and its width in
/// physical screen pixels, which is what the system reports and accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WidgetPosition {
    /// Pixels from the left of the virtual desktop.
    pub x: i32,
    /// Pixels from the top of the virtual desktop.
    pub y: i32,
    /// How wide the widget was there, which says where its right edge was. A
    /// spot saved before the width was has none.
    #[serde(default)]
    pub width: Option<u32>,
}

/// What happens at login.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LaunchBehavior {
    /// Start in the tray without opening a window.
    #[default]
    QuietInTray,
    /// Restore the last chosen mode.
    RestoreLastMode,
}

/// How account identities appear in the overview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyAliasMode {
    /// Show the verified nickname and workspace.
    #[default]
    Off,
    /// Replace each account with a stable, distinguishable alias.
    StableAliases,
}

/// Default thresholds, expressed as remaining percentage.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct NotificationThresholds {
    /// Remaining percentage at which the allowance is called low.
    pub low_percent: f64,
    /// Remaining percentage at which the allowance is called critical.
    pub critical_percent: f64,
    /// How far past a threshold a reading must recover before it re-arms.
    pub hysteresis_percent: f64,
    /// Which of the three alerts are switched on.
    #[serde(default)]
    pub alerts: NotificationAlerts,
}

/// Which of the three allowance alerts are switched on.
///
/// Each alert is its own choice: the approved design offers 20%, 10%, and 0% as
/// three separate selections, so one shared percentage cannot stand in for
/// them, and a deselected alert is never written as a null percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct NotificationAlerts {
    /// Notify when an allowance reaches the low threshold.
    pub low: bool,
    /// Notify when an allowance reaches the critical threshold.
    pub critical: bool,
    /// Notify when an allowance is exhausted.
    pub exhausted: bool,
}

impl Default for NotificationAlerts {
    fn default() -> Self {
        Self {
            low: true,
            critical: true,
            exhausted: true,
        }
    }
}

impl Default for NotificationThresholds {
    fn default() -> Self {
        Self {
            low_percent: 20.0,
            critical_percent: 10.0,
            hysteresis_percent: 3.0,
            alerts: NotificationAlerts::default(),
        }
    }
}

/// When notifications may be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind", content = "window")]
pub enum QuietHours {
    /// Notifications are always permitted.
    Never,
    /// Notifications are suppressed inside a daily UTC window.
    DailyUtc {
        /// Minutes from midnight when quiet hours start.
        from_minute: u16,
        /// Minutes from midnight when quiet hours end.
        to_minute: u16,
    },
}

/// What the user wants to be told.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct NotificationPolicy {
    /// Whether notifications are enabled at all.
    pub enabled: bool,
    /// The downward thresholds.
    pub thresholds: NotificationThresholds,
    /// When notifications are suppressed.
    pub quiet_hours: QuietHours,
    /// Whether recovery notifications are sent separately.
    pub recovery_enabled: bool,
}

impl Default for NotificationPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            thresholds: NotificationThresholds::default(),
            quiet_hours: QuietHours::Never,
            recovery_enabled: true,
        }
    }
}

/// Operational privacy choices stored with monitoring settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OperationalPrivacyPreferences {
    /// Whether normalized local history is retained.
    pub retain_history: bool,
    /// Whether diagnostic export includes account labels.
    pub export_identities: bool,
    /// Whether Quota may start Claude Code, without a window, to renew its
    /// expired sign-in. Off unless the person turns it on, and a settings row
    /// saved before the choice existed reads as off.
    #[serde(default)]
    pub renew_claude_sign_in: bool,
}

impl Default for OperationalPrivacyPreferences {
    fn default() -> Self {
        Self {
            retain_history: true,
            export_identities: false,
            renew_claude_sign_in: false,
        }
    }
}

/// Settings owned by `SQLite` because they affect monitoring and retained data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct OperationalPreferences {
    /// Revision shared with the presentation document.
    pub revision: u32,
    /// Notification policy.
    pub notifications: NotificationPolicy,
    /// History retention and diagnostic export choices.
    pub privacy: OperationalPrivacyPreferences,
    /// Effective per-provider polling policies.
    pub polling: Vec<crate::polling::ProviderPollingPolicy>,
}

/// A named, non-transactional presentation preference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PresentationPreferences {
    /// The document schema version.
    pub schema_version: u32,
    /// Monotonic within one stored document.
    pub revision: u32,
    /// The colour scheme.
    pub theme: Theme,
    /// The allowance indicator.
    pub indicator_style: IndicatorStyle,
    /// Where the overview lives.
    pub overview_mode: OverviewMode,
    /// Whether the overview floats above other applications.
    ///
    /// Defaults to off. An upgraded preference file must not carry an implicit
    /// opt-in, so this field is only ever set by an explicit user action.
    pub always_on_top: bool,
    /// What happens at login.
    pub launch_behavior: LaunchBehavior,
    /// How identities appear.
    pub privacy_alias_mode: PrivacyAliasMode,
    /// Whether animations are suppressed.
    pub reduce_motion: bool,
    /// Which view presents the app. A preference file written before the
    /// widget existed reads as the full window.
    #[serde(default)]
    pub view: AppView,
    /// Where the widget was last left, saved whenever it is moved, so it comes
    /// back to the same place after a restart or an update.
    #[serde(default)]
    pub widget_position: Option<WidgetPosition>,
    /// The order accounts are listed in. A preference file written before
    /// the choice existed reads as the least remaining first.
    #[serde(default)]
    pub account_sort: AccountSort,
    /// The arranged order, for [`AccountSort::Manual`]. An account it does
    /// not list follows the ones it does.
    #[serde(default)]
    pub account_order: Vec<crate::ids::AccountId>,
    /// The key combination that finds the widget, or `None` when the person
    /// turned it off. A preference file written before the choice existed
    /// reads as the default.
    #[serde(default = "default_find_widget_shortcut")]
    pub find_widget_shortcut: Option<String>,
    /// The version the release notes were last handled for, so they show once
    /// after an update. A preference file written before the panel existed has
    /// none, which says that this run is an update.
    #[serde(default)]
    pub last_release_notes: Option<String>,
}

/// The key combination that finds the widget until the person changes it.
pub const DEFAULT_FIND_WIDGET_SHORTCUT: &str = "Ctrl+Alt+Q";

#[expect(
    clippy::unnecessary_wraps,
    reason = "a serde default has to return the type of its field"
)]
fn default_find_widget_shortcut() -> Option<String> {
    Some(DEFAULT_FIND_WIDGET_SHORTCUT.to_owned())
}

impl Default for PresentationPreferences {
    fn default() -> Self {
        Self {
            schema_version: PREFERENCES_SCHEMA_VERSION,
            revision: 0,
            theme: Theme::default(),
            indicator_style: IndicatorStyle::default(),
            overview_mode: OverviewMode::default(),
            always_on_top: false,
            launch_behavior: LaunchBehavior::default(),
            privacy_alias_mode: PrivacyAliasMode::default(),
            reduce_motion: false,
            view: AppView::default(),
            widget_position: None,
            account_sort: AccountSort::default(),
            account_order: Vec::new(),
            find_widget_shortcut: default_find_widget_shortcut(),
            last_release_notes: None,
        }
    }
}

impl PresentationPreferences {
    /// Bumps the revision and stamps the current schema version.
    pub fn advance(&mut self) -> u32 {
        self.schema_version = PREFERENCES_SCHEMA_VERSION;
        self.revision = self.revision.saturating_add(1);
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row saved before the choice existed must not opt the person in.
    #[test]
    fn claude_renewal_reads_as_off_from_an_older_row() {
        let older = r#"{"retain_history":true,"export_identities":false}"#;
        let restored: OperationalPrivacyPreferences = serde_json::from_str(older).unwrap();
        assert!(!restored.renew_claude_sign_in);
        assert!(!OperationalPrivacyPreferences::default().renew_claude_sign_in);
    }

    #[test]
    fn always_on_top_defaults_off_and_survives_a_round_trip() {
        let defaults = PresentationPreferences::default();
        assert!(!defaults.always_on_top);
        let json = serde_json::to_string(&defaults).unwrap();
        let restored: PresentationPreferences = serde_json::from_str(&json).unwrap();
        assert!(!restored.always_on_top);
        assert_eq!(restored, defaults);
    }

    #[test]
    fn a_file_from_before_the_widget_reads_as_the_full_window() {
        let mut json = serde_json::to_value(PresentationPreferences::default()).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("view");
        object.remove("widget_position");
        object.remove("find_widget_shortcut");
        let restored: PresentationPreferences = serde_json::from_value(json).unwrap();
        assert_eq!(restored.view, AppView::Overview);
        assert_eq!(restored.widget_position, None);
        assert_eq!(
            restored.find_widget_shortcut.as_deref(),
            Some(DEFAULT_FIND_WIDGET_SHORTCUT)
        );
    }

    #[test]
    fn the_view_and_the_widget_position_survive_a_round_trip() {
        let saved = PresentationPreferences {
            view: AppView::Widget,
            widget_position: Some(WidgetPosition {
                x: -1600,
                y: 240,
                width: Some(323),
            }),
            ..PresentationPreferences::default()
        };
        let json = serde_json::to_string(&saved).unwrap();
        assert!(json.contains("\"view\":\"widget\""));
        let restored: PresentationPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, saved);
    }

    #[test]
    fn a_widget_position_from_before_its_width_was_saved_is_kept() {
        let restored: WidgetPosition = serde_json::from_str(r#"{"x":1512,"y":240}"#).unwrap();
        assert_eq!(
            restored,
            WidgetPosition {
                x: 1512,
                y: 240,
                width: None,
            }
        );
    }

    #[test]
    fn a_file_from_before_account_ordering_lists_the_least_remaining_first() {
        let mut json = serde_json::to_value(PresentationPreferences::default()).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("account_sort");
        object.remove("account_order");
        let restored: PresentationPreferences = serde_json::from_value(json).unwrap();
        assert_eq!(restored.account_sort, AccountSort::LeastRemaining);
        assert!(restored.account_order.is_empty());
    }

    #[test]
    fn an_arranged_order_survives_a_round_trip() {
        let arranged = PresentationPreferences {
            account_sort: AccountSort::Manual,
            account_order: vec![
                crate::ids::AccountId::new("b").unwrap(),
                crate::ids::AccountId::new("a").unwrap(),
            ],
            ..PresentationPreferences::default()
        };
        let json = serde_json::to_string(&arranged).unwrap();
        assert!(json.contains("\"account_sort\":\"manual\""));
        let restored: PresentationPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, arranged);
    }

    #[test]
    fn revision_advances_monotonically() {
        let mut value = PresentationPreferences::default();
        assert_eq!(value.advance(), 1);
        assert_eq!(value.advance(), 2);
    }
}

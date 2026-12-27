//! The optional phone page: its settings, and the trimmed copy it sends.
//!
//! [`PhonePage`] is built in the host for a phone's browser. It is not
//! `AppSnapshot` with fields left out by the renderer: a type that has no place
//! for an identity, a path, or a connection detail cannot leak one.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;

use quota_domain::account::{ConnectionState, FetchState};
use quota_domain::balance::{BalanceSummary, KeySpend};
use quota_domain::percent::Percent;
use quota_domain::preferences::{AccountSort, IndicatorStyle};
use quota_domain::provider::ProviderId;
use quota_domain::quota::measurement::Measurement;
use quota_domain::quota::window::{Boundary, MetricRole, QuotaCategory};
use quota_domain::ranking::UnrankedReason;
use quota_domain::tokens::TokenReading;

/// How the phone page is reached, as the person set it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PhonePageSettings {
    /// Whether the page is served. Off by default.
    pub enabled: bool,
    /// The port it is served on, on this computer only.
    pub port: u16,
    /// The addresses of a private network of the person's own. Empty to use
    /// Tailscale, which gives the address itself.
    pub host_names: Vec<String>,
}

/// Whether the phone page is being served right now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PhonePageState {
    /// The page is off.
    Off,
    /// The page is on, and has no address a phone could open yet.
    NeedsAddress,
    /// The page is served.
    Serving,
    /// The page is on and could not be served.
    Failed {
        /// Why, in words a person can act on.
        reason: String,
    },
}

/// One paired phone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PairedPhone {
    /// The phone's identity, used to remove it.
    pub id: String,
    /// What kind of phone it is, such as `iPhone`.
    pub label: String,
    /// When it was paired.
    pub paired_at: DateTime<Utc>,
    /// When it last read the page.
    pub last_seen_at: DateTime<Utc>,
}

/// Everything the phone settings show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PhonePageStatus {
    /// The saved settings.
    pub settings: PhonePageSettings,
    /// The only Tailscale sign-in the page admits, when an earlier version
    /// saved one. Settings can remove it and never set it.
    pub tailscale_login: Option<String>,
    /// Whether the page is being served.
    pub state: PhonePageState,
    /// When the code now waiting for a phone runs out, or `None` without one.
    pub pairing_expires_at: Option<DateTime<Utc>>,
    /// The paired phones, the first paired first.
    pub phones: Vec<PairedPhone>,
}

/// What pairs one phone: where it goes, and the one-time code to type there.
/// The code is shown once and never stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PhonePairingCode {
    /// The whole address to open. It never carries the code.
    pub address: String,
    /// The digits to type on the phone.
    pub code: String,
    /// When it stops working.
    pub expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for PhonePairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhonePairingCode")
            .field("address", &"<redacted>")
            .field("code", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// How the attempt to pair a phone ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum PhonePairing {
    /// The page answers at its address, and a code waits for the phone.
    Ready(PhonePairingCode),
    /// A phone could not open the page yet.
    NotReady(PhoneProblem),
    /// The settings changed while the address was being checked.
    Withdrawn,
}

/// What stops a phone from opening the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PhoneProblem {
    /// Tailscale is not installed on this computer.
    TailscaleMissing,
    /// Tailscale is not running, or not signed in.
    TailscaleDisconnected,
    /// The person's Tailscale network does not hand out certificates yet.
    HttpsOff,
    /// Tailscale takes such changes from an administrator only.
    NotPermitted,
    /// There is no address Quota may use.
    NoAddress {
        /// Why, in one sentence.
        reason: String,
    },
}

/// A page of Tailscale's own that the phone settings can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TailscalePage {
    /// Where Tailscale is downloaded.
    Download,
    /// Where a network's HTTPS is turned on.
    HttpsSettings,
}

/// The whole copy one phone receives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PhonePage {
    /// When the host built this copy.
    pub generated_at: DateTime<Utc>,
    /// Whether scheduled checks are paused.
    pub monitoring_paused: bool,
    /// Rings or bars, as on the computer.
    pub indicator_style: IndicatorStyle,
    /// The order accounts are listed in.
    pub account_sort: AccountSort,
    /// The arranged order, by the identities in this copy.
    pub account_order: Vec<String>,
    /// Every account.
    pub accounts: Vec<PhoneAccount>,
    /// Provider accounts that hold several keys.
    pub groups: Vec<PhoneGroup>,
    /// Token counts, apart from every limit, without the models.
    pub tokens: Vec<TokenReading>,
}

/// One account, as a card draws it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PhoneAccount {
    /// An identity that means nothing outside this copy, such as `a1`.
    pub id: String,
    /// The provider.
    pub provider_id: ProviderId,
    /// The name to show, already replaced when names are hidden.
    pub name: String,
    /// The stable tie-break order.
    pub connection_ordinal: u32,
    /// Whether this account is checked at all.
    pub monitoring_enabled: bool,
    /// Where the connection stands.
    pub connection_state: ConnectionState,
    /// How the last check went.
    pub fetch_state: FetchState,
    /// When a reading was last accepted.
    pub last_success_at: Option<DateTime<Utc>>,
    /// Where the account ranks.
    pub order: PhoneOrder,
    /// Its limits.
    pub windows: Vec<PhoneWindow>,
    /// Its prepaid balance.
    pub balance: Option<BalanceSummary>,
    /// What its key spent.
    pub key_spend: Option<KeySpend>,
    /// Whether the card shows the key's spend limit.
    pub show_key_limit: bool,
    /// The group it belongs to.
    pub group: Option<PhoneGroupMembership>,
    /// The provider's own usage page.
    pub usage_page: Option<String>,
}

/// Where an account ranks, or why it does not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PhoneOrder {
    /// The lowest remaining percentage.
    Ranked {
        /// The unrounded value.
        remaining_percent: Percent,
    },
    /// No comparable percentage exists.
    Unranked {
        /// Why.
        reason: UnrankedReason,
    },
}

/// One limit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PhoneWindow {
    /// An identity that means nothing outside this copy, such as `a1w2`.
    pub id: String,
    /// Whether it covers the whole account, not one model or product.
    pub account_wide: bool,
    /// The provider's name for what it covers.
    pub label: String,
    /// The period.
    pub category: QuotaCategory,
    /// What the number means.
    pub metric_role: MetricRole,
    /// The reading.
    pub measurement: Measurement,
    /// When it next changes.
    pub boundary: Option<Boundary>,
    /// When the reading stops being current.
    pub valid_until: Option<DateTime<Utc>>,
}

/// An account's place in a group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PhoneGroupMembership {
    /// The group's identity in this copy.
    pub id: String,
    /// Whether the group's card shows this key.
    pub key_shown: bool,
}

/// One provider account that holds several keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PhoneGroup {
    /// An identity that means nothing outside this copy, such as `g1`.
    pub id: String,
    /// The provider.
    pub provider_id: ProviderId,
    /// The name to show, already replaced when names are hidden.
    pub name: String,
    /// Its accounts, in this copy's identities.
    pub account_ids: Vec<String>,
    /// What its keys spent together.
    pub key_spend: Option<KeySpend>,
    /// Whether the card shows that.
    pub spend_shown: bool,
    /// The provider's own usage page.
    pub usage_page: Option<String>,
}

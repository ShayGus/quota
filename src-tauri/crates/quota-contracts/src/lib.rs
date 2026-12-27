//! Rust-owned IPC contracts for the Quota desktop host.
//!
//! This crate holds transport definitions only: tagged identifiers, command
//! arguments and results, the typed error union, and event payloads. It has no
//! business services and no credential types. Domain types reach the renderer
//! directly through their own Serde and Specta derives, so there is exactly one
//! schema and no hand-maintained duplicate.

#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub mod commands;
pub mod errors;
pub mod events;
pub mod phone;
pub mod preferences;
pub mod refs;
pub mod tokens;
pub mod update;

pub use commands::{
    AccountSelection, BeginConnectionRequest, ConnectionAttemptAccepted, PastedCredential,
    RefreshReason, RegisteredProvider, SetAccountEnabledRequest, SnapshotResponse,
    VerifiedCandidate, WindowModeChange,
};
pub use errors::CommandError;
pub use events::{
    BrowserSignIn, ConnectionProgressChangedPayload, MonitoringStateChangedPayload,
    OverviewWindowStateChangedPayload, PersistenceStatusChangedPayload, PreferencesChangedPayload,
    SnapshotUpdatedPayload,
};
pub use phone::{
    PairedPhone, PhoneAccount, PhoneGroup, PhoneGroupMembership, PhoneOrder, PhonePage,
    PhonePageSettings, PhonePageState, PhonePageStatus, PhonePairing, PhonePairingCode,
    PhoneProblem, PhoneWindow, TailscalePage,
};
pub use preferences::{NotificationPolicy, NotificationThresholds, Preferences, PrivacyPolicy};
pub use refs::{AccountRef, AttemptRef, ConnectionRef};
pub use update::{ReleaseNotes, UpdatePrompt, UpdatePromptChangedPayload, UpdateResponse};

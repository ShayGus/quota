//! Token counts and what the person sets about them.
//!
//! The settings are the one place a log folder's path is shown: the person
//! chose it. No count carries one.

use serde::{Deserialize, Serialize};
use specta::Type;

use quota_domain::ids::AccountId;
use quota_domain::tokens::{TokenLogSource, TokenReading, TokenScope};

/// Every count kept, each with its own scope, period and source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenUsage {
    /// Accounts first, then this computer's logs. They are never added up.
    pub readings: Vec<TokenReading>,
}

/// One folder a tool writes its logs in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenFolder {
    /// The tool.
    pub source: TokenLogSource,
    /// The folder.
    pub path: String,
}

/// Whether logs are read, and which.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenLogChoices {
    /// Whether any log is read. Off by default.
    pub enabled: bool,
    /// The folders that are read.
    pub folders: Vec<TokenFolder>,
}

/// How the last look at one folder went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TokenFolderState {
    /// It has not been looked at yet.
    Waiting,
    /// It was read.
    Read,
    /// It is not there.
    Missing,
    /// It is there and some of it could not be read.
    Unreadable,
    /// It is inside a WSL distribution that is not running.
    WslStopped,
}

/// One listed folder and how it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenFolderStatus {
    /// The folder.
    pub folder: TokenFolder,
    /// How the last look at it went.
    pub state: TokenFolderState,
}

/// One account whose tokens need a separate key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenKeyAccount {
    /// The account.
    pub account_id: AccountId,
    /// What its token key covers, or `None` without one.
    pub key_scope: Option<TokenScope>,
}

/// Everything the token settings show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenSettings {
    /// Whether any log is read.
    pub logs_enabled: bool,
    /// The folders that are read.
    pub folders: Vec<TokenFolderStatus>,
    /// Folders found on this computer and not listed. Looked for only while
    /// logs are read.
    pub suggestions: Vec<TokenFolder>,
    /// Whether anything counted from logs is kept.
    pub has_log_counts: bool,
    /// The accounts whose tokens need a separate key.
    pub key_accounts: Vec<TokenKeyAccount>,
}

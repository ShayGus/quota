//! Token counts, the logs they are read from, and the keys they need.

#![expect(
    clippy::unreachable,
    clippy::let_underscore_must_use,
    reason = "`#[tauri::command]` expands to `let _check: ReturnType = unreachable!()`, which both lints report against the handler signature"
)]

use quota_contracts::CommandError;
use quota_contracts::commands::PastedCredential;
use quota_contracts::refs::AccountRef;
use quota_contracts::tokens::{TokenLogChoices, TokenSettings, TokenUsage};
use quota_domain::tokens::TokenScope;
use tauri::State;

use crate::state::AppState;

/// Reads every token count kept, each with its scope, period and source.
#[tauri::command]
#[specta::specta]
pub async fn get_token_usage(state: State<'_, AppState>) -> Result<TokenUsage, CommandError> {
    state.tokens.usage().await
}

/// Reads which logs are counted and which accounts have a token key.
#[tauri::command]
#[specta::specta]
pub async fn get_token_settings(state: State<'_, AppState>) -> Result<TokenSettings, CommandError> {
    state.tokens.settings().await
}

/// Saves whether logs are read, and from which folders.
#[tauri::command]
#[specta::specta]
pub async fn save_token_logs(
    state: State<'_, AppState>,
    choices: TokenLogChoices,
) -> Result<TokenSettings, CommandError> {
    state.tokens.save_logs(choices).await
}

/// Deletes everything counted from logs, once reading them is off.
#[tauri::command]
#[specta::specta]
pub async fn clear_token_logs(state: State<'_, AppState>) -> Result<TokenSettings, CommandError> {
    state.tokens.clear_logs().await
}

/// Checks and stores the separate key an account's token counts need.
#[tauri::command]
#[specta::specta]
pub async fn save_token_key(
    state: State<'_, AppState>,
    account_ref: AccountRef,
    key: PastedCredential,
    scope: TokenScope,
) -> Result<TokenSettings, CommandError> {
    state.tokens.save_key(account_ref, key, scope).await
}

/// Removes an account's token key and the counts it read.
#[tauri::command]
#[specta::specta]
pub async fn remove_token_key(
    state: State<'_, AppState>,
    account_ref: AccountRef,
) -> Result<TokenSettings, CommandError> {
    state.tokens.remove_key(account_ref).await
}

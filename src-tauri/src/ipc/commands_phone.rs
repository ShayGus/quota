//! The phone page's settings, its pairing code, and its paired phones.

#![expect(
    clippy::unreachable,
    clippy::let_underscore_must_use,
    reason = "`#[tauri::command]` expands to `let _check: ReturnType = unreachable!()`, which both lints report against the handler signature"
)]

use quota_contracts::{
    CommandError, PhoneAddress, PhoneAddressKind, PhonePageSettings, PhonePageStatus,
    PhonePairingCode,
};
use tauri::State;

use crate::state::AppState;

/// Reads whether the phone page is served, and which phones are paired.
#[tauri::command]
#[specta::specta]
pub async fn get_phone_page(state: State<'_, AppState>) -> Result<PhonePageStatus, CommandError> {
    state.phone_page.status().await
}

/// Saves the phone page's settings and starts, moves, or stops it to match.
#[tauri::command]
#[specta::specta]
pub async fn save_phone_page(
    state: State<'_, AppState>,
    settings: PhonePageSettings,
) -> Result<PhonePageStatus, CommandError> {
    state.phone_page.save(settings).await
}

/// Issues a one-time code that pairs one phone.
#[tauri::command]
#[specta::specta]
pub async fn start_phone_pairing(
    state: State<'_, AppState>,
) -> Result<PhonePairingCode, CommandError> {
    state.phone_page.start_pairing().await
}

/// Withdraws the code still waiting for a phone.
#[tauri::command]
#[specta::specta]
pub async fn cancel_phone_pairing(state: State<'_, AppState>) -> Result<(), CommandError> {
    state.phone_page.cancel_pairing().await;
    Ok(())
}

/// Removes one paired phone, so its next request is refused.
#[tauri::command]
#[specta::specta]
pub async fn remove_phone(
    state: State<'_, AppState>,
    phone_id: String,
) -> Result<PhonePageStatus, CommandError> {
    state.phone_page.remove_phone(&phone_id).await
}

/// Ends the Tailscale sign-in limit an earlier version saved.
#[tauri::command]
#[specta::specta]
pub async fn remove_phone_login_limit(
    state: State<'_, AppState>,
) -> Result<PhonePageStatus, CommandError> {
    state.phone_page.remove_login_limit().await
}

/// Lists the addresses a phone could open the page at.
#[tauri::command]
#[specta::specta]
pub async fn phone_addresses(
    state: State<'_, AppState>,
) -> Result<Vec<PhoneAddress>, CommandError> {
    Ok(state.phone_page.addresses().await)
}

/// Whether the page answers at one of those addresses now.
#[tauri::command]
#[specta::specta]
pub async fn phone_address_answers(
    kind: PhoneAddressKind,
    url: String,
    state: State<'_, AppState>,
) -> Result<bool, CommandError> {
    Ok(state.phone_page.answers_at(kind, &url).await)
}

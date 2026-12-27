//! The phone page's settings, its pairing code, and its paired phones.

#![expect(
    clippy::unreachable,
    clippy::let_underscore_must_use,
    reason = "`#[tauri::command]` expands to `let _check: ReturnType = unreachable!()`, which both lints report against the handler signature"
)]

use quota_contracts::{
    CommandError, PhonePageSettings, PhonePageStatus, PhonePairing, TailscalePage,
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

/// Makes sure a phone can open the page, then issues a one-time code that pairs
/// one.
#[tauri::command]
#[specta::specta]
pub async fn start_phone_pairing(state: State<'_, AppState>) -> Result<PhonePairing, CommandError> {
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

/// Opens one of Tailscale's own pages in the browser. The renderer names the
/// page; the address is fixed here.
#[tauri::command]
#[specta::specta]
pub async fn open_tailscale_page(
    state: State<'_, AppState>,
    page: TailscalePage,
) -> Result<(), CommandError> {
    let url = match page {
        TailscalePage::Download => "https://tailscale.com/download",
        TailscalePage::HttpsSettings => "https://login.tailscale.com/admin/dns",
    };
    crate::bootstrap_helpers::open_external(&state.app, url)
}

/// Copies the command that lets Quota set up Tailscale on Linux.
#[tauri::command]
#[specta::specta]
pub async fn copy_tailscale_command(state: State<'_, AppState>) -> Result<(), CommandError> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    state
        .app
        .clipboard()
        .write_text("sudo tailscale set --operator=$USER")
        .map_err(|_| CommandError::NativeOperationFailed {
            operation: "copy_tailscale_command".into(),
            reason: "the clipboard refused the command".to_owned(),
        })
}

//! Automatic updates via Tauri updater + GitHub Releases.
//!
//! Frontend invoke commands (no JS plugin required):
//! - `check_for_update` → `null` when up-to-date / no newer release, or update metadata
//! - `download_and_install_update` → download, verify signature, install, then relaunch
//!
//! Missing `latest.json` or network errors surface as `Err` from the command;
//! startup never calls these, so a missing Release cannot break boot.

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Check GitHub Releases for an update. Returns `Ok(None)` when no update
/// is available. A missing Release / 404 becomes `Err` so the frontend can
/// show a normal failure without treating it as a crash.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e| format!("updater unavailable: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            available: true,
            current_version: update.current_version.clone(),
            version: update.version.clone(),
            notes: update.body.clone(),
            date: update.date.map(|d| d.to_string()),
        })),
        Ok(None) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

/// Download, signature-check, and install the pending update, then relaunch.
/// Call only after `check_for_update` reported an available update (or accept
/// that a second check runs here).
#[tauri::command]
pub async fn download_and_install_update(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e| format!("updater unavailable: {e}"))?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Err("no update available".to_string());
    };

    update
        .download_and_install(|_chunk_len, _content_len| {}, || {})
        .await
        .map_err(|e| e.to_string())?;

    // Relaunch so the new binary takes over. Failures here still leave the
    // update installed; the user can quit and reopen.
    app.restart();
}

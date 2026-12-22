//! Away Shield Mac — Tauri backend (application-level leave-desk lock).

mod ai_status;
mod autostart;
mod hotkey;
mod input_guard;
mod power;
mod settings;
mod settings_store;
mod shield;
mod touch_id;
mod tray;
mod updater;
pub mod unlock;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use settings::Settings;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use unlock::{AppCore, LockDecision};
#[cfg(target_os = "macos")]
use unlock::FilePinStore;
#[cfg(not(target_os = "macos"))]
use unlock::MemoryPinStore;

use input_guard::InputGuard;
use power::{build_platform_backend, effective_assertions, detect_power_source, PlatformPowerBackend, PowerGuard};

#[cfg(target_os = "macos")]
type AppUnlock = AppCore<FilePinStore>;
#[cfg(not(target_os = "macos"))]
type AppUnlock = AppCore<MemoryPinStore>;

type AppPower = PowerGuard<PlatformPowerBackend>;

pub struct AppState {
    pub core: Mutex<AppUnlock>,
    pub settings: Mutex<Settings>,
    pub power: Mutex<AppPower>,
    pub input: Mutex<InputGuard>,
    pub overlay_labels: Mutex<Vec<String>>,
    pub transition: Mutex<()>,
    pub tray: Mutex<Option<tray::TrayHandles>>,
    pub config_dir: Mutex<Option<std::path::PathBuf>>,
    /// Generation of the monitor poller. Incremented on every lock/unlock so a
    /// stale poller thread exits instead of touching overlays.
    pub monitor_watch: AtomicU64,
    /// Generation of the AC/battery poller while locked.
    pub power_watch: AtomicU64,
}

/// How often the monitor layout is checked while locked.
const MONITOR_POLL_INTERVAL: Duration = Duration::from_millis(1000);

/// Poll the monitor layout while locked and rebuild overlays when it changes.
/// Tauri/tao expose no monitor add/remove event to the app, so polling is used.
/// The thread stops as soon as the app unlocks or a new lock starts a new poller.
fn start_monitor_watch(app: &AppHandle, state: &AppState) {
    let generation = state.monitor_watch.fetch_add(1, Ordering::SeqCst) + 1;
    let mut previous = shield::monitor_layout(app).unwrap_or_default();
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(MONITOR_POLL_INTERVAL);
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        if state.monitor_watch.load(Ordering::SeqCst) != generation {
            return;
        }
        let current = match shield::monitor_layout(&app) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if current == previous {
            continue;
        }
        // Serialize with lock/unlock transitions; never rebuild when unlocked.
        let Ok(_transition) = transition_guard(&state) else {
            return;
        };
        if state.monitor_watch.load(Ordering::SeqCst) != generation {
            return;
        }
        let locked = state.core.lock().map(|g| g.is_locked()).unwrap_or(false);
        if !locked {
            return;
        }
        if !shield::should_rebuild(locked, &previous, &current) {
            previous = current;
            continue;
        }
        match shield::sync_overlays(&app) {
            Ok(labels) => {
                if let Ok(mut slot) = state.overlay_labels.lock() {
                    *slot = labels;
                }
                previous = current;
                let _ = app.emit("overlays-rebuilt", true);
            }
            Err(err) => {
                eprintln!("away-shield-mac: rebuild overlays failed: {err}");
                let _ = app.emit("overlay-rebuild-failed", err);
                // Retry on the next tick.
                // sync_overlays already restored the previously focused overlay
                // on success. Only pull focus back if the rebuild failed and
                // no shield still has it, so a secondary screen keeps the PIN.
                let _ = shield::reclaim_shield_focus(&app, None);
            }
        }
    });
}

fn stop_monitor_watch(state: &AppState) {
    state.monitor_watch.fetch_add(1, Ordering::SeqCst);
}

/// How often AC vs battery is re-checked while locked.
const POWER_POLL_INTERVAL: Duration = Duration::from_secs(5);

/// Apply keep_awake / display_on gated by the current power source.
/// On battery (or unknown source), assertions are released so the Mac can sleep.
fn apply_power_for_lock(state: &AppState) -> Result<(), String> {
    let (keep_awake, display_on) = {
        let s = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?;
        (s.keep_awake, s.display_on)
    };
    let source = detect_power_source();
    let (eff_keep, eff_display) = effective_assertions(keep_awake, display_on, source);
    let mut power = state
        .power
        .lock()
        .map_err(|_| "power poisoned".to_string())?;
    power
        .set(eff_keep, eff_display)
        .map_err(|err| format!("power assertion failed: {err}"))
}

/// Poll power source while locked. On AC↔battery changes, re-apply or release
/// sleep assertions. Stops on unlock (generation bump) or when the app drops.
fn start_power_watch(app: &AppHandle, state: &AppState) {
    let generation = state.power_watch.fetch_add(1, Ordering::SeqCst) + 1;
    let mut last_source = detect_power_source();
    // Initial apply already happened in arm_lock; still record the source.
    let app = app.clone();
    std::thread::Builder::new()
        .name("power-source-watch".into())
        .spawn(move || loop {
            std::thread::sleep(POWER_POLL_INTERVAL);
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            if state.power_watch.load(Ordering::SeqCst) != generation {
                return;
            }
            // Serialize with lock/unlock so an unlock cannot clear the
            // assertions and then have this thread put them back.
            let Ok(_transition) = transition_guard(&state) else {
                return;
            };
            if state.power_watch.load(Ordering::SeqCst) != generation {
                return;
            }
            let locked = state.core.lock().map(|g| g.is_locked()).unwrap_or(false);
            if !locked {
                return;
            }
            let source = detect_power_source();
            if source == last_source {
                continue;
            }
            last_source = source;
            if let Err(err) = apply_power_for_lock(&state) {
                eprintln!("away-shield-mac: power re-apply failed: {err}");
                let _ = app.emit("power-assertion-failed", err);
            } else {
                let _ = app.emit(
                    "power-source-changed",
                    power::power_source_label(source),
                );
            }
        })
        .ok();
}

fn stop_power_watch(state: &AppState) {
    state.power_watch.fetch_add(1, Ordering::SeqCst);
}

fn map_err(err: impl ToString) -> String {
    err.to_string()
}

fn transition_guard<'a>(state: &'a AppState) -> Result<MutexGuard<'a, ()>, String> {
    state
        .transition
        .lock()
        .map_err(|_| "transition poisoned".to_string())
}

pub fn show_main_window(app: &AppHandle) {
    let _ = shield::show_main(app);
}

/// Spawn an async lock from tray / hotkey.
pub fn request_lock_async(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        match arm_lock(app.clone(), &state).await {
            Ok(LockOutcome::Locked) => {}
            Ok(LockOutcome::NeedsPinSetup) => {
                show_main_window(&app);
                let _ = app.emit("needs-pin-setup", true);
                if let Some(w) = app.get_webview_window(shield::MAIN_LABEL) {
                    let _ = w.emit("needs-pin-setup", true);
                }
            }
            Err(err) => {
                let _ = app.emit("lock-failed", err.clone());
                show_main_window(&app);
                if let Some(w) = app.get_webview_window(shield::MAIN_LABEL) {
                    let _ = w.emit("lock-failed", err);
                }
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockOutcome {
    Locked,
    NeedsPinSetup,
}

/// Arm the shield. Shared by `lock`, tray, and hotkey.
async fn arm_lock(app: AppHandle, state: &AppState) -> Result<LockOutcome, String> {
    let _transition = transition_guard(state)?;

    {
        let mut core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
        match core.request_lock().map_err(map_err)? {
            LockDecision::NeedsPinSetup => return Ok(LockOutcome::NeedsPinSetup),
            LockDecision::Lock => {}
        }
    }

    if let Err(err) = apply_power_for_lock(state) {
        state
            .core
            .lock()
            .map_err(|_| "core poisoned".to_string())?
            .force_unlocked();
        return Err(err);
    }

    match shield::show_overlays(&app) {
        Ok(labels) => {
            *state
                .overlay_labels
                .lock()
                .map_err(|_| "overlays poisoned".to_string())? = labels;
        }
        Err(err) => {
            let _ = state.power.lock().map(|mut p| p.clear());
            state
                .core
                .lock()
                .map_err(|_| "core poisoned".to_string())?
                .force_unlocked();
            let _ = shield::hide_overlays(&app);
            let _ = shield::show_main(&app);
            return Err(err);
        }
    }

    // Input interception — soft-fail: lock still engages if Accessibility is denied.
    let input_warning = {
        let input = state
            .input
            .lock()
            .map_err(|_| "input poisoned".to_string())?;
        match input.start() {
            Ok(()) => None,
            Err(msg) => Some(msg),
        }
    };

    // Re-assert primary focus after hide(main) / secondary overlays.
    let _ = shield::focus_primary(&app);

    {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?
            .clone();
        tray::refresh(&app, &settings);
    }

    start_monitor_watch(&app, state);
    start_power_watch(&app, state);

    let _ = app.emit("shield-locked", true);
    // Push current AI agent cards so the lock overlay does not wait for the next poll.
    ai_status::publish(&app, true);
    if let Some(msg) = input_warning {
        let _ = app.emit("input-guard-warning", msg);
    }

    Ok(LockOutcome::Locked)
}

fn clear_lock(app: &AppHandle, state: &AppState) -> Result<(), String> {
    stop_monitor_watch(state);
    stop_power_watch(state);
    {
        let input = state
            .input
            .lock()
            .map_err(|_| "input poisoned".to_string())?;
        input.stop();
    }
    {
        let mut power = state
            .power
            .lock()
            .map_err(|_| "power poisoned".to_string())?;
        power.clear().map_err(map_err)?;
    }

    shield::hide_overlays(app)?;
    *state
        .overlay_labels
        .lock()
        .map_err(|_| "overlays poisoned".to_string())? = Vec::new();
    shield::show_main(app)?;

    {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?
            .clone();
        tray::refresh(app, &settings);
    }

    let _ = app.emit("shield-locked", false);
    Ok(())
}

// ─── Frontend-facing status ───────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub has_pin: bool,
    pub locked: bool,
    pub settings: Settings,
    pub touch_id: touch_id::TouchIdStatus,
    pub input_guard_active: bool,
}

#[tauri::command]
fn get_status(state: State<'_, AppState>) -> Result<AppStatus, String> {
    let core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
    let settings = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .clone();
    let input_guard_active = state
        .input
        .lock()
        .map_err(|_| "input poisoned".to_string())?
        .is_active();
    Ok(AppStatus {
        has_pin: core.has_pin().map_err(map_err)?,
        locked: core.is_locked(),
        settings,
        touch_id: touch_id::status(),
        input_guard_active,
    })
}

#[tauri::command]
fn has_pin(state: State<'_, AppState>) -> Result<bool, String> {
    state
        .core
        .lock()
        .map_err(|_| "core poisoned".to_string())?
        .has_pin()
        .map_err(map_err)
}

#[tauri::command]
fn is_locked(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state
        .core
        .lock()
        .map_err(|_| "core poisoned".to_string())?
        .is_locked())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|_| "settings poisoned".to_string())
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    next: Settings,
) -> Result<Settings, String> {
    apply_settings_update(&app, &state, next)
}

fn apply_settings_update(
    app: &AppHandle,
    state: &AppState,
    mut next: Settings,
) -> Result<Settings, String> {
    let prev_launch = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .launch_at_login;
    // An empty hotkey means "keep the current one" rather than an error.
    if next.hotkey.trim().is_empty() {
        next.hotkey = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?
            .hotkey
            .clone();
    }
    next.sanitize();
    let prev_hotkey = state
        .settings
        .lock()
        .map_err(|_| "settings poisoned".to_string())?
        .hotkey
        .clone();

    // Switch the shortcut first. If the new one is invalid or cannot be
    // registered, the previous shortcut stays registered and nothing is saved.
    if next.hotkey != prev_hotkey {
        hotkey::replace_current(&app, &prev_hotkey, &next.hotkey)?;
    }

    if let Ok(Some(dir)) = state.config_dir.lock().map(|g| g.clone()) {
        if let Err(err) = settings_store::save_to_dir(&dir, &next) {
            // Roll the shortcut back so disk and runtime stay consistent.
            if next.hotkey != prev_hotkey {
                let _ = hotkey::replace_current(&app, &next.hotkey, &prev_hotkey);
            }
            return Err(map_err(err));
        }
    }

    {
        let mut s = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?;
        *s = next.clone();
    }

    let launch_changed = prev_launch != next.launch_at_login;

    tray::refresh(&app, &next);
    // Backend-applied settings (macOS / desktop). Only touch the login item
    // when the preference changed, so menu toggles do not rewrite it.
    if launch_changed {
        if let Err(err) = autostart::apply(&app, next.launch_at_login) {
            // Surface but keep the rest of the settings — frontend can retry.
            let _ = app.emit("autostart-failed", err.clone());
            let _ = app.emit("settings-changed", next.clone());
            return Err(err);
        }
    }
    // If locked, re-evaluate sleep assertions (settings and/or power source).
    // Same transition lock as unlock, so a settings change cannot restore
    // assertions after the shield has already been unlocked.
    if let Ok(_transition) = transition_guard(state) {
        let locked = state
            .core
            .lock()
            .map(|g| g.is_locked())
            .unwrap_or(false);
        if locked {
            if let Err(err) = apply_power_for_lock(state) {
                eprintln!("away-shield-mac: power re-apply after settings failed: {err}");
                let _ = app.emit("power-assertion-failed", err);
            }
        }
    }

    let _ = app.emit("settings-changed", next.clone());
    Ok(next)
}

/// Apply a change from the menu bar through the same path as
/// update_settings: sanitize (mirrors), hotkey rules, save, tray refresh,
/// and settings-changed so open windows update.
pub(crate) fn update_settings_from_menu(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let mut next = match state.settings.lock() {
        Ok(s) => s.clone(),
        Err(_) => return,
    };
    change(&mut next);
    if let Err(err) = apply_settings_update(app, &state, next) {
        eprintln!("away-shield-mac: menu settings update failed: {err}");
        let _ = app.emit("settings-update-failed", err);
        // Re-sync checks with the unchanged settings.
        if let Ok(s) = state.settings.lock() {
            tray::refresh(app, &s);
        }
    }
}

#[tauri::command]
fn set_pin(
    state: State<'_, AppState>,
    pin: String,
    current_pin: Option<String>,
) -> Result<(), String> {
    let mut core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
    core.set_pin(&pin, current_pin.as_deref())
}

#[tauri::command]
fn verify_user_pin(state: State<'_, AppState>, pin: String) -> Result<bool, String> {
    state
        .core
        .lock()
        .map_err(|_| "core poisoned".to_string())?
        .verify_user_pin(&pin)
        .map_err(map_err)
}

#[tauri::command]
async fn lock(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    match arm_lock(app, state.inner()).await? {
        LockOutcome::Locked => Ok("locked".into()),
        LockOutcome::NeedsPinSetup => Ok("needs_pin_setup".into()),
    }
}

#[tauri::command]
async fn unlock_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    pin: String,
) -> Result<bool, String> {
    let _transition = transition_guard(&state)?;
    let ok = {
        let mut core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
        core.unlock_from_lock_screen(&pin).map_err(map_err)?
    };
    if !ok {
        return Ok(false);
    }
    clear_lock(&app, &state)?;
    Ok(true)
}

/// Touch ID unlock path. Requires a PIN to be set; never fakes success.
#[tauri::command]
async fn unlock_touch_id(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _transition = transition_guard(&state)?;

    {
        let touch_enabled = state
            .settings
            .lock()
            .map_err(|_| "settings poisoned".to_string())?
            .touch_id_enabled;
        let core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
        touch_id::check_touch_id_gate(touch_enabled, core.has_pin().map_err(map_err)?)?;
        if !core.is_locked() {
            return Err("当前未锁定".into());
        }
    }
    // Release the transition lock while the system prompt is up so a PIN
    // unlock is not blocked by a pending Touch ID prompt.
    drop(_transition);

    // Ok only when LocalAuthentication reports success.
    touch_id::evaluate("解锁 Away Shield").await?;

    let _transition = transition_guard(&state)?;
    {
        let mut core = state.core.lock().map_err(|_| "core poisoned".to_string())?;
        if !core.is_locked() {
            // Unlocked meanwhile (e.g. PIN). Nothing more to do.
            return Ok(());
        }
        // Biometric success → unlock without touching the stored PIN.
        core.force_unlocked();
    }
    clear_lock(&app, &state)?;
    Ok(())
}

#[tauri::command]
fn touch_id_status() -> touch_id::TouchIdStatus {
    touch_id::status()
}

#[tauri::command]
fn focus_lock_overlay(app: AppHandle, label: Option<String>) -> Result<(), String> {
    match label.as_deref() {
        Some(l) if shield::is_overlay_label(l) => shield::focus_overlay(&app, l),
        Some(_) => Err("not a shield overlay label".into()),
        None => shield::focus_primary(&app),
    }
}

fn build_unlock(config_dir: Option<&std::path::Path>) -> AppUnlock {
    #[cfg(target_os = "macos")]
    {
        let path = config_dir
            .map(settings_store::pin_path)
            .unwrap_or_else(|| std::env::temp_dir().join("away-shield-mac-pin.hash"));
        AppCore::new(FilePinStore { path })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = config_dir;
        AppCore::new(MemoryPinStore::default())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState {
        core: Mutex::new(build_unlock(None)),
        settings: Mutex::new(Settings::default()),
        power: Mutex::new(PowerGuard::new(build_platform_backend())),
        input: Mutex::new(InputGuard::new()),
        overlay_labels: Mutex::new(Vec::new()),
        transition: Mutex::new(()),
        tray: Mutex::new(None),
        config_dir: Mutex::new(None),
        monitor_watch: AtomicU64::new(0),
        power_watch: AtomicU64::new(0),
    };

    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            let config_dir = app.path().app_config_dir().ok();
            if let Some(ref dir) = config_dir {
                let loaded = settings_store::load_from_dir(dir);
                if let Ok(mut s) = app.state::<AppState>().settings.lock() {
                    *s = loaded;
                }
                // Rebuild unlock with the real PIN path (macOS file store).
                #[cfg(target_os = "macos")]
                {
                    if let Ok(mut core) = app.state::<AppState>().core.lock() {
                        *core = build_unlock(Some(dir.as_path()));
                    }
                }
                if let Ok(mut slot) = app.state::<AppState>().config_dir.lock() {
                    *slot = Some(dir.clone());
                }
            }

            if let Err(err) = app.handle().plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None::<Vec<&str>>,
            )) {
                eprintln!("away-shield-mac: autostart plugin failed: {err}");
            }

            // Updater: never check on startup — frontend calls check_for_update.
            if let Err(err) = app
                .handle()
                .plugin(tauri_plugin_updater::Builder::new().build())
            {
                eprintln!("away-shield-mac: updater plugin failed: {err}");
            }

            ai_status::start_watcher(app.handle());

            if let Err(err) = hotkey::install_plugin(app.handle()) {
                eprintln!("away-shield-mac: global-shortcut plugin failed: {err}");
            } else {
                let hotkey = app
                    .state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| s.hotkey.clone())
                    .unwrap_or_else(|_| Settings::default().hotkey);
                hotkey::register_current(app.handle(), &hotkey);
            }

            match tray::install(app) {
                Ok(handles) => {
                    if let Ok(mut slot) = app.state::<AppState>().tray.lock() {
                        *slot = Some(handles);
                    }
                }
                Err(err) => eprintln!("away-shield-mac: tray failed: {err}"),
            }

            let boot = app
                .state::<AppState>()
                .settings
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();
            tray::apply_menu_bar_icon(app.handle(), boot.show_menubar_icon);
            if let Err(err) = autostart::apply(app.handle(), boot.launch_at_login) {
                eprintln!("away-shield-mac: apply launch_at_login failed: {err}");
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if shield::is_overlay_label(window.label()) {
                        let locked = window
                            .try_state::<AppState>()
                            .and_then(|s| s.core.lock().ok().map(|g| g.is_locked()))
                            .unwrap_or(false);
                        if locked {
                            api.prevent_close();
                        }
                        return;
                    }
                    if window.label() == shield::MAIN_LABEL {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                WindowEvent::Focused(false) => {
                    // Any shield lost focus. If another shield (e.g. a sink) is
                    // now key, leave it alone so that screen can take the PIN.
                    // Only reclaim when focus left the shield set entirely.
                    if !shield::is_overlay_label(window.label()) {
                        return;
                    }
                    let locked = window
                        .try_state::<AppState>()
                        .and_then(|s| s.core.lock().ok().map(|g| g.is_locked()))
                        .unwrap_or(false);
                    if !locked {
                        return;
                    }
                    let app = window.app_handle().clone();
                    let lost = window.label().to_string();
                    std::thread::spawn(move || {
                        // Let the newly focused sibling become key first.
                        std::thread::sleep(Duration::from_millis(40));
                        let _ = shield::reclaim_shield_focus(&app, Some(&lost));
                    });
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            has_pin,
            is_locked,
            get_settings,
            update_settings,
            set_pin,
            verify_user_pin,
            lock,
            unlock_pin,
            unlock_touch_id,
            touch_id_status,
            focus_lock_overlay,
            updater::check_for_update,
            updater::download_and_install_update,
            ai_status::get_ai_status,
            ai_status::get_connected_ai_tools,
            power::get_power_source,
        ])
        .build(tauri::generate_context!())
        .expect("error while building away-shield-mac")
        .run(|app_handle, event| {
            match event {
                tauri::RunEvent::ExitRequested { api, .. } => {
                    let locked = app_handle
                        .try_state::<AppState>()
                        .and_then(|s| s.core.lock().ok().map(|g| g.is_locked()))
                        .unwrap_or(false);
                    if locked {
                        // Safe behavior: block silent quit while locked.
                        api.prevent_exit();
                        let _ = app_handle.emit(
                            "quit-blocked",
                            "锁定期间不能退出，请先解锁。",
                        );
                        let _ = shield::reclaim_shield_focus(app_handle, None);
                    }
                }
                tauri::RunEvent::Exit => {
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        if let Ok(input) = state.input.lock() {
                            input.stop();
                        }
                        if let Ok(mut power) = state.power.lock() {
                            let _ = power.clear();
                        }
                        stop_monitor_watch(&state);
                        stop_power_watch(&state);
                    }
                }
                _ => {}
            }
        });
}

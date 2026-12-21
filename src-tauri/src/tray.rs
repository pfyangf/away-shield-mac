//! Menu bar (tray) entry, following 设计说明.md §8.1.
//!
//! Unlocked:
//!   Away Shield · 未锁定        (disabled title)
//!   锁定屏幕            ⇧⌘L
//!   锁屏外观 ▸  午夜山脊 / 琥珀暮光 / 青瓷微澜 / 磨砂玻璃 / 透明 (check on current)
//!   ✓ 保持唤醒 / 保持屏幕常亮 / 简洁锁屏 / 锁屏显示 AI 任务状态
//!   设置…                ⌘,
//!   退出 Away Shield      ⌘Q
//!
//! Locked:
//!   Away Shield · 已锁定
//!   锁定屏幕            (disabled)
//!   设置…                (disabled)
//!   退出 Away Shield（请先解锁） (disabled)
//!
//! Left click keeps the previous behavior: unlocked opens settings, locked
//! focuses the shield. On macOS a left click opens the menu by default, so the
//! tray is built with show_menu_on_left_click(false); the menu opens on right
//! click (macOS also opens it on control-click).

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager};

use crate::settings::{Appearance, Settings};
use crate::{request_lock_async, show_main_window, AppState};

/// Menu bar template icon (256×256 RGBA PNG, black on transparency).
pub const MENUBAR_TEMPLATE_PNG: &[u8] =
    include_bytes!("../../public/assets/menubar-template.png");

pub const APPEARANCE_ID_PREFIX: &str = "appearance:";

pub fn appearance_label(a: Appearance) -> &'static str {
    match a {
        Appearance::Midnight => "午夜山脊",
        Appearance::Amber => "琥珀暮光",
        Appearance::Celadon => "青瓷微澜",
        Appearance::Frosted => "磨砂玻璃",
        Appearance::Transparent => "透明",
    }
}

pub fn appearance_id(a: Appearance) -> String {
    format!("{APPEARANCE_ID_PREFIX}{}", a.as_str())
}

pub fn appearance_from_id(id: &str) -> Option<Appearance> {
    let key = id.strip_prefix(APPEARANCE_ID_PREFIX)?;
    Appearance::ALL.into_iter().find(|a| a.as_str() == key)
}

/// Convert a stored hotkey (`Shift+Command+L`) into a menu accelerator.
pub fn hotkey_accelerator(hotkey: &str) -> Option<String> {
    let parts: Vec<&str> = hotkey
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let accel = parts
        .iter()
        .map(|p| match p.to_ascii_lowercase().as_str() {
            "command" | "cmd" | "super" | "meta" | "commandorcontrol" | "cmdorctrl" => {
                "CmdOrCtrl".to_string()
            }
            "control" | "ctrl" => "Control".to_string(),
            "shift" => "Shift".to_string(),
            "alt" | "option" => "Alt".to_string(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+");
    Some(accel)
}

pub fn status_title(locked: bool) -> &'static str {
    if locked {
        "Away Shield · 已锁定"
    } else {
        "Away Shield · 未锁定"
    }
}

pub fn quit_text(locked: bool) -> &'static str {
    if locked {
        "退出 Away Shield（请先解锁）"
    } else {
        "退出 Away Shield"
    }
}

pub struct TrayHandles {
    pub icon: TrayIcon,
    pub menu: Menu<tauri::Wry>,
    pub locked_menu: Menu<tauri::Wry>,
    pub lock_items: Vec<MenuItem<tauri::Wry>>,
    pub appearance_items: Vec<(Appearance, CheckMenuItem<tauri::Wry>)>,
    pub keep_awake_item: CheckMenuItem<tauri::Wry>,
    pub display_on_item: CheckMenuItem<tauri::Wry>,
    pub minimal_item: CheckMenuItem<tauri::Wry>,
    pub ai_status_item: CheckMenuItem<tauri::Wry>,
    /// Last menu set on the tray: Some(true) = locked menu.
    pub showing_locked: std::sync::Mutex<Option<bool>>,
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    if let Some(a) = appearance_from_id(id) {
        crate::update_settings_from_menu(app, |s| s.appearance = a);
        return;
    }
    match id {
        "lock" => request_lock_async(app),
        "toggle_keep_awake" => {
            crate::update_settings_from_menu(app, |s| s.keep_awake = !s.keep_awake)
        }
        "toggle_display_on" => {
            crate::update_settings_from_menu(app, |s| s.display_on = !s.display_on)
        }
        "toggle_minimal" => crate::update_settings_from_menu(app, |s| s.minimal = !s.minimal),
        "toggle_ai_status" => {
            crate::update_settings_from_menu(app, |s| s.ai_status = !s.ai_status)
        }
        "settings" => {
            if is_locked(app) {
                let _ = crate::shield::reclaim_shield_focus(app, None);
                return;
            }
            show_main_window(app);
        }
        "quit" => {
            // Safe behavior: do not quit while locked (would drop the shield).
            if is_locked(app) {
                let _ = app.emit("quit-blocked", "锁定期间不能退出，请先解锁。");
                let _ = crate::shield::reclaim_shield_focus(app, None);
                return;
            }
            app.exit(0);
        }
        _ => {}
    }
}

pub fn install(app: &mut App) -> tauri::Result<TrayHandles> {
    let settings = app
        .try_state::<AppState>()
        .and_then(|s| s.settings.lock().ok().map(|g| g.clone()))
        .unwrap_or_default();
    let lock_accel = hotkey_accelerator(&settings.hotkey);

    // Unlocked menu
    let status = MenuItem::with_id(app, "status", status_title(false), false, None::<&str>)?;
    let lock_item = MenuItem::with_id(app, "lock", "锁定屏幕", true, lock_accel.as_deref())?;

    let mut appearance_items = Vec::new();
    for a in Appearance::ALL {
        appearance_items.push((
            a,
            CheckMenuItem::with_id(
                app,
                appearance_id(a),
                appearance_label(a),
                true,
                settings.appearance == a,
                None::<&str>,
            )?,
        ));
    }
    let appearance_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = appearance_items
        .iter()
        .map(|(_, i)| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let appearance_menu = Submenu::with_items(app, "锁屏外观", true, &appearance_refs)?;

    let keep_awake_item = CheckMenuItem::with_id(
        app,
        "toggle_keep_awake",
        "保持唤醒",
        true,
        settings.keep_awake,
        None::<&str>,
    )?;
    let display_on_item = CheckMenuItem::with_id(
        app,
        "toggle_display_on",
        "保持屏幕常亮",
        true,
        settings.display_on,
        None::<&str>,
    )?;
    let minimal_item = CheckMenuItem::with_id(
        app,
        "toggle_minimal",
        "简洁锁屏",
        true,
        settings.minimal,
        None::<&str>,
    )?;
    let ai_status_item = CheckMenuItem::with_id(
        app,
        "toggle_ai_status",
        "锁屏显示 AI 任务状态",
        true,
        settings.ai_status,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, "settings", "设置…", true, Some("CmdOrCtrl+Comma"))?;
    let quit_item = MenuItem::with_id(app, "quit", quit_text(false), true, Some("CmdOrCtrl+Q"))?;

    let (s1, s2, s3, s4) = (
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
    );
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &s1,
            &lock_item,
            &s2,
            &appearance_menu,
            &s3,
            &keep_awake_item,
            &display_on_item,
            &minimal_item,
            &ai_status_item,
            &s4,
            &settings_item,
            &quit_item,
        ],
    )?;

    // Locked menu (as in shots/menubar.png)
    let l_status = MenuItem::with_id(app, "status_locked", status_title(true), false, None::<&str>)?;
    let l_lock = MenuItem::with_id(app, "lock", "锁定屏幕", false, lock_accel.as_deref())?;
    let l_settings = MenuItem::with_id(app, "settings", "设置…", false, Some("CmdOrCtrl+Comma"))?;
    let l_quit = MenuItem::with_id(app, "quit", quit_text(true), false, Some("CmdOrCtrl+Q"))?;
    let (ls1, ls2) = (
        PredefinedMenuItem::separator(app)?,
        PredefinedMenuItem::separator(app)?,
    );
    let locked_menu =
        Menu::with_items(app, &[&l_status, &ls1, &l_lock, &ls2, &l_settings, &l_quit])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Away Shield")
        .on_menu_event(|app, event| handle_menu_event(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if is_locked(app) {
                    let _ = crate::shield::reclaim_shield_focus(app, None);
                } else {
                    show_main_window(app);
                }
            }
        });

    // Design §8.1: black-and-white template icon, embedded at compile time from
    // public/assets/menubar-template.png (not modified). Template mode lets
    // macOS recolor it for light/dark menu bars.
    match tauri::image::Image::from_bytes(MENUBAR_TEMPLATE_PNG) {
        Ok(icon) => {
            builder = builder.icon_templated(icon);
        }
        Err(err) => {
            eprintln!("away-shield-mac: menu bar template icon failed to decode: {err}");
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
        }
    }

    let icon = builder.build(app)?;
    Ok(TrayHandles {
        icon,
        menu,
        locked_menu,
        lock_items: vec![lock_item, l_lock],
        appearance_items,
        keep_awake_item,
        display_on_item,
        minimal_item,
        ai_status_item,
        showing_locked: std::sync::Mutex::new(Some(false)),
    })
}

fn is_locked(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|s| s.core.lock().ok().map(|g| g.is_locked()))
        .unwrap_or(false)
}

/// Refresh menu labels, checks, enabled state, which menu is shown, and the
/// menu-bar icon visibility.
pub fn refresh(app: &AppHandle, settings: &Settings) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let locked = state.core.lock().map(|g| g.is_locked()).unwrap_or(false);
    let Ok(tray) = state.tray.lock() else {
        return;
    };
    let Some(h) = tray.as_ref() else {
        return;
    };

    for item in &h.lock_items {
        let _ = item.set_enabled(!locked);
        let _ = item.set_accelerator(hotkey_accelerator(&settings.hotkey));
    }
    for (a, item) in &h.appearance_items {
        let _ = item.set_checked(*a == settings.appearance);
    }
    let _ = h.keep_awake_item.set_checked(settings.keep_awake);
    let _ = h.display_on_item.set_checked(settings.display_on);
    let _ = h.minimal_item.set_checked(settings.minimal);
    let _ = h.ai_status_item.set_checked(settings.ai_status);

    if let Ok(mut showing) = h.showing_locked.lock() {
        if *showing != Some(locked) {
            let menu = if locked { &h.locked_menu } else { &h.menu };
            if h.icon.set_menu(Some(menu.clone())).is_ok() {
                *showing = Some(locked);
            }
        }
    }
    let _ = h.icon.set_visible(settings.show_menubar_icon);
}

/// Apply only the menu-bar icon visibility from settings.
pub fn apply_menu_bar_icon(app: &AppHandle, visible: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if let Ok(tray) = state.tray.lock() {
        if let Some(h) = tray.as_ref() {
            let _ = h.icon.set_visible(visible);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menubar_template_decodes() {
        assert!(MENUBAR_TEMPLATE_PNG.starts_with(&[0x89, b'P', b'N', b'G']));
        let img = tauri::image::Image::from_bytes(MENUBAR_TEMPLATE_PNG).expect("decode template");
        assert_eq!((img.width(), img.height()), (256, 256));
    }

    #[test]
    fn appearance_ids_round_trip() {
        for a in Appearance::ALL {
            assert_eq!(appearance_from_id(&appearance_id(a)), Some(a));
        }
        assert_eq!(appearance_from_id("appearance:neon"), None);
        assert_eq!(appearance_from_id("lock"), None);
    }

    #[test]
    fn appearance_labels_match_design() {
        let labels: Vec<&str> = Appearance::ALL.iter().map(|a| appearance_label(*a)).collect();
        assert_eq!(labels, vec!["午夜山脊", "琥珀暮光", "青瓷微澜", "磨砂玻璃", "透明"]);
    }

    #[test]
    fn hotkey_accelerator_conversion() {
        assert_eq!(hotkey_accelerator("Shift+Command+L").as_deref(), Some("Shift+CmdOrCtrl+L"));
        assert_eq!(hotkey_accelerator("Control+Alt+K").as_deref(), Some("Control+Alt+K"));
        assert_eq!(hotkey_accelerator("L"), None);
        assert_eq!(hotkey_accelerator(""), None);
    }

    #[test]
    fn titles_follow_lock_state() {
        assert_eq!(status_title(false), "Away Shield · 未锁定");
        assert_eq!(status_title(true), "Away Shield · 已锁定");
        assert_eq!(quit_text(false), "退出 Away Shield");
        assert_eq!(quit_text(true), "退出 Away Shield（请先解锁）");
    }
}

//! Global hotkey registration (default ⇧⌘L).
//!
//! Changing the shortcut never drops the old one before the new one is known
//! to be valid and registered:
//! 1. Parse the new shortcut. Invalid → error, old stays registered.
//! 2. Register the new shortcut. Failure → error, old stays registered.
//! 3. Only then unregister the old shortcut.

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::settings::DEFAULT_HOTKEY;
use crate::request_lock_async;

pub fn install_plugin(app: &AppHandle) -> tauri::Result<()> {
    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                let configured = app
                    .try_state::<crate::AppState>()
                    .and_then(|s| s.settings.lock().ok().map(|g| g.hotkey.clone()))
                    .unwrap_or_else(|| DEFAULT_HOTKEY.to_string());
                if let Ok(expected) = configured.parse::<Shortcut>() {
                    if *shortcut == expected {
                        request_lock_async(app);
                    }
                }
            })
            .build(),
    )
}

/// Startup registration. Falls back to the default shortcut if the stored
/// one is invalid or cannot be registered.
pub fn register_current(app: &AppHandle, hotkey: &str) {
    let shortcut = match hotkey.parse::<Shortcut>() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("away-shield-mac: invalid stored hotkey {hotkey:?}: {err}");
            match DEFAULT_HOTKEY.parse::<Shortcut>() {
                Ok(s) => s,
                Err(_) => return,
            }
        }
    };
    if let Err(err) = app.global_shortcut().register(shortcut) {
        eprintln!("away-shield-mac: register hotkey failed: {err}");
    }
}

/// Abstraction over the OS shortcut registry so the decision logic is testable.
pub trait ShortcutRegistry {
    fn is_registered(&self, shortcut: &Shortcut) -> bool;
    fn register(&self, shortcut: Shortcut) -> Result<(), String>;
    fn unregister(&self, shortcut: Shortcut) -> Result<(), String>;
}

struct TauriRegistry<'a>(&'a AppHandle);

impl ShortcutRegistry for TauriRegistry<'_> {
    fn is_registered(&self, shortcut: &Shortcut) -> bool {
        self.0.global_shortcut().is_registered(*shortcut)
    }
    fn register(&self, shortcut: Shortcut) -> Result<(), String> {
        self.0
            .global_shortcut()
            .register(shortcut)
            .map_err(|e| e.to_string())
    }
    fn unregister(&self, shortcut: Shortcut) -> Result<(), String> {
        self.0
            .global_shortcut()
            .unregister(shortcut)
            .map_err(|e| e.to_string())
    }
}

/// Replace `previous` with `next`. On error the previous shortcut is still
/// registered (best effort if it was not registered before).
pub fn replace_hotkey<R: ShortcutRegistry>(
    registry: &R,
    previous: &str,
    next: &str,
) -> Result<(), String> {
    let next_shortcut: Shortcut = next
        .trim()
        .parse()
        .map_err(|e| format!("快捷键 {next:?} 无效: {e}"))?;
    let prev_shortcut: Option<Shortcut> = previous.trim().parse().ok();

    if prev_shortcut == Some(next_shortcut) {
        // Same shortcut (possibly written differently): make sure it is registered.
        if !registry.is_registered(&next_shortcut) {
            registry
                .register(next_shortcut)
                .map_err(|e| format!("注册快捷键 {next:?} 失败: {e}"))?;
        }
        return Ok(());
    }

    if !registry.is_registered(&next_shortcut) {
        registry
            .register(next_shortcut)
            .map_err(|e| format!("注册快捷键 {next:?} 失败: {e}"))?;
    }

    if let Some(prev) = prev_shortcut {
        if registry.is_registered(&prev) {
            if let Err(err) = registry.unregister(prev) {
                eprintln!("away-shield-mac: unregister old hotkey {previous:?} failed: {err}");
            }
        }
    }
    Ok(())
}

pub fn replace_current(app: &AppHandle, previous: &str, next: &str) -> Result<(), String> {
    replace_hotkey(&TauriRegistry(app), previous, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeRegistry {
        registered: RefCell<Vec<Shortcut>>,
        fail_register: bool,
        log: RefCell<Vec<String>>,
    }

    impl ShortcutRegistry for FakeRegistry {
        fn is_registered(&self, s: &Shortcut) -> bool {
            self.registered.borrow().contains(s)
        }
        fn register(&self, s: Shortcut) -> Result<(), String> {
            self.log.borrow_mut().push(format!("register {s:?}"));
            if self.fail_register {
                return Err("taken".into());
            }
            self.registered.borrow_mut().push(s);
            Ok(())
        }
        fn unregister(&self, s: Shortcut) -> Result<(), String> {
            self.log.borrow_mut().push(format!("unregister {s:?}"));
            self.registered.borrow_mut().retain(|x| *x != s);
            Ok(())
        }
    }

    fn sc(s: &str) -> Shortcut {
        s.parse().unwrap()
    }

    fn with_default() -> FakeRegistry {
        let r = FakeRegistry::default();
        r.registered.borrow_mut().push(sc(DEFAULT_HOTKEY));
        r
    }

    #[test]
    fn invalid_new_hotkey_keeps_previous() {
        let r = with_default();
        assert!(replace_hotkey(&r, DEFAULT_HOTKEY, "Not+A+Key!!").is_err());
        assert!(replace_hotkey(&r, DEFAULT_HOTKEY, "").is_err());
        assert_eq!(*r.registered.borrow(), vec![sc(DEFAULT_HOTKEY)]);
        assert!(r.log.borrow().is_empty());
    }

    #[test]
    fn failed_registration_keeps_previous() {
        let mut r = with_default();
        r.fail_register = true;
        assert!(replace_hotkey(&r, DEFAULT_HOTKEY, "Control+Shift+K").is_err());
        assert_eq!(*r.registered.borrow(), vec![sc(DEFAULT_HOTKEY)]);
    }

    #[test]
    fn success_registers_new_before_unregistering_old() {
        let r = with_default();
        replace_hotkey(&r, DEFAULT_HOTKEY, "Control+Shift+K").unwrap();
        assert_eq!(*r.registered.borrow(), vec![sc("Control+Shift+K")]);
        let log = r.log.borrow();
        assert!(log[0].starts_with("register"));
        assert!(log[1].starts_with("unregister"));
    }

    #[test]
    fn same_shortcut_is_noop() {
        let r = with_default();
        replace_hotkey(&r, DEFAULT_HOTKEY, DEFAULT_HOTKEY).unwrap();
        assert!(r.log.borrow().is_empty());
        assert_eq!(*r.registered.borrow(), vec![sc(DEFAULT_HOTKEY)]);
    }
}

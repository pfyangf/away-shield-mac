//! Launch-at-login (macOS Login Item via tauri-plugin-autostart).
//!
//! On non-macOS targets this is a no-op stub so unit tests compile on Linux.

use tauri::AppHandle;

/// Enable or disable launch-at-login. Returns an error only when the plugin
/// call fails on a platform that supports it.
pub fn apply(app: &AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        let currently = manager.is_enabled().unwrap_or(false);
        if enabled == currently {
            return Ok(());
        }
        if enabled {
            manager
                .enable()
                .map_err(|e| format!("启用开机启动失败: {e}"))?;
        } else {
            manager
                .disable()
                .map_err(|e| format!("关闭开机启动失败: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, enabled);
        Ok(())
    }
}

/// Whether launch-at-login is currently enabled according to the OS.
#[allow(dead_code)]
pub fn is_enabled(app: &AppHandle) -> bool {
    #[cfg(desktop)]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().unwrap_or(false)
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        false
    }
}

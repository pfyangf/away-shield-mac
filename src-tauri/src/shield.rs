//! Fullscreen lock overlays — one WebviewWindow per monitor.
//!
//! Application-level shield (not the macOS system lock screen). Labels:
//! - `main` — control panel
//! - `shield-primary` — overlay on the primary monitor (PIN / Touch ID)
//! - `shield-sink-{n}` — additional monitors (also accept PIN / Touch ID)
//!
//! Any shield window may become key and call unlock; a successful unlock
//! tears down every overlay. Focus reclaim must not steal focus from a
//! sibling sink back to primary.
//!
//! Coverage (not verified on a real Mac):
//! - `visible_on_all_workspaces(true)` on every shield window.
//! - macOS: NSWindow level `NSScreenSaverWindowLevel` (1000, above the menu
//!   bar, status items, Dock and pop-up menus) plus collection behavior
//!   `CanJoinAllSpaces | FullScreenAuxiliary | Stationary`, so the shield is
//!   shown on every Space and over full-screen apps as far as public AppKit
//!   allows. Secure system surfaces (e.g. the login window, some system
//!   dialogs) are outside what an app-level window can cover.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN_LABEL: &str = "main";
pub const PRIMARY_LABEL: &str = "shield-primary";

pub fn is_overlay_label(label: &str) -> bool {
    label == PRIMARY_LABEL || label.starts_with("shield-sink-")
}

pub fn show_main(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(MAIN_LABEL) {
        let _ = w.unminimize();
        w.show().map_err(|e| e.to_string())?;
        let _ = w.set_focus();
    }
    Ok(())
}

pub fn hide_main(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(MAIN_LABEL) {
        w.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Focus the primary shield so the lock WebView receives keyboard input.
pub fn focus_primary(app: &AppHandle) -> Result<(), String> {
    focus_overlay(app, PRIMARY_LABEL)
}

/// Focus any shield overlay by label (`shield-primary` or `shield-sink-*`).
pub fn focus_overlay(app: &AppHandle, label: &str) -> Result<(), String> {
    if !is_overlay_label(label) {
        return Err(format!("not a shield overlay: {label}"));
    }
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.show();
        w.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err(format!("overlay not found: {label}"))
}

/// True if any shield overlay currently reports focus.
pub fn any_overlay_focused(app: &AppHandle) -> bool {
    app.webview_windows().iter().any(|(label, w)| {
        is_overlay_label(label) && w.is_focused().unwrap_or(false)
    })
}

/// Label of the focused shield overlay, if any.
pub fn focused_overlay_label(app: &AppHandle) -> Option<String> {
    app.webview_windows().iter().find_map(|(label, w)| {
        if is_overlay_label(label) && w.is_focused().unwrap_or(false) {
            Some(label.clone())
        } else {
            None
        }
    })
}

/// After focus left the app (no shield is key), bring a shield back.
/// Prefers `preferred` when that overlay still exists; otherwise primary.
pub fn reclaim_shield_focus(app: &AppHandle, preferred: Option<&str>) -> Result<(), String> {
    if any_overlay_focused(app) {
        return Ok(());
    }
    if let Some(label) = preferred {
        if app.get_webview_window(label).is_some() {
            return focus_overlay(app, label);
        }
    }
    focus_primary(app)
}

fn sink_label(i: usize) -> String {
    format!("shield-sink-{i}")
}

/// Geometry of one monitor in logical pixels, plus whether it is primary.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub primary: bool,
}

/// Snapshot of the current monitor layout (logical pixels).
pub fn monitor_layout(app: &AppHandle) -> Result<Vec<MonitorRect>, String> {
    let monitors = app
        .available_monitors()
        .map_err(|e| format!("list monitors: {e}"))?;
    let primary = app.primary_monitor().ok().flatten();

    let mut primary_assigned = false;
    let mut out = Vec::with_capacity(monitors.len());
    for (i, m) in monitors.iter().enumerate() {
        let is_primary = if let Some(ref p) = primary {
            !primary_assigned && p.position() == m.position() && p.size() == m.size()
        } else {
            !primary_assigned && i == 0
        };
        if is_primary {
            primary_assigned = true;
        }
        let scale = m.scale_factor();
        let scale = if scale == 0.0 { 1.0 } else { scale };
        out.push(MonitorRect {
            x: f64::from(m.position().x) / scale,
            y: f64::from(m.position().y) / scale,
            w: f64::from(m.size().width) / scale,
            h: f64::from(m.size().height) / scale,
            primary: is_primary,
        });
    }
    if !primary_assigned {
        if let Some(last) = out.last_mut() {
            last.primary = true;
        }
    }
    Ok(out)
}

/// Labels for a layout: primary monitor → `shield-primary`, others →
/// `shield-sink-{k}` in enumeration order. An empty layout (headless) still
/// yields one primary overlay.
pub fn plan_labels(layout: &[MonitorRect]) -> Vec<(String, Option<MonitorRect>)> {
    if layout.is_empty() {
        return vec![(PRIMARY_LABEL.to_string(), None)];
    }
    let mut sink = 0usize;
    layout
        .iter()
        .map(|m| {
            let label = if m.primary {
                PRIMARY_LABEL.to_string()
            } else {
                let l = sink_label(sink);
                sink += 1;
                l
            };
            (label, Some(m.clone()))
        })
        .collect()
}

/// Whether the overlay set must be rebuilt: only while locked and only when
/// the monitor layout changed. Pure, unit tested.
pub fn should_rebuild(locked: bool, previous: &[MonitorRect], current: &[MonitorRect]) -> bool {
    locked && previous != current
}

/// Create one overlay per monitor. Returns the labels that were created.
pub fn show_overlays(app: &AppHandle) -> Result<Vec<String>, String> {
    let layout = monitor_layout(app)?;
    let plan = plan_labels(&layout);
    let mut labels = Vec::new();
    for (label, rect) in &plan {
        if let Err(err) = build_overlay(app, label, rect.as_ref(), label == PRIMARY_LABEL) {
            let _ = hide_overlays(app);
            return Err(err);
        }
        labels.push(label.clone());
    }
    if !labels.iter().any(|l| l == PRIMARY_LABEL) {
        let _ = hide_overlays(app);
        return Err("no primary monitor overlay could be assigned".into());
    }

    // Initial lock: primary gets keyboard first; the user can click a sink.
    focus_primary(app)?;
    hide_main(app)?;

    Ok(labels)
}

/// Reconcile overlays with the current monitor layout while locked:
/// reposition/resize existing overlays, create overlays for new monitors and
/// hide overlays whose monitor disappeared. Focus is restored to the
/// previously focused overlay when it still exists.
pub fn sync_overlays(app: &AppHandle) -> Result<Vec<String>, String> {
    let previously_focused = focused_overlay_label(app);
    let layout = monitor_layout(app)?;
    let plan = plan_labels(&layout);
    let wanted: Vec<String> = plan.iter().map(|(l, _)| l.clone()).collect();

    // Hide overlays that are no longer needed first (frees sink labels).
    let existing: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|l| is_overlay_label(l))
        .cloned()
        .collect();
    for label in existing {
        if !wanted.contains(&label) {
            // Hide instead of close: while locked, CloseRequested on overlays
            // is vetoed, so close() would leave a stale overlay on screen.
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.hide();
            }
        }
    }

    for (label, rect) in &plan {
        if let Some(w) = app.get_webview_window(label) {
            if let Some(r) = rect {
                let _ = w.set_position(tauri::LogicalPosition::new(r.x, r.y));
                let _ = w.set_size(tauri::LogicalSize::new(r.w, r.h));
            }
            let _ = w.set_always_on_top(true);
            let _ = w.set_visible_on_all_workspaces(true);
            apply_macos_coverage(&w);
            let _ = w.show();
        } else {
            build_overlay(app, label, rect.as_ref(), label == PRIMARY_LABEL)?;
        }
    }

    if let Some(label) = previously_focused.filter(|l| wanted.iter().any(|w| w == l)) {
        let _ = focus_overlay(app, &label);
    } else {
        focus_primary(app)?;
    }
    Ok(wanted)
}

fn build_overlay(
    app: &AppHandle,
    label: &str,
    rect: Option<&MonitorRect>,
    focused: bool,
) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(label) {
        if let Some(r) = rect {
            let _ = existing.set_position(tauri::LogicalPosition::new(r.x, r.y));
            let _ = existing.set_size(tauri::LogicalSize::new(r.w, r.h));
        }
        apply_macos_coverage(&existing);
        return Ok(());
    }

    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("lock.html".into()))
        .title("Away Shield")
        .decorations(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .transparent(true)
        .shadow(false)
        .visible(true)
        .focused(focused)
        .background_color(tauri::window::Color(0, 0, 0, 0));

    if let Some(r) = rect {
        builder = builder.position(r.x, r.y).inner_size(r.w, r.h);
    } else {
        builder = builder.inner_size(800.0, 600.0).center();
    }

    let window = builder.build().map_err(|e| format!("create {label}: {e}"))?;
    let _ = window.set_visible_on_all_workspaces(true);
    apply_macos_coverage(&window);
    Ok(())
}

/// Raise the native NSWindow above the menu bar / Dock and join all Spaces.
#[cfg(target_os = "macos")]
fn apply_macos_coverage(window: &WebviewWindow) {
    let label = window.label().to_string();
    let result = window.with_webview(move |webview| {
        use objc2_app_kit::{
            NSWindow, NSWindowCollectionBehavior, NSScreenSaverWindowLevel,
        };

        let ptr = webview.ns_window();
        if ptr.is_null() {
            eprintln!("away-shield-mac: {label}: ns_window is null");
            return;
        }
        // with_webview runs on the main thread, which NSWindow requires.
        unsafe {
            let ns_window: &NSWindow = &*(ptr as *const NSWindow);
            ns_window.setLevel(NSScreenSaverWindowLevel);
            ns_window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary,
            );
        }
    });
    if let Err(err) = result {
        eprintln!("away-shield-mac: apply macOS coverage failed: {err}");
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_macos_coverage(_window: &WebviewWindow) {}

pub fn hide_overlays(app: &AppHandle) -> Result<(), String> {
    let labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|l| is_overlay_label(l))
        .cloned()
        .collect();
    for label in labels {
        if let Some(w) = app.get_webview_window(&label) {
            let _ = w.hide();
            let _ = w.close();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, primary: bool) -> MonitorRect {
        MonitorRect { x, y: 0.0, w: 100.0, h: 100.0, primary }
    }

    #[test]
    fn overlay_label_helpers() {
        assert!(is_overlay_label(PRIMARY_LABEL));
        assert!(is_overlay_label("shield-sink-0"));
        assert!(!is_overlay_label(MAIN_LABEL));
        assert!(!is_overlay_label("other"));
    }

    #[test]
    fn every_overlay_label_is_recognized() {
        assert!(is_overlay_label("shield-primary"));
        assert!(is_overlay_label("shield-sink-3"));
        assert!(!is_overlay_label("main"));
    }

    #[test]
    fn labels_follow_primary_and_sinks() {
        let plan = plan_labels(&[rect(0.0, false), rect(100.0, true), rect(200.0, false)]);
        let labels: Vec<&str> = plan.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, vec!["shield-sink-0", "shield-primary", "shield-sink-1"]);
        let headless = plan_labels(&[]);
        assert_eq!(headless.len(), 1);
        assert_eq!(headless[0].0, PRIMARY_LABEL);
    }

    #[test]
    fn rebuild_only_when_locked_and_layout_changed() {
        let one = vec![rect(0.0, true)];
        let two = vec![rect(0.0, true), rect(100.0, false)];
        assert!(!should_rebuild(false, &one, &two));
        assert!(!should_rebuild(true, &one, &one));
        assert!(should_rebuild(true, &one, &two));
        assert!(should_rebuild(true, &two, &one));
    }
}

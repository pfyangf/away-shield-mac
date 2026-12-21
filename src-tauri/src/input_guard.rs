//! Keyboard / mouse interception while locked.
//!
//! ## macOS
//! Installs a session-level `CGEventTap` that can suppress key and mouse
//! events so they do not reach apps behind the shield.
//!
//! **Permission:** creating a suppressing tap requires **Accessibility**
//! (System Settings → Privacy & Security → Accessibility). On some macOS
//! versions **Input Monitoring** is also involved. If the tap cannot be
//! created, `start` returns an error explaining that; overlays still cover
//! the displays, but input may leak if the overlay loses focus.
//!
//! **PIN entry:** events are passed through while this process is the active
//! app (so the lock WebView can receive keystrokes). Events are swallowed
//! when another app is frontmost.
//!
//! This has **not** been verified on a real Mac in this environment.
//!
//! ## Non-macOS
//! No-op stub so `cargo test` works on Linux.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct InputGuard {
    active: Arc<AtomicBool>,
}

impl InputGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    pub fn start(&self) -> Result<(), String> {
        platform::start(&self.active)
    }

    pub fn stop(&self) {
        platform::stop(&self.active);
    }
}

impl Drop for InputGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::AtomicPtr;
    use std::sync::Mutex;

    type CgEventRef = *mut c_void;
    type CgEventTapProxy = *mut c_void;
    type CgMachPortRef = *mut c_void;
    type CfRunLoopSourceRef = *mut c_void;
    type CfRunLoopRef = *mut c_void;
    type CfStringRef = *const c_void;

    const CG_SESSION_EVENT_TAP: u32 = 1;
    const CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;
    const CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFD;

    const K_CG_EVENT_KEY_DOWN: u32 = 10;
    const K_CG_EVENT_KEY_UP: u32 = 11;
    const K_CG_EVENT_FLAGS_CHANGED: u32 = 12;
    const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
    const K_CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
    const K_CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
    const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
    const K_CG_EVENT_SCROLL_WHEEL: u32 = 22;

    fn mask_for(types: &[u32]) -> u64 {
        types.iter().fold(0u64, |m, t| m | (1u64 << t))
    }

    type EventTapCallout = Option<
        unsafe extern "C" fn(
            CgEventTapProxy,
            u32,
            CgEventRef,
            *mut c_void,
        ) -> CgEventRef,
    >;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: EventTapCallout,
            user_info: *mut c_void,
        ) -> CgMachPortRef;
        fn CGEventTapEnable(tap: CgMachPortRef, enable: bool);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFMachPortCreateRunLoopSource(
            allocator: *const c_void,
            port: *mut c_void,
            order: i64,
        ) -> CfRunLoopSourceRef;
        fn CFRunLoopGetMain() -> CfRunLoopRef;
        fn CFRunLoopAddSource(rl: CfRunLoopRef, source: CfRunLoopSourceRef, mode: CfStringRef);
        fn CFRunLoopRemoveSource(rl: CfRunLoopRef, source: CfRunLoopSourceRef, mode: CfStringRef);
        fn CFRelease(cf: *const c_void);
        static kCFRunLoopCommonModes: CfStringRef;
    }

    struct TapState {
        port: CgMachPortRef,
        source: CfRunLoopSourceRef,
    }

    unsafe impl Send for TapState {}

    static TAP: Mutex<Option<TapState>> = Mutex::new(None);
    static PORT_FOR_REENABLE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static WANT_ACTIVE: AtomicBool = AtomicBool::new(false);

    fn our_app_is_active() -> bool {
        use objc2::msg_send;
        use objc2::runtime::{AnyClass, AnyObject};

        unsafe {
            let Some(cls) = AnyClass::get("NSRunningApplication") else {
                return false;
            };
            let app: *mut AnyObject = msg_send![cls, currentApplication];
            if app.is_null() {
                return false;
            }
            let active: bool = msg_send![app, isActive];
            active
        }
    }

    unsafe extern "C" fn tap_callback(
        _proxy: CgEventTapProxy,
        event_type: u32,
        event: CgEventRef,
        _user_info: *mut c_void,
    ) -> CgEventRef {
        if event_type == CG_EVENT_TAP_DISABLED_BY_TIMEOUT
            || event_type == CG_EVENT_TAP_DISABLED_BY_USER_INPUT
        {
            let port = PORT_FOR_REENABLE.load(Ordering::SeqCst);
            if !port.is_null() {
                CGEventTapEnable(port, true);
            }
            return event;
        }

        if !WANT_ACTIVE.load(Ordering::SeqCst) {
            return event;
        }

        if our_app_is_active() {
            return event;
        }

        // Swallow — do not deliver to other applications.
        std::ptr::null_mut()
    }

    pub fn start(active: &Arc<AtomicBool>) -> Result<(), String> {
        let mut slot = TAP
            .lock()
            .map_err(|_| "input tap lock poisoned".to_string())?;
        if slot.is_some() {
            WANT_ACTIVE.store(true, Ordering::SeqCst);
            active.store(true, Ordering::SeqCst);
            return Ok(());
        }

        let events = mask_for(&[
            K_CG_EVENT_KEY_DOWN,
            K_CG_EVENT_KEY_UP,
            K_CG_EVENT_FLAGS_CHANGED,
            K_CG_EVENT_LEFT_MOUSE_DOWN,
            K_CG_EVENT_LEFT_MOUSE_UP,
            K_CG_EVENT_RIGHT_MOUSE_DOWN,
            K_CG_EVENT_RIGHT_MOUSE_UP,
            K_CG_EVENT_OTHER_MOUSE_DOWN,
            K_CG_EVENT_OTHER_MOUSE_UP,
            K_CG_EVENT_MOUSE_MOVED,
            K_CG_EVENT_SCROLL_WHEEL,
        ]);

        unsafe {
            let port = CGEventTapCreate(
                CG_SESSION_EVENT_TAP,
                CG_HEAD_INSERT_EVENT_TAP,
                CG_EVENT_TAP_OPTION_DEFAULT,
                events,
                Some(tap_callback),
                std::ptr::null_mut(),
            );
            if port.is_null() {
                return Err(
                    "无法创建 CGEventTap：请在「系统设置 → 隐私与安全性 → 辅助功能」中授权本应用。无权限时全屏遮罩仍会显示，但键鼠事件可能穿透到后方桌面应用。".into(),
                );
            }

            let source = CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0);
            if source.is_null() {
                CFRelease(port as *const c_void);
                return Err("CFMachPortCreateRunLoopSource failed".into());
            }
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CGEventTapEnable(port, true);
            PORT_FOR_REENABLE.store(port, Ordering::SeqCst);

            WANT_ACTIVE.store(true, Ordering::SeqCst);
            active.store(true, Ordering::SeqCst);
            *slot = Some(TapState { port, source });
        }
        Ok(())
    }

    pub fn stop(active: &Arc<AtomicBool>) {
        WANT_ACTIVE.store(false, Ordering::SeqCst);
        active.store(false, Ordering::SeqCst);
        if let Ok(mut slot) = TAP.lock() {
            if let Some(state) = slot.take() {
                unsafe {
                    CGEventTapEnable(state.port, false);
                    CFRunLoopRemoveSource(
                        CFRunLoopGetMain(),
                        state.source,
                        kCFRunLoopCommonModes,
                    );
                    PORT_FOR_REENABLE.store(std::ptr::null_mut(), Ordering::SeqCst);
                    CFRelease(state.source as *const c_void);
                    CFRelease(state.port as *const c_void);
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::*;

    pub fn start(active: &Arc<AtomicBool>) -> Result<(), String> {
        active.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn stop(active: &Arc<AtomicBool>) {
        active.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_start_stop() {
        let g = InputGuard::new();
        assert!(!g.is_active());
        g.start().unwrap();
        assert!(g.is_active());
        g.stop();
        assert!(!g.is_active());
    }
}

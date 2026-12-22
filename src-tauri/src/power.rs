//! Sleep / idle prevention while the shield is locked.
//!
//! macOS: `IOPMAssertionCreateWithName` / `IOPMAssertionRelease`
//! (`PreventUserIdleSystemSleep` and optionally `PreventUserIdleDisplaySleep`).
//! Power source is read with IOKit `IOPSCopyPowerSourcesInfo` /
//! `IOPSGetProvidingPowerSourceType` so assertions are only held on AC.
//! Other targets: no-op backend so unit tests compile on Linux.

/// Where the Mac is drawing power from (or that we could not tell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    /// Wall power / AC adapter.
    #[allow(dead_code)] // constructed on macOS + in unit tests; Linux stub only returns Unknown
    Ac,
    /// Running on battery.
    #[allow(dead_code)]
    Battery,
    /// Detection failed or unavailable (Linux stub, empty IOKit blob, …).
    Unknown,
}

/// Map settings + power source to the assertions that should be held.
///
/// Rules (while locked):
/// - **AC**: honor `keep_awake` / `display_on` as today.
/// - **Battery**: never hold sleep or display assertions (let the Mac sleep).
/// - **Unknown**: same as battery — prefer not draining the battery when we
///   cannot confirm AC. Documented in the module and tests.
///
/// `display_on` only applies when `keep_awake` is also effective (same as
/// `PowerGuard::set`).
pub fn effective_assertions(
    keep_awake: bool,
    display_on: bool,
    source: PowerSource,
) -> (bool, bool) {
    match source {
        PowerSource::Ac => {
            if !keep_awake {
                (false, false)
            } else {
                (true, display_on)
            }
        }
        PowerSource::Battery | PowerSource::Unknown => (false, false),
    }
}

/// Best-effort power-source probe. Never panics; returns `Unknown` on failure.
pub fn detect_power_source() -> PowerSource {
    #[cfg(target_os = "macos")]
    {
        macos::read_power_source()
    }
    #[cfg(not(target_os = "macos"))]
    {
        PowerSource::Unknown
    }
}

/// Stable label used by `get_power_source` and `power-source-changed`.
pub fn power_source_label(source: PowerSource) -> &'static str {
    match source {
        PowerSource::Ac => "ac",
        PowerSource::Battery => "battery",
        PowerSource::Unknown => "unknown",
    }
}

/// Current power source, whether or not the shield is locked.
/// Returns `"ac"`, `"battery"`, or `"unknown"`.
#[tauri::command]
pub fn get_power_source() -> &'static str {
    power_source_label(detect_power_source())
}

pub trait PowerBackend {
    fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()>;
    fn clear(&mut self) -> anyhow::Result<()>;
}

pub struct PowerGuard<B: PowerBackend> {
    backend: B,
    active: Option<(bool, bool)>,
}

impl<B: PowerBackend> PowerGuard<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active: None,
        }
    }

    pub fn set(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()> {
        if !keep_awake {
            return self.clear();
        }
        self.backend.apply(keep_awake, display_on)?;
        self.active = Some((keep_awake, display_on));
        Ok(())
    }

    pub fn clear(&mut self) -> anyhow::Result<()> {
        if self.active.is_none() {
            return Ok(());
        }
        self.backend.clear()?;
        self.active = None;
        Ok(())
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn active_flags(&self) -> Option<(bool, bool)> {
        self.active
    }
}

impl<B: PowerBackend> Drop for PowerGuard<B> {
    fn drop(&mut self) {
        if self.active.is_some() {
            let _ = self.backend.clear();
            self.active = None;
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NopPowerBackend;

impl PowerBackend for NopPowerBackend {
    fn apply(&mut self, _keep_awake: bool, _display_on: bool) -> anyhow::Result<()> {
        Ok(())
    }
    fn clear(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use anyhow::Context;
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_void};

    // IOKit power assertions (linked via `-framework IOKit` on macOS).
    type IopmAssertionId = u32;

    const K_IORETURN_SUCCESS: c_int = 0;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionCreateWithName(
            assertion_type: *const c_void,
            assertion_level: u32,
            assertion_name: *const c_void,
            assertion_id: *mut IopmAssertionId,
        ) -> c_int;
        fn IOPMAssertionRelease(assertion_id: IopmAssertionId) -> c_int;

        // Power-source info (IOKit.framework / IOPowerSources).
        fn IOPSCopyPowerSourcesInfo() -> *const c_void;
        fn IOPSGetProvidingPowerSourceType(blob: *const c_void) -> *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFStringGetCString(
            the_string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x08000100;
    const K_IOPM_ASSERTION_LEVEL_ON: u32 = 255;

    fn cfstr(s: &str) -> anyhow::Result<*const c_void> {
        let c = CString::new(s).context("assertion name contains NUL")?;
        let ptr = unsafe {
            CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8)
        };
        if ptr.is_null() {
            anyhow::bail!("CFStringCreateWithCString failed");
        }
        Ok(ptr)
    }

    fn cfstring_to_owned(cf: *const c_void) -> Option<String> {
        if cf.is_null() {
            return None;
        }
        let mut buf = vec![0i8; 256];
        let ok = unsafe {
            CFStringGetCString(
                cf,
                buf.as_mut_ptr(),
                buf.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
            )
        };
        if ok == 0 {
            return None;
        }
        let cstr = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
        cstr.to_str().ok().map(|s| s.to_string())
    }

    /// Read AC vs battery via `IOPSGetProvidingPowerSourceType`.
    /// Returns `Unknown` if the blob is null or the type string is unrecognized.
    pub fn read_power_source() -> PowerSource {
        let blob = unsafe { IOPSCopyPowerSourcesInfo() };
        if blob.is_null() {
            return PowerSource::Unknown;
        }
        let type_cf = unsafe { IOPSGetProvidingPowerSourceType(blob) };
        let label = cfstring_to_owned(type_cf);
        unsafe { CFRelease(blob) };
        // IOPSGetProvidingPowerSourceType returns a constant CFString — do not CFRelease it.
        match label.as_deref() {
            Some("AC Power") => PowerSource::Ac,
            Some("Battery Power") => PowerSource::Battery,
            // "UPS Power" and anything else: treat as Unknown → no assertions.
            _ => PowerSource::Unknown,
        }
    }

    fn create_assertion(kind: &str, name: &str) -> anyhow::Result<IopmAssertionId> {
        let kind_cf = cfstr(kind)?;
        let name_cf = cfstr(name)?;
        let mut id: IopmAssertionId = 0;
        let rc = unsafe {
            IOPMAssertionCreateWithName(kind_cf, K_IOPM_ASSERTION_LEVEL_ON, name_cf, &mut id)
        };
        unsafe {
            CFRelease(kind_cf);
            CFRelease(name_cf);
        }
        if rc != K_IORETURN_SUCCESS {
            anyhow::bail!("IOPMAssertionCreateWithName({kind}) failed: {rc}");
        }
        Ok(id)
    }

    #[derive(Debug, Default)]
    pub struct MacPowerBackend {
        system_id: Option<IopmAssertionId>,
        display_id: Option<IopmAssertionId>,
    }

    impl PowerBackend for MacPowerBackend {
        fn apply(&mut self, keep_awake: bool, display_on: bool) -> anyhow::Result<()> {
            self.clear()?;
            if !keep_awake {
                return Ok(());
            }
            self.system_id = Some(create_assertion(
                "PreventUserIdleSystemSleep",
                "Away Shield Mac lock",
            )?);
            if display_on {
                self.display_id = Some(create_assertion(
                    "PreventUserIdleDisplaySleep",
                    "Away Shield Mac lock display",
                )?);
            }
            Ok(())
        }

        fn clear(&mut self) -> anyhow::Result<()> {
            if let Some(id) = self.display_id.take() {
                let rc = unsafe { IOPMAssertionRelease(id) };
                if rc != K_IORETURN_SUCCESS {
                    anyhow::bail!("IOPMAssertionRelease(display) failed: {rc}");
                }
            }
            if let Some(id) = self.system_id.take() {
                let rc = unsafe { IOPMAssertionRelease(id) };
                if rc != K_IORETURN_SUCCESS {
                    anyhow::bail!("IOPMAssertionRelease(system) failed: {rc}");
                }
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
pub type PlatformPowerBackend = macos::MacPowerBackend;
#[cfg(not(target_os = "macos"))]
pub type PlatformPowerBackend = NopPowerBackend;

pub fn build_platform_backend() -> PlatformPowerBackend {
    PlatformPowerBackend::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_source_labels_are_stable() {
        assert_eq!(power_source_label(PowerSource::Ac), "ac");
        assert_eq!(power_source_label(PowerSource::Battery), "battery");
        assert_eq!(power_source_label(PowerSource::Unknown), "unknown");
        // Linux stub cannot read IOKit, so the command reports unknown.
        #[cfg(not(target_os = "macos"))]
        assert_eq!(get_power_source(), "unknown");
    }

    #[test]
    fn nop_set_and_clear() {
        let mut g = PowerGuard::new(NopPowerBackend);
        g.set(true, true).unwrap();
        assert!(g.is_active());
        assert_eq!(g.active_flags(), Some((true, true)));
        g.clear().unwrap();
        assert!(!g.is_active());
    }

    #[test]
    fn keep_awake_false_clears() {
        let mut g = PowerGuard::new(NopPowerBackend);
        g.set(true, false).unwrap();
        g.set(false, true).unwrap();
        assert!(!g.is_active());
    }

    #[test]
    fn ac_honors_keep_awake_and_display_on() {
        assert_eq!(
            effective_assertions(true, true, PowerSource::Ac),
            (true, true)
        );
        assert_eq!(
            effective_assertions(true, false, PowerSource::Ac),
            (true, false)
        );
        assert_eq!(
            effective_assertions(false, true, PowerSource::Ac),
            (false, false)
        );
        assert_eq!(
            effective_assertions(false, false, PowerSource::Ac),
            (false, false)
        );
    }

    #[test]
    fn battery_releases_all_assertions() {
        assert_eq!(
            effective_assertions(true, true, PowerSource::Battery),
            (false, false)
        );
        assert_eq!(
            effective_assertions(true, false, PowerSource::Battery),
            (false, false)
        );
        assert_eq!(
            effective_assertions(false, true, PowerSource::Battery),
            (false, false)
        );
    }

    #[test]
    fn unknown_treated_as_battery_safe() {
        // Prefer not draining the battery when the source cannot be determined.
        assert_eq!(
            effective_assertions(true, true, PowerSource::Unknown),
            (false, false)
        );
        assert_eq!(
            effective_assertions(true, false, PowerSource::Unknown),
            (false, false)
        );
    }

    #[test]
    fn switching_ac_to_battery_drops_assertions() {
        let on_ac = effective_assertions(true, true, PowerSource::Ac);
        assert_eq!(on_ac, (true, true));
        let on_battery = effective_assertions(true, true, PowerSource::Battery);
        assert_eq!(on_battery, (false, false));
        // Reconnect AC while still locked → restore.
        let back = effective_assertions(true, true, PowerSource::Ac);
        assert_eq!(back, (true, true));
    }

    #[test]
    fn unlock_path_is_clear_regardless_of_source() {
        // clear() is independent of effective_assertions; simulate unlock by
        // applying (false, false) which PowerGuard::set treats as clear.
        let mut g = PowerGuard::new(NopPowerBackend);
        let (ka, disp) = effective_assertions(true, true, PowerSource::Ac);
        g.set(ka, disp).unwrap();
        assert!(g.is_active());
        // Unlock: always clear.
        g.clear().unwrap();
        assert!(!g.is_active());
        // Even if settings still say keep_awake, unlock must not leave assertions.
        let (ka2, disp2) = effective_assertions(true, true, PowerSource::Battery);
        g.set(ka2, disp2).unwrap();
        assert!(!g.is_active());
    }

    #[test]
    fn detect_power_source_on_linux_is_unknown() {
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(detect_power_source(), PowerSource::Unknown);
        }
    }
}

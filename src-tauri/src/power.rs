//! Sleep / idle prevention while the shield is locked.
//!
//! macOS: `IOPMAssertionCreateWithName` / `IOPMAssertionRelease`
//! (`PreventUserIdleSystemSleep` and optionally `PreventUserIdleDisplaySleep`).
//! Other targets: no-op backend so unit tests compile on Linux.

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
    // CFString / assertion type names as C strings — IOPMAssertionCreateWithName
    // accepts CFStringRef; we use the C-string convenience via CoreFoundation below.
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionCreateWithName(
            assertion_type: *const c_void,
            assertion_level: u32,
            assertion_name: *const c_void,
            assertion_id: *mut IopmAssertionId,
        ) -> c_int;
        fn IOPMAssertionRelease(assertion_id: IopmAssertionId) -> c_int;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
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
}

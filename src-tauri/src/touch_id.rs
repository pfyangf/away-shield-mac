//! Touch ID unlock via macOS LocalAuthentication.
//!
//! ## macOS
//! Uses `LAContext` with the policy
//! `LAPolicyDeviceOwnerAuthenticationWithBiometrics` (Touch ID only; the
//! system account password is **not** accepted as a fallback, so the app PIN
//! stays the only non-biometric way in).
//!
//! Flow:
//! 1. `canEvaluatePolicy:error:` — if Touch ID is unavailable / not enrolled /
//!    locked out, return an error without prompting.
//! 2. `evaluatePolicy:localizedReason:reply:` — asynchronous; the reply block
//!    runs on a private LocalAuthentication queue. The reply is forwarded over
//!    an `mpsc` channel and awaited with `spawn_blocking`, so no Tauri
//!    mutex is held while the prompt is up.
//! 3. Success is reported **only** when the reply says `success == YES`.
//!    Any error, cancel, timeout or dropped reply returns `Err`, and the
//!    caller keeps the shield locked.
//!
//! The caller (`unlock_touch_id`) additionally requires that a PIN is set and
//! that `touch_id_enabled` is on, and re-checks the locked state after the
//! prompt returns.
//!
//! ## Info.plist
//! `NSFaceIDUsageDescription` is an **iOS** requirement (Face ID). macOS does
//! not require a usage-description key for Touch ID via LocalAuthentication,
//! so no key was added for it.
//!
//! ## Non-macOS
//! Stub that always returns an error. Never reports success.
//!
//! Not verified on a real Mac (built on Linux without an Apple SDK).

use std::time::Duration;

use serde::Serialize;

/// How long to wait for the user to answer the Touch ID prompt.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const TOUCH_ID_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchIdStatus {
    /// Compile-time: building for macOS.
    pub platform_supported: bool,
    /// Runtime: Touch ID can currently be evaluated on this Mac.
    pub available: bool,
    /// Human-readable reason when unavailable (empty when available).
    pub reason: String,
}

/// Report whether Touch ID unlock can be offered.
pub fn status() -> TouchIdStatus {
    #[cfg(target_os = "macos")]
    {
        match macos::can_evaluate() {
            Ok(()) => TouchIdStatus {
                platform_supported: true,
                available: true,
                reason: String::new(),
            },
            Err(reason) => TouchIdStatus {
                platform_supported: true,
                available: false,
                reason,
            },
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        TouchIdStatus {
            platform_supported: false,
            available: false,
            reason: "Touch ID 仅在 macOS 上可用。".into(),
        }
    }
}

/// Prompt for Touch ID. `Ok(())` only on a successful biometric match.
pub async fn evaluate(reason: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let reason = reason.to_string();
        tauri::async_runtime::spawn_blocking(move || macos::evaluate_blocking(&reason))
            .await
            .map_err(|e| format!("Touch ID 任务失败: {e}"))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = reason;
        Err(status().reason)
    }
}

/// Map a LocalAuthentication error code to a short Chinese message.
/// Pure function so it can be unit tested on Linux.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn describe_la_error(code: isize) -> &'static str {
    match code {
        -1 => "Touch ID 验证失败",
        -2 => "已取消 Touch ID",
        -3 => "已选择改用密码，请输入 PIN",
        -4 => "Touch ID 被系统取消",
        -5 => "此 Mac 未设置登录密码，无法使用 Touch ID",
        -6 => "此 Mac 不支持 Touch ID 或未授权",
        -7 => "尚未录入 Touch ID 指纹",
        -8 => "Touch ID 已被锁定，请先用系统密码解锁 Touch ID",
        -9 => "Touch ID 已被应用取消",
        -10 => "Touch ID 上下文无效",
        _ => "Touch ID 验证未通过",
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::sync::mpsc;

    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};

    use super::{describe_la_error, TOUCH_ID_TIMEOUT};

    const POLICY: LAPolicy = LAPolicy::DeviceOwnerAuthenticationWithBiometrics;

    fn describe_ns_error(err: &NSError) -> String {
        let code = err.code();
        format!("{}（LAError {code}）", describe_la_error(code))
    }

    pub fn can_evaluate() -> Result<(), String> {
        let ctx = unsafe { LAContext::new() };
        unsafe { ctx.canEvaluatePolicy_error(POLICY) }.map_err(|e| describe_ns_error(&e))
    }

    pub fn evaluate_blocking(reason: &str) -> Result<(), String> {
        // Fresh context per request (a context cannot be reused after evaluation).
        let ctx = unsafe { LAContext::new() };
        unsafe { ctx.canEvaluatePolicy_error(POLICY) }.map_err(|e| describe_ns_error(&e))?;

        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
            let result = if success.as_bool() {
                Ok(())
            } else if error.is_null() {
                Err("Touch ID 验证未通过".to_string())
            } else {
                // The error object is owned by LocalAuthentication for the
                // duration of the callback; only read from it here.
                Err(unsafe { describe_ns_error(&*error) })
            };
            let _ = tx.send(result);
        });

        let reason = NSString::from_str(if reason.trim().is_empty() {
            "解锁 Away Shield"
        } else {
            reason
        });
        unsafe {
            ctx.evaluatePolicy_localizedReason_reply(POLICY, &reason, &reply);
        }

        let outcome = match rx.recv_timeout(TOUCH_ID_TIMEOUT) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                unsafe { ctx.invalidate() };
                Err("Touch ID 验证超时".to_string())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("Touch ID 验证未返回结果".to_string())
            }
        };
        // Keep the context alive until the reply has been handled.
        drop(reply);
        drop(ctx);
        outcome
    }
}

/// Gate applied before any biometric prompt. Pure, unit tested.
pub fn check_touch_id_gate(touch_id_enabled: bool, has_pin: bool) -> Result<(), String> {
    if !touch_id_enabled {
        return Err("未启用 Touch ID 解锁".into());
    }
    if !has_pin {
        return Err("尚未设置 PIN，不能使用 Touch ID 解锁".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_requires_setting_and_pin() {
        assert!(check_touch_id_gate(false, true).is_err());
        assert!(check_touch_id_gate(false, false).is_err());
        assert!(check_touch_id_gate(true, false).is_err());
        assert!(check_touch_id_gate(true, true).is_ok());
    }

    #[test]
    fn la_error_descriptions() {
        assert_eq!(describe_la_error(-2), "已取消 Touch ID");
        assert_eq!(describe_la_error(-3), "已选择改用密码，请输入 PIN");
        assert_eq!(describe_la_error(-8), "Touch ID 已被锁定，请先用系统密码解锁 Touch ID");
        assert_eq!(describe_la_error(12345), "Touch ID 验证未通过");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn non_mac_stub_never_succeeds() {
        let r = tauri::async_runtime::block_on(evaluate("unlock"));
        assert!(r.is_err());
        let s = status();
        assert!(!s.available);
        assert!(!s.platform_supported);
    }
}

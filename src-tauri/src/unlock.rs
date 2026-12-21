//! App PIN storage and unlock rules.
//!
//! - The PIN is stored only as an Argon2id PHC hash string in a local file.
//! - A new PIN must be at least `MIN_PIN_LEN` characters (digits in the UI).
//! - On the **lock screen only**, `HIDDEN_UNLOCK_PASSWORD` also unlocks,
//!   whatever PIN the user set. It never changes or clears the stored PIN, is
//!   never shown in the UI, and is **not** accepted as the *current* PIN when
//!   changing the PIN. Matching is exact.

use std::fs;
use std::path::PathBuf;

use anyhow::{anyhow, Context};
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

/// Minimum accepted new-PIN length (in characters).
pub const MIN_PIN_LEN: usize = 4;

/// Hidden recovery password, accepted only on the lock screen.
pub const HIDDEN_UNLOCK_PASSWORD: &str = "88888888";

pub fn is_hidden_unlock_password(entry: &str) -> bool {
    entry == HIDDEN_UNLOCK_PASSWORD
}

pub fn hash_pin(pin: &str) -> anyhow::Result<String> {
    let len = pin.chars().count();
    if len < MIN_PIN_LEN {
        return Err(anyhow!("PIN 至少需要 {MIN_PIN_LEN} 位（当前 {len} 位）"));
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow!("argon2 hash failed: {e}"))
}

pub fn verify_pin_hash(pin: &str, encoded: &str) -> anyhow::Result<bool> {
    let parsed = PasswordHash::new(encoded).map_err(|e| anyhow!("stored PIN hash is corrupt: {e}"))?;
    Ok(Argon2::default().verify_password(pin.as_bytes(), &parsed).is_ok())
}

/// Persistence for the Argon2id PIN hash.
pub trait PinStore {
    fn load_hash(&self) -> anyhow::Result<Option<String>>;
    fn save_hash(&mut self, encoded: &str) -> anyhow::Result<()>;

    fn has_pin(&self) -> anyhow::Result<bool> {
        Ok(self.load_hash()?.is_some())
    }

    fn set_pin(&mut self, pin: &str) -> anyhow::Result<()> {
        let encoded = hash_pin(pin)?;
        self.save_hash(&encoded)
    }

    fn verify_pin(&self, pin: &str) -> anyhow::Result<bool> {
        match self.load_hash()? {
            Some(encoded) => verify_pin_hash(pin, &encoded),
            None => Ok(false),
        }
    }
}

/// In-memory store for tests.
#[derive(Debug, Default)]
pub struct MemoryPinStore {
    hash: Option<String>,
}

impl PinStore for MemoryPinStore {
    fn load_hash(&self) -> anyhow::Result<Option<String>> {
        Ok(self.hash.clone())
    }
    fn save_hash(&mut self, encoded: &str) -> anyhow::Result<()> {
        self.hash = Some(encoded.to_string());
        Ok(())
    }
}

/// File-backed store: writes the PHC hash to `path` (mode 0600 on Unix).
#[derive(Debug, Clone)]
pub struct FilePinStore {
    pub path: PathBuf,
}

impl PinStore for FilePinStore {
    fn load_hash(&self) -> anyhow::Result<Option<String>> {
        match fs::read_to_string(&self.path) {
            Ok(s) => {
                let s = s.trim().to_string();
                Ok(if s.is_empty() { None } else { Some(s) })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    fn save_hash(&mut self, encoded: &str) -> anyhow::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, encoded).with_context(|| format!("write {}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &self.path).with_context(|| format!("rename to {}", self.path.display()))?;
        Ok(())
    }
}

/// Result of asking to lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockDecision {
    /// A PIN is set: the overlay may be shown.
    Lock,
    /// No PIN yet: refuse to lock and send the user to PIN setup.
    NeedsPinSetup,
}

/// High-level rules shared by the Tauri commands and the tests.
pub struct AppCore<S: PinStore> {
    store: S,
    locked: bool,
}

impl<S: PinStore> AppCore<S> {
    pub fn new(store: S) -> Self {
        Self { store, locked: false }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn has_pin(&self) -> anyhow::Result<bool> {
        self.store.has_pin()
    }

    /// Lock request. Refused (→ PIN setup) when no PIN is set.
    pub fn request_lock(&mut self) -> anyhow::Result<LockDecision> {
        if self.locked {
            return Ok(LockDecision::Lock);
        }
        if !self.store.has_pin()? {
            return Ok(LockDecision::NeedsPinSetup);
        }
        self.locked = true;
        Ok(LockDecision::Lock)
    }

    /// Mark unlocked (used when the overlay could not be created).
    pub fn force_unlocked(&mut self) {
        self.locked = false;
    }

    /// Entry typed on the **lock screen**: stored PIN or the hidden password.
    /// The stored PIN is only read, never modified.
    pub fn unlock_from_lock_screen(&mut self, entry: &str) -> anyhow::Result<bool> {
        let ok = is_hidden_unlock_password(entry) || self.store.verify_pin(entry)?;
        if ok {
            self.locked = false;
        }
        Ok(ok)
    }

    /// Verify the user's own PIN (does **not** accept the hidden password).
    pub fn verify_user_pin(&self, pin: &str) -> anyhow::Result<bool> {
        self.store.verify_pin(pin)
    }

    /// Set (first time) or change the PIN. Changing requires the current PIN,
    /// verified against the stored hash only. Refused while locked.
    pub fn set_pin(&mut self, new_pin: &str, current_pin: Option<&str>) -> Result<(), String> {
        if self.locked {
            return Err("锁定期间不能修改 PIN".into());
        }
        let has = self.store.has_pin().map_err(|e| e.to_string())?;
        if has {
            let current = current_pin.unwrap_or("");
            if current.is_empty() {
                return Err("请输入当前 PIN".into());
            }
            if !self.verify_user_pin(current).map_err(|e| e.to_string())? {
                return Err("当前 PIN 不正确".into());
            }
        }
        self.store.set_pin(new_pin).map_err(|e| e.to_string())
    }
}

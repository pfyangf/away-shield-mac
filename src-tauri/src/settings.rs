//! Persisted app settings (JSON under the app config directory).
//!
//! Design fields (see 设计说明.md §8):
//! - `appearance`: `midnight` | `amber` | `celadon` | `frosted` | `transparent`
//! - `appearance_levels`: per-appearance 「桌面透明度 / 磨砂程度」 (`--v`, 0–100).
//!   This is **not** opacity; the frontend computes opacity = 1 - level/100.
//! - `minimal`, `ai_status`, `hide_task_titles`: frontend-only.
//! - `show_menubar_icon`, `launch_at_login`: applied by the backend.

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Default global hotkey: ⇧⌘L on macOS.
pub const DEFAULT_HOTKEY: &str = "Shift+Command+L";

/// Legacy mirror default (kept for old readers).
pub const DEFAULT_OPACITY: f32 = 0.92;

/// Lock-overlay look (design: five appearances).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    Midnight,
    Amber,
    Celadon,
    #[default]
    Frosted,
    Transparent,
}

impl Appearance {
    pub const ALL: [Appearance; 5] = [
        Appearance::Midnight,
        Appearance::Amber,
        Appearance::Celadon,
        Appearance::Frosted,
        Appearance::Transparent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Appearance::Midnight => "midnight",
            Appearance::Amber => "amber",
            Appearance::Celadon => "celadon",
            Appearance::Frosted => "frosted",
            Appearance::Transparent => "transparent",
        }
    }

    /// Parse a design key, or a value written by the previous backend round
    /// (`frost` → frosted, `clear` → transparent, `solid` → frosted).
    /// Unknown strings return `None`.
    pub fn parse_lenient(s: &str) -> Option<Appearance> {
        match s.trim().to_ascii_lowercase().as_str() {
            "midnight" => Some(Appearance::Midnight),
            "amber" => Some(Appearance::Amber),
            "celadon" => Some(Appearance::Celadon),
            "frosted" | "frost" | "solid" => Some(Appearance::Frosted),
            "transparent" | "clear" => Some(Appearance::Transparent),
            _ => None,
        }
    }
}

impl Serialize for Appearance {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Appearance;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("appearance key string")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Appearance, E> {
                // Unknown values fall back to the default instead of failing the load.
                Ok(Appearance::parse_lenient(v).unwrap_or_default())
            }
            fn visit_u64<E: de::Error>(self, _v: u64) -> Result<Appearance, E> {
                Ok(Appearance::default())
            }
            fn visit_i64<E: de::Error>(self, _v: i64) -> Result<Appearance, E> {
                Ok(Appearance::default())
            }
            fn visit_f64<E: de::Error>(self, _v: f64) -> Result<Appearance, E> {
                Ok(Appearance::default())
            }
            fn visit_bool<E: de::Error>(self, _v: bool) -> Result<Appearance, E> {
                Ok(Appearance::default())
            }
            fn visit_unit<E: de::Error>(self) -> Result<Appearance, E> {
                Ok(Appearance::default())
            }
        }
        deserializer.deserialize_any(V)
    }
}

/// 「桌面透明度 / 磨砂程度」 (`--v`, 0–100) remembered for each appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceLevels {
    pub midnight: u8,
    pub amber: u8,
    pub celadon: u8,
    pub frosted: u8,
    pub transparent: u8,
}

impl Default for AppearanceLevels {
    fn default() -> Self {
        Self {
            midnight: 0,
            amber: 0,
            celadon: 0,
            frosted: 55,
            transparent: 95,
        }
    }
}

impl AppearanceLevels {
    pub fn get(&self, a: Appearance) -> u8 {
        match a {
            Appearance::Midnight => self.midnight,
            Appearance::Amber => self.amber,
            Appearance::Celadon => self.celadon,
            Appearance::Frosted => self.frosted,
            Appearance::Transparent => self.transparent,
        }
    }

    pub fn sanitize(&mut self) {
        for v in [
            &mut self.midnight,
            &mut self.amber,
            &mut self.celadon,
            &mut self.frosted,
            &mut self.transparent,
        ] {
            *v = (*v).min(100);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Prevent idle system sleep while locked.
    pub keep_awake: bool,
    /// Additionally keep the display powered while locked.
    pub display_on: bool,
    /// Selected lock appearance.
    pub appearance: Appearance,
    /// `--v` level (0–100) per appearance. Not opacity.
    pub appearance_levels: AppearanceLevels,
    /// Legacy mirror: 1 - level/100 of the current appearance (min 0.05).
    pub opacity: f32,
    /// Legacy mirror: appearance == frosted.
    pub frost: bool,
    /// 简洁锁屏 (frontend-only).
    #[serde(alias = "simple_lock_screen")]
    pub minimal: bool,
    /// 锁屏显示 AI 任务状态 (frontend-only).
    #[serde(alias = "show_ai_status")]
    pub ai_status: bool,
    /// 隐藏任务标题 (frontend-only).
    #[serde(alias = "hide_titles")]
    pub hide_task_titles: bool,
    /// Show the menu-bar (tray) icon. Applied by the backend.
    #[serde(alias = "menu_bar_icon")]
    pub show_menubar_icon: bool,
    /// Launch at login. Applied by the backend.
    pub launch_at_login: bool,
    /// Global shortcut string for `tauri-plugin-global-shortcut`.
    pub hotkey: String,
    /// Offer Touch ID unlock when the platform supports it (macOS only).
    pub touch_id_enabled: bool,
    /// Windows PIN-pad preference; Mac UI does not expose it. Still persisted.
    pub pin_pad_expanded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut s = Self {
            keep_awake: true,
            // Default on: the design's default lock screen is not dimmed.
            display_on: true,
            appearance: Appearance::Frosted,
            appearance_levels: AppearanceLevels::default(),
            opacity: DEFAULT_OPACITY,
            frost: true,
            minimal: false,
            ai_status: false,
            hide_task_titles: false,
            show_menubar_icon: true,
            launch_at_login: false,
            hotkey: DEFAULT_HOTKEY.to_string(),
            // Default on: shown when Touch ID is available (frontend hides it otherwise).
            touch_id_enabled: true,
            pin_pad_expanded: false,
        };
        s.refresh_mirrors();
        s
    }
}

impl Settings {
    /// Recompute the legacy `opacity` / `frost` mirrors from the design fields.
    /// Never writes back into `appearance_levels`.
    pub fn refresh_mirrors(&mut self) {
        let level = self.appearance_levels.get(self.appearance) as f32;
        self.opacity = (1.0 - level / 100.0).clamp(0.05, 1.0);
        self.frost = self.appearance == Appearance::Frosted;
    }

    pub fn sanitize(&mut self) {
        self.appearance_levels.sanitize();
        self.refresh_mirrors();
        if self.hotkey.trim().is_empty() {
            self.hotkey = DEFAULT_HOTKEY.to_string();
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.sanitize();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_design() {
        let s = Settings::default();
        assert!(s.keep_awake);
        assert!(s.display_on);
        assert_eq!(s.appearance, Appearance::Frosted);
        assert_eq!(
            s.appearance_levels,
            AppearanceLevels { midnight: 0, amber: 0, celadon: 0, frosted: 55, transparent: 95 }
        );
        assert!(!s.minimal);
        assert!(!s.ai_status);
        assert!(!s.hide_task_titles);
        assert!(s.show_menubar_icon);
        assert!(!s.launch_at_login);
        assert!(s.touch_id_enabled);
        assert!(s.frost);
        assert!((s.opacity - 0.45).abs() < 0.001);
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn five_appearance_values_round_trip() {
        for a in Appearance::ALL {
            let json = serde_json::to_string(&a).unwrap();
            assert_eq!(json, format!("\"{}\"", a.as_str()));
            let back: Appearance = serde_json::from_str(&json).unwrap();
            assert_eq!(back, a);
            let s: Settings =
                serde_json::from_str(&format!(r#"{{"appearance":"{}"}}"#, a.as_str())).unwrap();
            assert_eq!(s.appearance, a);
        }
    }

    #[test]
    fn previous_round_and_unknown_appearance_values() {
        assert_eq!(Appearance::parse_lenient("frost"), Some(Appearance::Frosted));
        assert_eq!(Appearance::parse_lenient("solid"), Some(Appearance::Frosted));
        assert_eq!(Appearance::parse_lenient("clear"), Some(Appearance::Transparent));
        let s: Settings = serde_json::from_str(r#"{"appearance":"neon"}"#).unwrap();
        assert_eq!(s.appearance, Appearance::Frosted);
        let s: Settings = serde_json::from_str(r#"{"appearance":42}"#).unwrap();
        assert_eq!(s.appearance, Appearance::Frosted);
    }

    #[test]
    fn missing_fields_fill_defaults() {
        let s: Settings = serde_json::from_str(r#"{"display_on":true}"#).unwrap();
        assert!(s.display_on);
        assert!(s.keep_awake);
        assert_eq!(s.appearance, Appearance::Frosted);
        assert_eq!(s.appearance_levels, AppearanceLevels::default());
        assert!(s.show_menubar_icon);
        assert_eq!(s.hotkey, DEFAULT_HOTKEY);

        let s: Settings =
            serde_json::from_str(r#"{"appearance_levels":{"frosted":10}}"#).unwrap();
        assert_eq!(s.appearance_levels.frosted, 10);
        assert_eq!(s.appearance_levels.transparent, 95);
    }

    #[test]
    fn previous_round_field_names_are_accepted() {
        let s: Settings = serde_json::from_str(
            r#"{"simple_lock_screen":true,"show_ai_status":true,"hide_titles":true,"menu_bar_icon":false}"#,
        )
        .unwrap();
        assert!(s.minimal && s.ai_status && s.hide_task_titles && !s.show_menubar_icon);
    }

    #[test]
    fn sanitize_keeps_levels_and_updates_mirrors() {
        let mut s = Settings::default();
        s.appearance = Appearance::Transparent;
        s.appearance_levels.transparent = 100;
        s.opacity = 0.99;
        s.sanitize();
        assert_eq!(s.appearance_levels.transparent, 100);
        assert!((s.opacity - 0.05).abs() < 0.001);
        assert!(!s.frost);

        s.appearance_levels.frosted = 250;
        s.sanitize();
        assert_eq!(s.appearance_levels.frosted, 100);
    }

    #[test]
    fn serializes_design_names() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        for key in [
            "\"appearance\":\"frosted\"",
            "\"appearance_levels\"",
            "\"minimal\":false",
            "\"ai_status\":false",
            "\"hide_task_titles\":false",
            "\"show_menubar_icon\":true",
            "\"launch_at_login\":false",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
    }
}

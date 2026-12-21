//! Persist [`Settings`] to `settings.json` under the app config directory.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::settings::Settings;

pub const SETTINGS_FILE_NAME: &str = "settings.json";
pub const PIN_FILE_NAME: &str = "pin.hash";

pub fn settings_path(config_dir: impl AsRef<Path>) -> PathBuf {
    config_dir.as_ref().join(SETTINGS_FILE_NAME)
}

/// Path of the Argon2id PIN hash file (used on macOS at runtime).
#[allow(dead_code)]
pub fn pin_path(config_dir: impl AsRef<Path>) -> PathBuf {
    config_dir.as_ref().join(PIN_FILE_NAME)
}

/// Load settings from `config_dir/settings.json`.
/// Missing or corrupt files → [`Settings::default`].
pub fn load_from_dir(config_dir: impl AsRef<Path>) -> Settings {
    let path = settings_path(config_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => parse_settings_json(&raw),
        Err(_) => Settings::default(),
    }
}

/// Parse settings JSON. Loading is field-tolerant: a bad value in one field
/// falls back to that field's default instead of discarding the whole file.
///
/// Migration:
/// - `appearance`: design keys as-is; previous-round `frost`/`solid` →
///   `frosted`, `clear` → `transparent`; unknown → `frosted`. When the
///   key is absent, legacy `frost: false` → `transparent`, otherwise
///   `frosted`.
/// - `appearance_levels`: used when present. The previous-round
///   `appearance_percent` and legacy `opacity` are *not* converted, because
///   they meant opacity, not `--v`; design defaults are used instead.
/// - Previous-round boolean names (`simple_lock_screen`, `show_ai_status`,
///   `hide_titles`, `menu_bar_icon`) are accepted as aliases.
pub fn parse_settings_json(raw: &str) -> Settings {
    let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(raw) else {
        return Settings::default();
    };

    let has_appearance = map.get("appearance").and_then(|v| v.as_str()).is_some();
    if !has_appearance {
        let legacy_frost = map.get("frost").and_then(|v| v.as_bool());
        let migrated = if legacy_frost == Some(false) { "transparent" } else { "frosted" };
        map.insert("appearance".into(), Value::String(migrated.into()));
    }

    let mut settings = Settings::default();
    // Apply each field on its own so one bad field does not reset the others.
    for (key, value) in map {
        let mut probe = serde_json::Map::new();
        probe.insert(key.clone(), value.clone());
        let k = key.clone();
        let partial = serde_json::from_value::<Settings>(Value::Object(probe.clone()))
            .unwrap_or_default();
        merge_field(&mut settings, partial, &k, Some(&value));
    }
    settings.sanitized()
}

fn merge_field(
    target: &mut Settings,
    partial: Settings,
    key: &str,
    probe_value: Option<&Value>,
) {
    match key {
        "keep_awake" => target.keep_awake = partial.keep_awake,
        "display_on" => {
            // Missing → default true. Explicit false stays false. A non-bool
            // value is ignored (keeps the default).
            if let Some(b) = probe_value.and_then(|v| v.as_bool()) {
                target.display_on = b;
            }
        }
        "appearance" => target.appearance = partial.appearance,
        "appearance_levels" => {
            // Merge per key so one bad value does not drop the other levels.
            if let Some(obj) = probe_value.and_then(|v| v.as_object()) {
                let mut levels = target.appearance_levels;
                for a in crate::settings::Appearance::ALL {
                    if let Some(n) = obj.get(a.as_str()).and_then(|v| v.as_f64()) {
                        let v = n.round().clamp(0.0, 100.0) as u8;
                        match a {
                            crate::settings::Appearance::Midnight => levels.midnight = v,
                            crate::settings::Appearance::Amber => levels.amber = v,
                            crate::settings::Appearance::Celadon => levels.celadon = v,
                            crate::settings::Appearance::Frosted => levels.frosted = v,
                            crate::settings::Appearance::Transparent => levels.transparent = v,
                        }
                    }
                }
                target.appearance_levels = levels;
            }
        }
        "opacity" => {}
        "frost" => {}
        "minimal" | "simple_lock_screen" => target.minimal = partial.minimal,
        "ai_status" | "show_ai_status" => target.ai_status = partial.ai_status,
        "hide_task_titles" | "hide_titles" => target.hide_task_titles = partial.hide_task_titles,
        "show_menubar_icon" | "menu_bar_icon" => {
            target.show_menubar_icon = partial.show_menubar_icon
        }
        "launch_at_login" => target.launch_at_login = partial.launch_at_login,
        "hotkey" => target.hotkey = partial.hotkey,
        "touch_id_enabled" => {
            // Missing → default true. Explicit false stays false. A non-bool
            // value is ignored (keeps the default).
            if let Some(b) = probe_value.and_then(|v| v.as_bool()) {
                target.touch_id_enabled = b;
            }
        }
        "pin_pad_expanded" => target.pin_pad_expanded = partial.pin_pad_expanded,
        _ => {}
    }
}

pub fn save_to_dir(config_dir: impl AsRef<Path>, settings: &Settings) -> anyhow::Result<()> {
    let dir = config_dir.as_ref();
    fs::create_dir_all(dir)?;
    let path = settings_path(dir);
    let raw = serde_json::to_string_pretty(settings)?;
    fs::write(path, raw)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Appearance, AppearanceLevels};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("away-shield-mac-settings-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = temp_dir();
        assert_eq!(load_from_dir(&dir), Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trip_all_appearances() {
        for a in Appearance::ALL {
            let dir = temp_dir();
            let mut s = Settings::default();
            s.appearance = a;
            s.appearance_levels.amber = 40;
            s.minimal = true;
            s.hide_task_titles = true;
            s.launch_at_login = true;
            s.show_menubar_icon = false;
            let s = s.sanitized();
            save_to_dir(&dir, &s).unwrap();
            assert_eq!(load_from_dir(&dir), s);
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn display_on_missing_defaults_true_explicit_false_kept() {
        assert!(parse_settings_json(r#"{}"#).display_on);
        assert!(parse_settings_json(r#"{"keep_awake":false}"#).display_on);
        assert!(!parse_settings_json(r#"{"display_on":false}"#).display_on);
        assert!(parse_settings_json(r#"{"display_on":true}"#).display_on);
        // Missing file → defaults.
        let dir = temp_dir();
        assert!(load_from_dir(&dir).display_on);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn touch_id_missing_defaults_true_explicit_false_kept() {
        assert!(parse_settings_json(r#"{}"#).touch_id_enabled);
        assert!(parse_settings_json(r#"{"keep_awake":false}"#).touch_id_enabled);
        assert!(!parse_settings_json(r#"{"touch_id_enabled":false}"#).touch_id_enabled);
        assert!(parse_settings_json(r#"{"touch_id_enabled":true}"#).touch_id_enabled);
        assert!(parse_settings_json(r#"{"touch_id_enabled":"no"}"#).touch_id_enabled);
        let dir = temp_dir();
        assert!(load_from_dir(&dir).touch_id_enabled);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_json_falls_back() {
        let dir = temp_dir();
        fs::write(settings_path(&dir), "{not-json").unwrap();
        assert_eq!(load_from_dir(&dir), Settings::default());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn old_file_without_design_fields_loads_defaults() {
        let s = parse_settings_json(
            r#"{"keep_awake":true,"display_on":true,"opacity":0.92,"frost":true,"hotkey":"Shift+Command+L","touch_id_enabled":false,"pin_pad_expanded":false}"#,
        );
        assert!(s.display_on);
        assert_eq!(s.appearance, Appearance::Frosted);
        assert_eq!(s.appearance_levels, AppearanceLevels::default());
        assert!(!s.minimal && !s.ai_status && !s.hide_task_titles);
        assert!(s.show_menubar_icon);
    }

    #[test]
    fn legacy_frost_false_maps_to_transparent() {
        let s = parse_settings_json(r#"{"frost":false,"opacity":0.6}"#);
        assert_eq!(s.appearance, Appearance::Transparent);
        assert_eq!(s.appearance_levels, AppearanceLevels::default());
        assert!(!s.frost);
    }

    #[test]
    fn previous_round_values_migrate() {
        let s = parse_settings_json(
            r#"{"appearance":"clear","appearance_percent":{"frost":90,"solid":80,"clear":30},"simple_lock_screen":true,"menu_bar_icon":false,"opacity":0.7}"#,
        );
        assert_eq!(s.appearance, Appearance::Transparent);
        // Old opacity-style percents are not reused as --v levels.
        assert_eq!(s.appearance_levels, AppearanceLevels::default());
        assert!(s.minimal);
        assert!(!s.show_menubar_icon);

        let s = parse_settings_json(r#"{"appearance":"solid"}"#);
        assert_eq!(s.appearance, Appearance::Frosted);
        let s = parse_settings_json(r#"{"appearance":"frost"}"#);
        assert_eq!(s.appearance, Appearance::Frosted);
    }

    #[test]
    fn bad_field_does_not_reset_others() {
        let s = parse_settings_json(
            r#"{"appearance":"amber","display_on":"yes","appearance_levels":{"midnight":20,"amber":"x"},"hotkey":"Control+Shift+K"}"#,
        );
        assert_eq!(s.appearance, Appearance::Amber);
        // Invalid display_on value → default true.
        assert!(s.display_on);
        assert_eq!(s.appearance_levels, AppearanceLevels { midnight: 20, ..AppearanceLevels::default() });
        assert_eq!(s.hotkey, "Control+Shift+K");
    }

    #[test]
    fn stored_levels_not_overwritten_by_opacity() {
        let s = parse_settings_json(
            r#"{"appearance":"frosted","appearance_levels":{"midnight":0,"amber":0,"celadon":0,"frosted":70,"transparent":95},"opacity":0.92,"frost":true}"#,
        );
        assert_eq!(s.appearance_levels.frosted, 70);
        assert!((s.opacity - 0.30).abs() < 0.001);
    }
}

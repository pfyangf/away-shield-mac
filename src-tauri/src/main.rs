// Hide the console window on Windows in release builds (harmless elsewhere).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    away_shield_mac_lib::run()
}

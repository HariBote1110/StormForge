// StormForge native (Slint) GUI — iteration 3: playlist parity, mod deletion, Steam
// auto-detection, share strings, i18n and a repair action.
//
// Shares the Electron app's store.json (see `stormforge_core::store::electron_store_path`)
// so both versions observe the same data. Long-running rom work always happens on a
// worker thread with a Slint timer polling for completion, keeping the UI responsive.

// Windows: this is a GUI app — suppress the console window that the default
// subsystem would otherwise open alongside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod callbacks;
mod i18n;
mod jobs;
mod labels;
mod model;
mod platform;
mod window_state;
mod worker;

use std::path::PathBuf;

use slint::{ComponentHandle, SharedString};

use i18n::I18n;
use labels::apply_language;
use model::refresh;
use stormforge_core::rom::get_rom_path;
use stormforge_core::store::{electron_store_path, read_store};
use window_state::restore_window_state;

slint::include_modules!();

fn main() {
    let window = MainWindow::new().expect("failed to create window");
    let store_path = electron_store_path().unwrap_or_else(|| PathBuf::from("store.json"));

    let initial_store = read_store(&store_path);
    let tr = I18n::new(initial_store.settings.language.as_deref().unwrap_or("en"));
    apply_language(&window, &tr);
    window.set_app_version(SharedString::from(env!("CARGO_PKG_VERSION")));
    refresh(&window, &store_path);
    window.set_busy(false);
    restore_window_state(&window);

    // Guide the user up front instead of letting each operation fail with the same
    // root cause: no game directory, or a directory whose rom cannot be found.
    match &initial_store.game_directory {
        None => window.set_status_text(SharedString::from(
            "Game directory is not set — use Auto Detect in Settings, or set it in the Electron app.",
        )),
        Some(dir) => {
            let rom = get_rom_path(dir);
            if !rom.is_dir() {
                window.set_status_text(SharedString::from(format!(
                    "ROM directory not found at {} — check the game directory setting.",
                    rom.display()
                )));
            }
        }
    }

    callbacks::register_all(&window, &store_path);

    window.run().expect("failed to run window");
}

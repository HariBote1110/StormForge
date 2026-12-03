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

use std::path::{Path, PathBuf};

use slint::{ComponentHandle, SharedString};

use i18n::I18n;
use labels::apply_language;
use model::refresh;
use stormforge_core::backup_info::{default_backup_info_path, read_backup_info, stale_backup_message};
use stormforge_core::contamination::find_installed_mods;
use stormforge_core::mods::default_vanilla_backup_dir;
use stormforge_core::rom::get_rom_path;
use stormforge_core::steam::installed_build_id;
use stormforge_core::store::{electron_store_path, read_store, Mod};
use window_state::restore_window_state;
use worker::run_background_check;

slint::include_modules!();

/// Startup warning about the vanilla backup: mod contamination and/or a Stormworks update
/// since the backup was taken. Both messages are joined with a space when both apply.
fn backup_startup_warning(backup_path: &Path, game_dir: &Path, mods: &[Mod]) -> Option<String> {
    // Errors from the contamination scan are ignored: a warning is best-effort.
    let contamination = find_installed_mods(backup_path, mods)
        .ok()
        .filter(|report| !report.is_clean())
        .map(|report| {
            format!(
                "Warning: the vanilla ROM backup contains files from mods: {}. Disabling those mods will not remove them. Use \"Verify Game Files (Steam)\", then \"Update Vanilla ROM Backup\".",
                report.installed_mods.join(", ")
            )
        });

    let recorded = default_backup_info_path()
        .and_then(|path| read_backup_info(&path))
        .and_then(|info| info.build_id);
    let installed = installed_build_id(game_dir);
    let stale = stale_backup_message(recorded.as_deref(), installed.as_deref());

    let messages: Vec<String> = contamination.into_iter().chain(stale).collect();
    (!messages.is_empty()).then(|| messages.join(" "))
}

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

    // Warn when the vanilla backup already holds mod files (such a backup can never be made
    // vanilla by deactivating mods), or when the game was updated since the backup was taken.
    // Runs only when the rom and backup both exist.
    if let Some(dir) = &initial_store.game_directory {
        let rom_exists = get_rom_path(dir).is_dir();
        let backup_path = default_vanilla_backup_dir();
        if let (true, Some(backup_path)) = (rom_exists, backup_path) {
            if backup_path.is_dir() {
                let mods = initial_store.mods.clone();
                let game_dir = dir.clone();
                run_background_check(&window, move || {
                    backup_startup_warning(&backup_path, &game_dir, &mods)
                });
            }
        }
    }

    window.run().expect("failed to run window");
}

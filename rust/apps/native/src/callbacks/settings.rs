use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::manifest::{default_manifest_path, invalidate_manifest};
use stormforge_core::mods::{backup_rom, default_vanilla_backup_dir};
use stormforge_core::rom::get_rom_path;
use stormforge_core::steam::detect_game_path;
use stormforge_core::store::{read_store, write_store};

use crate::i18n::I18n;
use crate::jobs::{apply_job, rom_context};
use crate::labels::apply_language;
use crate::worker::run_worker;
use crate::MainWindow;

pub fn register(window: &MainWindow, store_path: &Path) {
    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_set_language(move |index| {
            let Some(window) = window_weak.upgrade() else { return };
            let lang = if index == 1 { "ja" } else { "en" };
            let mut store = read_store(&store_path);
            store.settings.language = Some(lang.to_string());
            let _ = write_store(&store_path, &store);
            apply_language(&window, &I18n::new(lang));
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_auto_detect(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let job_store_path = store_path.clone();
            run_worker(&window, store_path.clone(), "Detecting Stormworks installation...", false, move || {
                let detected = detect_game_path().ok_or("Could not detect Stormworks installation.")?;
                let mut store = read_store(&job_store_path);
                store.game_directory = Some(detected.clone());
                write_store(&job_store_path, &store).map_err(|e| e.to_string())?;

                let rom_path = get_rom_path(&detected);
                if rom_path.is_dir() {
                    let backup_path =
                        default_vanilla_backup_dir().ok_or("Could not resolve backup directory.")?;
                    backup_rom(&rom_path, &backup_path).map_err(|e| e.to_string())?;
                    // The backup changed, so every manifest assumption is stale.
                    let manifest_path = default_manifest_path().ok_or("Could not resolve manifest path.")?;
                    invalidate_manifest(&manifest_path).map_err(|e| e.to_string())?;
                }
                Ok(format!("Detected: {}", detected.display()))
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_backup_rom(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let job_store_path = store_path.clone();
            run_worker(&window, store_path.clone(), "Backing up vanilla ROM...", false, move || {
                let (_store, rom_path, backup_path, manifest_path) = rom_context(&job_store_path)?;
                if !rom_path.is_dir() {
                    return Err(format!("ROM directory not found: {}", rom_path.display()));
                }
                backup_rom(&rom_path, &backup_path).map_err(|e| e.to_string())?;
                // The backup changed, so every manifest assumption is stale.
                invalidate_manifest(&manifest_path).map_err(|e| e.to_string())?;
                Ok("Vanilla ROM backup updated.".to_string())
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_repair(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let job_store_path = store_path.clone();
            run_worker(&window, store_path.clone(), "Repairing (full rebuild)...", true, move || {
                // Dropping the manifest forces the next apply onto the full-rebuild path.
                let manifest_path = default_manifest_path().ok_or("Could not resolve manifest path.")?;
                invalidate_manifest(&manifest_path).map_err(|e| e.to_string())?;
                apply_job(&job_store_path)
            });
        });
    }
}

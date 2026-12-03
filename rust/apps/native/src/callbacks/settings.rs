use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::backup_info::{default_backup_info_path, write_backup_info, BackupInfo};
use stormforge_core::manifest::{default_manifest_path, invalidate_manifest};
use stormforge_core::mods::{backup_rom_checked, default_vanilla_backup_dir, ModError};
use stormforge_core::rom::get_rom_path;
use stormforge_core::steam::{detect_game_path, installed_build_id};
use stormforge_core::store::{read_store, write_store};

use crate::i18n::I18n;
use crate::jobs::{apply_job, rom_context};
use crate::labels::apply_language;
use crate::worker::run_worker;
use crate::MainWindow;

/// Remember the Steam build the vanilla backup was taken from, so a later game update
/// can be detected. Best-effort: a failure here must never fail the backup itself.
fn record_backup_info(game_dir: Option<&Path>) {
    let Some(info_path) = default_backup_info_path() else { return };
    let info = BackupInfo { build_id: game_dir.and_then(installed_build_id) };
    let _ = write_backup_info(&info_path, &info);
}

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
                let mut message = format!("Detected: {}", detected.display());
                if rom_path.is_dir() {
                    let backup_path =
                        default_vanilla_backup_dir().ok_or("Could not resolve backup directory.")?;
                    match backup_rom_checked(&rom_path, &backup_path, &store.mods) {
                        Ok(()) => {
                            record_backup_info(Some(detected.as_path()));
                            // The backup changed, so every manifest assumption is stale.
                            let manifest_path =
                                default_manifest_path().ok_or("Could not resolve manifest path.")?;
                            invalidate_manifest(&manifest_path).map_err(|e| e.to_string())?;
                        }
                        // Detection itself succeeded; only the backup is skipped.
                        Err(ModError::RomNotVanilla(names)) => {
                            message = format!(
                                "{message} (backup skipped: the ROM contains files from mods: {})",
                                names.join(", ")
                            );
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                }
                Ok(message)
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
                let (store, rom_path, backup_path, manifest_path) = rom_context(&job_store_path)?;
                if !rom_path.is_dir() {
                    return Err(format!("ROM directory not found: {}", rom_path.display()));
                }
                match backup_rom_checked(&rom_path, &backup_path, &store.mods) {
                    Ok(()) => {}
                    Err(ModError::RomNotVanilla(names)) => {
                        return Err(format!(
                            "Backup refused: the ROM still contains files from mods: {}. Deactivate all mods and Apply, or use \"Verify Game Files (Steam)\", then back up again.",
                            names.join(", ")
                        ));
                    }
                    Err(e) => return Err(e.to_string()),
                }
                record_backup_info(store.game_directory.as_deref());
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

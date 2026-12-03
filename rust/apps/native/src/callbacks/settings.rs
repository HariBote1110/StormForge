use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::manifest::{default_manifest_path, invalidate_manifest};
use stormforge_core::mods::{backup_rom_checked, default_vanilla_backup_dir, ModError};
use stormforge_core::rom::get_rom_path;
use stormforge_core::steam::detect_game_path;
use stormforge_core::store::{read_store, write_store};

use crate::i18n::I18n;
use crate::jobs::{apply_job, record_backup_info, rom_context, verify_and_backup_job};
use crate::labels::apply_language;
use crate::platform::confirm;
use crate::worker::run_worker;
use crate::MainWindow;

/// The plain backup (no Steam verification): back up the rom as it is, if it is vanilla.
fn backup_only_job(store_path: &Path) -> Result<String, String> {
    let (store, rom_path, backup_path, manifest_path) = rom_context(store_path)?;
    if !rom_path.is_dir() {
        return Err(format!("ROM directory not found: {}", rom_path.display()));
    }
    match backup_rom_checked(&rom_path, &backup_path, &store.mods) {
        Ok(()) => {}
        Err(ModError::RomNotVanilla(names)) => {
            return Err(format!(
                "Backup refused: the ROM still contains files from mods: {}. Deactivate all mods and Apply, or use \"Update Vanilla ROM Backup\" and choose to verify in Steam.",
                names.join(", ")
            ));
        }
        Err(e) => return Err(e.to_string()),
    }
    record_backup_info(store.game_directory.as_deref());
    // The backup changed, so every manifest assumption is stale.
    invalidate_manifest(&manifest_path).map_err(|e| e.to_string())?;
    Ok("Vanilla ROM backup updated.".to_string())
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
            // The dialog runs on the main thread (rfd requirement), before any worker starts.
            let language = read_store(&store_path).settings.language;
            let tr = I18n::new(language.as_deref().unwrap_or("en"));
            let verify_first =
                confirm(&tr.t("VERIFY_BEFORE_BACKUP_TITLE"), &tr.t("VERIFY_BEFORE_BACKUP_MESSAGE"));

            let job_store_path = store_path.clone();
            if verify_first {
                run_worker(&window, store_path.clone(), "Verifying game files in Steam...", true, move || {
                    verify_and_backup_job(&job_store_path)
                });
            } else {
                run_worker(&window, store_path.clone(), "Backing up vanilla ROM...", false, move || {
                    backup_only_job(&job_store_path)
                });
            }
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

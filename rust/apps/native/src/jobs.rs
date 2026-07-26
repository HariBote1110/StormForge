// Rom job bodies: shared logic for resolving paths, applying mods and adding mod files.

use std::path::{Path, PathBuf};

use stormforge_core::apply::differential_apply_recording;
use stormforge_core::manifest::default_manifest_path;
use stormforge_core::mods::{add_mod_from_path, default_vanilla_backup_dir};
use stormforge_core::rom::get_rom_path;
use stormforge_core::store::{read_store, write_store, Store};

use crate::worker::format_stats;

/// Resolve the rom/backup/manifest paths from the store, shared by every rom job.
pub fn rom_context(store_path: &Path) -> Result<(Store, PathBuf, PathBuf, PathBuf), String> {
    let store = read_store(store_path);
    let game_directory = store.game_directory.clone().ok_or_else(|| "Game directory is not set.".to_string())?;
    let rom_path = get_rom_path(&game_directory);
    let backup_path = default_vanilla_backup_dir().ok_or_else(|| "Could not resolve backup directory.".to_string())?;
    let manifest_path = default_manifest_path().ok_or_else(|| "Could not resolve manifest path.".to_string())?;
    Ok((store, rom_path, backup_path, manifest_path))
}

/// The differential-apply job body, shared by Apply Changes, playlist Load and Repair.
pub fn apply_job(store_path: &Path) -> Result<String, String> {
    let started = std::time::Instant::now();
    let (store, rom_path, backup_path, manifest_path) = rom_context(store_path)?;
    let active_mods: Vec<_> = store.mods.iter().filter(|m| m.active).cloned().collect();
    let (stats, installed_files) =
        differential_apply_recording(&rom_path, &backup_path, &active_mods, &manifest_path)
            .map_err(|e| e.to_string())?;

    // Mirror installedFiles back into the shared store.json: the Electron app's Smart
    // Fast Copy relies on it to know which rom folders to restore, and would corrupt
    // the rom state on its next apply if we left it stale.
    let mut store = read_store(store_path);
    store.installed_files = installed_files;
    write_store(store_path, &store).map_err(|e| e.to_string())?;

    Ok(format_stats(&stats, started.elapsed()))
}

/// Extract a mod archive and register (or replace) it in the store. Shared by the Add
/// Mod button and file drag-and-drop. Returns the status-line message.
pub fn add_mod_file(store_path: &Path, path: &Path) -> Result<String, String> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if extension != "slp" && extension != "zip" {
        return Err(format!("'{}' is not a .slp/.zip mod package.", path.display()));
    }

    let mod_name =
        path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "mod".to_string());
    let mods_dir = store_path.parent().map(|p| p.join("mods")).unwrap_or_else(|| PathBuf::from("mods"));

    let new_mod = add_mod_from_path(path, &mods_dir, &mod_name).map_err(|e| e.to_string())?;
    let mut store = read_store(store_path);
    if let Some(existing) = store.mods.iter_mut().find(|m| m.name == new_mod.name) {
        *existing = new_mod;
    } else {
        store.mods.push(new_mod);
    }
    write_store(store_path, &store).map_err(|e| e.to_string())?;
    Ok(format!("Added mod '{mod_name}'."))
}

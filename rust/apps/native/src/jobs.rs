// Rom job bodies: shared logic for resolving paths, applying mods and adding mod files.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use stormforge_core::apply::differential_apply_recording;
use stormforge_core::backup_info::{default_backup_info_path, write_backup_info, BackupInfo};
use stormforge_core::manifest::{default_manifest_path, invalidate_manifest};
use stormforge_core::mods::{
    add_mod_from_path, backup_rom_checked, default_vanilla_backup_dir, mods_for_purge, purge_mod_files,
    ModError,
};
use stormforge_core::rom::get_rom_path;
use stormforge_core::steam::{content_log_path, installed_build_id, STORMWORKS_APP_ID};
use stormforge_core::steam_log::{wait_for_validation, WaitError};
use stormforge_core::store::{read_store, write_store, Mod, Store};

use crate::platform::validate_game_files;
use crate::worker::format_stats;

/// How long Steam may take to start verifying after the request, before giving up.
const VERIFY_START_TIMEOUT: Duration = Duration::from_secs(90);
/// Upper bound for a whole verification run, so a stuck run cannot hold the busy state.
const VERIFY_TOTAL_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const VERIFY_POLL: Duration = Duration::from_millis(500);
/// Appended to every failure after the mods have been purged from the game.
const MODS_REMOVED_HINT: &str =
    "Your mods were removed from the game for the verification — use \"Repair (full rebuild)\" to re-apply them.";

/// Remember the Steam build the vanilla backup was taken from, so a later game update
/// can be detected. Best-effort: a failure here must never fail the backup itself.
pub fn record_backup_info(game_dir: Option<&Path>) {
    let Some(info_path) = default_backup_info_path() else { return };
    let info = BackupInfo { build_id: game_dir.and_then(installed_build_id) };
    let _ = write_backup_info(&info_path, &info);
}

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

/// "Update Vanilla ROM Backup" with Steam verification. Order matters: every precondition
/// is checked before the rom is touched. Then the files of every mod in the mods folder
/// (registered or not) are purged, Steam restores the vanilla files (it does not delete
/// extra files, hence the purge), the now-vanilla rom is backed up, and the active mods are
/// re-applied.
pub fn verify_and_backup_job(store_path: &Path) -> Result<String, String> {
    let (store, rom_path, backup_path, manifest_path) = rom_context(store_path)?;
    if !rom_path.is_dir() {
        return Err(format!("ROM directory not found: {}", rom_path.display()));
    }
    // Checked before anything is purged: without the log there is no way to tell when
    // Steam has finished, and the rom would be left without its mods.
    let log_path = content_log_path().filter(|p| p.is_file()).ok_or_else(|| {
        "Could not find Steam's content log; cannot follow the verification. Verify the game files in Steam manually, then choose \"No\" to back up directly."
            .to_string()
    })?;

    let purge_set = mods_for_purge(&mods_dir(store_path), &store.mods).map_err(|e| e.to_string())?;
    purge_mod_files(&rom_path, &purge_set).map_err(|e| format!("{e} {MODS_REMOVED_HINT}"))?;
    verify_and_restore(store_path, &store, &purge_set, &rom_path, &backup_path, &manifest_path, &log_path)
        .map_err(|e| format!("{e} {MODS_REMOVED_HINT}"))
}

/// Everything after the purge. Its errors all leave the mods removed from the game, so the
/// caller appends `MODS_REMOVED_HINT` to them once.
fn verify_and_restore(
    store_path: &Path,
    store: &Store,
    purge_set: &[Mod],
    rom_path: &Path,
    backup_path: &Path,
    manifest_path: &Path,
    log_path: &Path,
) -> Result<String, String> {
    invalidate_manifest(manifest_path).map_err(|e| e.to_string())?;

    let offset = fs::metadata(log_path).map(|m| m.len()).unwrap_or(0);
    validate_game_files()?;
    let outcome = wait_for_validation(
        log_path,
        offset,
        STORMWORKS_APP_ID,
        VERIFY_START_TIMEOUT,
        VERIFY_TOTAL_TIMEOUT,
        VERIFY_POLL,
    )
    .map_err(|e| match e {
        WaitError::NotStarted => {
            "Steam did not start verifying the game files. Make sure Steam is running and the game is closed, then try again."
                .to_string()
        }
        WaitError::TimedOut => "Timed out waiting for Steam to finish verifying the game files.".to_string(),
        WaitError::Io(e) => e.to_string(),
    })?;
    if !outcome.succeeded() {
        return Err(format!("Steam reported \"{}\" while verifying the game files.", outcome.result));
    }

    match backup_rom_checked(rom_path, backup_path, purge_set) {
        Ok(()) => {}
        Err(ModError::RomNotVanilla(names)) => {
            return Err(format!(
                "The ROM still contains files from mods after verification: {}.",
                names.join(", ")
            ));
        }
        Err(e) => return Err(e.to_string()),
    }
    record_backup_info(store.game_directory.as_deref());
    // The backup changed, so every manifest assumption is stale.
    invalidate_manifest(manifest_path).map_err(|e| e.to_string())?;

    let applied = apply_job(store_path)?;
    let verified = outcome.summary.unwrap_or_else(|| "done".to_string());
    Ok(format!("Verified ({verified}), backed up the vanilla ROM, and re-applied mods. {applied}"))
}

/// The mods folder that sits next to store.json.
fn mods_dir(store_path: &Path) -> PathBuf {
    store_path.parent().map(|p| p.join("mods")).unwrap_or_else(|| PathBuf::from("mods"))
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

    let new_mod = add_mod_from_path(path, &mods_dir(store_path), &mod_name).map_err(|e| e.to_string())?;
    let mut store = read_store(store_path);
    if let Some(existing) = store.mods.iter_mut().find(|m| m.name == new_mod.name) {
        *existing = new_mod;
    } else {
        store.mods.push(new_mod);
    }
    write_store(store_path, &store).map_err(|e| e.to_string())?;
    Ok(format!("Added mod '{mod_name}'."))
}

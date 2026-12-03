//! Mod installation and ROM rebuilding, ported from `src/main/modService.js` and the
//! `add-mod` handler in `src/main/ipcHandlers.js`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::apply::walk_files;
use crate::contamination::find_installed_mods;
use crate::metadata::{parse_metadata_xml, ModMetadata};
use crate::store::Mod;

/// The mod subfolders that get copied into the rom, and their (lowercased) destination
/// names — matches `modFolders` in `installMod()` in `src/main/modService.js`.
pub const MOD_FOLDERS: &[&str] = &["Meshes", "Definitions", "Audio", "Graphics", "Data"];

#[derive(Debug, Error)]
pub enum ModError {
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("vanilla ROM backup not found at {0}")]
    BackupMissing(PathBuf),
    #[error("game directory is not set")]
    GameDirectoryNotSet,
    #[error("rom still contains files from mods: {}", .0.join(", "))]
    RomNotVanilla(Vec<String>),
}

/// The default location for the vanilla ROM backup used by the Rust native app.
///
/// Divergence from Electron: `src/main/modService.js` stores this under
/// `app.getPath('userData')/vanilla_rom_backup` (Electron's per-app-name userData dir).
/// The Rust app has no Electron runtime to ask, so this uses the platform data directory
/// (`dirs::data_dir()`) plus `StormForge/vanilla_rom_backup` instead. This is a
/// deliberate, documented divergence — the two apps do not currently share a backup.
pub fn default_vanilla_backup_dir() -> Option<PathBuf> {
    let data_dir = dirs::data_dir()?;
    Some(data_dir.join("StormForge").join("vanilla_rom_backup"))
}

// All directory copies go through `fsops::clone_dir_recursive`, which prefers
// filesystem clones (clonefile on APFS) over byte copies.
use crate::fsops::{clone_dir_recursive as copy_dir_recursive, remove_dir_all_robust};

/// Extract a `.slp`/`.zip` mod package into `mods_dir/<mod_name>`, reading its
/// `Metadata.xml` for author/version. Mirrors the `add-mod` IPC handler.
///
/// `mod_name` is expected to be the archive's basename without extension, as computed by
/// the caller (matching `path.basename(filePath, path.extname(filePath))` in the JS).
pub fn add_mod_from_path(archive_path: &Path, mods_dir: &Path, mod_name: &str) -> Result<Mod, ModError> {
    let extract_path = mods_dir.join(mod_name);
    let temp_extract_path = mods_dir.join(format!("__temp_{mod_name}"));

    fs::create_dir_all(&temp_extract_path)?;

    {
        let file = fs::File::open(archive_path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        archive.extract(&temp_extract_path)?;
    }

    // If the archive contained a single top-level directory, treat that as the mod
    // root (matching the JS handler's single-root-folder unwrap).
    let mut entries: Vec<PathBuf> = fs::read_dir(&temp_extract_path)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    entries.sort();

    let mod_root_path = if entries.len() == 1 && entries[0].is_dir() {
        entries[0].clone()
    } else {
        temp_extract_path.clone()
    };

    fs::create_dir_all(&extract_path)?;
    copy_dir_recursive(&mod_root_path, &extract_path)?;
    fs::remove_dir_all(&temp_extract_path)?;

    let metadata_path = extract_path.join("Metadata.xml");
    let metadata = if metadata_path.exists() {
        let xml = fs::read_to_string(&metadata_path)?;
        parse_metadata_xml(&xml)
    } else {
        ModMetadata::default()
    };

    Ok(Mod {
        name: mod_name.to_string(),
        path: extract_path,
        author: metadata.author,
        version: metadata.version,
        active: false,
    })
}

/// Remove a mod entirely: delete its extracted directory (if present) and drop its
/// entry from the store's mod list. Mirrors the Electron `delete-mod` IPC handler.
pub fn delete_mod(store: &mut crate::store::Store, mod_name: &str) -> Result<(), ModError> {
    let Some(position) = store.mods.iter().position(|m| m.name == mod_name) else {
        return Err(ModError::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!("mod '{mod_name}' not found in store"),
        )));
    };

    let mod_path = store.mods[position].path.clone();
    if mod_path.exists() {
        fs::remove_dir_all(&mod_path)?;
    }
    store.mods.remove(position);
    Ok(())
}

/// Install a single mod into the rom: copies each present `MOD_FOLDERS` subdirectory
/// into the lowercased destination folder under `rom_path`, returning every destination
/// file path so it can be recorded in `store.installedFiles`. Mirrors `installMod()`.
pub fn install_mod(mod_entry: &Mod, rom_path: &Path) -> Result<Vec<PathBuf>, ModError> {
    let mut installed_files = Vec::new();

    for folder in MOD_FOLDERS {
        let source_dir = mod_entry.path.join(folder);
        if !source_dir.is_dir() {
            continue;
        }

        let dest_dir = rom_path.join(folder.to_lowercase());
        fs::create_dir_all(&dest_dir)?;
        copy_dir_recursive(&source_dir, &dest_dir)?;

        for entry in fs::read_dir(&source_dir)? {
            let entry = entry?;
            installed_files.push(dest_dir.join(entry.file_name()));
        }
    }

    Ok(installed_files)
}

/// Back up the current rom directory (assumed vanilla/unmodded) to `backup_path`.
/// Mirrors `backupRom()`: clears the backup dir first, then copies the rom into it.
pub fn backup_rom(rom_path: &Path, backup_path: &Path) -> Result<(), ModError> {
    if backup_path.exists() {
        remove_dir_all_robust(backup_path)?;
    }
    fs::create_dir_all(backup_path)?;
    copy_dir_recursive(rom_path, backup_path)?;
    Ok(())
}

/// Back up `rom_path` to `backup_path`, but only when the rom is vanilla: refuses with
/// `RomNotVanilla` when any of `mods` is still installed in it. A refused call leaves
/// `backup_path` untouched.
pub fn backup_rom_checked(rom_path: &Path, backup_path: &Path, mods: &[Mod]) -> Result<(), ModError> {
    let report = find_installed_mods(rom_path, mods)?;
    if !report.is_clean() {
        return Err(ModError::RomNotVanilla(report.installed_mods));
    }
    backup_rom(rom_path, backup_path)
}

/// Delete the rom files that the registered `mods` install (active or not): for every
/// `MOD_FOLDERS` file of each mod, the rom file at the mapped path is removed when it
/// exists as a file. Directories, unrelated rom files and missing files are left alone.
/// Returns how many files were deleted. Steam's verify restores modified files but never
/// deletes extra ones, so this runs before a verification.
pub fn purge_mod_files(rom_path: &Path, mods: &[Mod]) -> io::Result<usize> {
    let mut removed = 0;
    for mod_entry in mods {
        for (_mod_file, rom_rel) in mod_file_mapping(mod_entry)? {
            let target = rom_path.join(rom_rel);
            match fs::metadata(&target) {
                Ok(meta) if meta.is_file() => {
                    fs::remove_file(&target)?;
                    removed += 1;
                }
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
        }
    }
    Ok(removed)
}

/// The mods whose files should be purged: every `registered` mod (unchanged, in order),
/// followed by an inactive synthetic entry for each immediate subfolder of `mods_dir` that
/// no registered mod points at. Sorted by folder name. `__temp_` folders (left by an
/// interrupted extraction) are skipped, and plain files in `mods_dir` are ignored.
pub fn mods_for_purge(mods_dir: &Path, registered: &[Mod]) -> io::Result<Vec<Mod>> {
    let mut result = registered.to_vec();
    if !mods_dir.is_dir() {
        return Ok(result);
    }

    let registered_folders: Vec<PathBuf> = registered.iter().map(|m| canonical_or_self(&m.path)).collect();
    let mut unregistered = Vec::new();
    for dir_entry in fs::read_dir(mods_dir)? {
        let path = dir_entry?.path();
        if !path.is_dir() {
            continue;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with("__temp_") || registered_folders.contains(&canonical_or_self(&path)) {
            continue;
        }
        unregistered.push(Mod {
            name,
            path,
            author: "Unknown".to_string(),
            version: "Unknown".to_string(),
            active: false,
        });
    }
    unregistered.sort_by(|a, b| a.name.cmp(&b.name));
    result.extend(unregistered);
    Ok(result)
}

/// `fs::canonicalize` when the path resolves, otherwise the path as given.
fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The `MOD_FOLDERS` files of `mod_entry` paired as `(source file, rom-relative path)`.
/// The rom path keeps the lowercased top-level folder and the inner path unchanged, the
/// same mapping `apply::build_desired_state` uses. Empty when the mod directory is
/// missing. Shared by contamination detection and purging so both agree on the mapping.
pub(crate) fn mod_file_mapping(mod_entry: &Mod) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut mapping = Vec::new();
    if !mod_entry.path.is_dir() {
        return Ok(mapping);
    }
    for dir_entry in fs::read_dir(&mod_entry.path)? {
        let dir_entry = dir_entry?;
        if !dir_entry.file_type()?.is_dir() {
            continue;
        }
        let folder_name = dir_entry.file_name().to_string_lossy().to_lowercase();
        if !MOD_FOLDERS.iter().any(|f| f.to_lowercase() == folder_name) {
            continue;
        }

        let folder_path = dir_entry.path();
        for (inner_rel, _metadata) in walk_files(&folder_path)? {
            let inner: PathBuf = inner_rel.split('/').collect();
            mapping.push((folder_path.join(&inner), PathBuf::from(&folder_name).join(&inner)));
        }
    }
    Ok(mapping)
}

/// Restore the rom from the vanilla backup, then install every active mod, returning a
/// map of mod name -> installed file paths (for `store.installedFiles`). Mirrors
/// `rebuildRomFromActiveMods()`'s full-restore path.
///
/// Note (divergence from a planned "Smart Fast Copy" path): at the time of this port,
/// `src/main/modService.js` only implements the full clear-and-restore path described
/// above — there is no incremental/fast-copy branch in the current Electron codebase to
/// port. `Settings::fast_copy` is defined on the Rust side for forward compatibility, but
/// this function always performs a full rebuild for now.
pub fn rebuild_rom_from_active_mods(
    rom_path: &Path,
    vanilla_backup_path: &Path,
    active_mods: &[Mod],
) -> Result<std::collections::BTreeMap<String, Vec<PathBuf>>, ModError> {
    if !vanilla_backup_path.exists() {
        return Err(ModError::BackupMissing(vanilla_backup_path.to_path_buf()));
    }

    if rom_path.exists() {
        remove_dir_all_robust(rom_path)?;
    }
    fs::create_dir_all(rom_path)?;
    copy_dir_recursive(vanilla_backup_path, rom_path)?;

    let mut installed_files = std::collections::BTreeMap::new();
    for mod_entry in active_mods {
        let files = install_mod(mod_entry, rom_path)?;
        installed_files.insert(mod_entry.name.clone(), files);
    }

    Ok(installed_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    fn write_file(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::create(path).unwrap();
        file.write_all(contents.as_bytes()).unwrap();
    }

    #[test]
    fn install_mod_copies_folders_to_lowercased_dests_and_records_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mod_dir = tmp.path().join("MyMod");
        write_file(&mod_dir.join("Data").join("thing.xml"), "<xml/>");
        write_file(&mod_dir.join("Meshes").join("mesh.mesh"), "meshdata");

        let rom_path = tmp.path().join("rom");
        fs::create_dir_all(&rom_path).unwrap();

        let mod_entry = Mod {
            name: "MyMod".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: true,
        };

        let installed = install_mod(&mod_entry, &rom_path).unwrap();

        assert!(rom_path.join("data").join("thing.xml").exists());
        assert!(rom_path.join("meshes").join("mesh.mesh").exists());
        // Destination folder names must be lowercase (checked via directory listing
        // rather than a negative `Data`-exists check, since case-insensitive
        // filesystems such as default macOS APFS volumes would make that check
        // meaningless).
        let dest_names: Vec<String> = fs::read_dir(&rom_path)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(dest_names.contains(&"data".to_string()));
        assert!(dest_names.contains(&"meshes".to_string()));

        assert_eq!(installed.len(), 2);
        assert!(installed.iter().any(|p| p.ends_with("data/thing.xml") || p.ends_with("data\\thing.xml")));
    }

    #[test]
    fn install_mod_skips_absent_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let mod_dir = tmp.path().join("EmptyMod");
        fs::create_dir_all(&mod_dir).unwrap();
        let rom_path = tmp.path().join("rom");
        fs::create_dir_all(&rom_path).unwrap();

        let mod_entry = Mod {
            name: "EmptyMod".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: true,
        };

        let installed = install_mod(&mod_entry, &rom_path).unwrap();
        assert!(installed.is_empty());
    }

    #[test]
    fn rebuild_restores_from_backup_then_installs_active_mods() {
        let tmp = tempfile::tempdir().unwrap();

        // Vanilla backup contains one baseline file.
        let backup_path = tmp.path().join("vanilla_backup");
        write_file(&backup_path.join("data").join("vanilla.xml"), "<vanilla/>");

        // Rom starts out already populated with a stale mod file that must be wiped.
        let rom_path = tmp.path().join("rom");
        write_file(&rom_path.join("data").join("stale.xml"), "<stale/>");

        // One active mod, one inactive mod (inactive must not be installed).
        let active_mod_dir = tmp.path().join("mods").join("Active");
        write_file(&active_mod_dir.join("Data").join("active.xml"), "<active/>");
        let active_mod = Mod {
            name: "Active".to_string(),
            path: active_mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: true,
        };

        let installed_files =
            rebuild_rom_from_active_mods(&rom_path, &backup_path, std::slice::from_ref(&active_mod)).unwrap();

        // Vanilla baseline file restored.
        assert!(rom_path.join("data").join("vanilla.xml").exists());
        // Stale leftover file gone.
        assert!(!rom_path.join("data").join("stale.xml").exists());
        // Active mod installed.
        assert!(rom_path.join("data").join("active.xml").exists());

        assert!(installed_files.contains_key("Active"));
        assert_eq!(installed_files["Active"].len(), 1);
    }

    #[test]
    fn rebuild_errors_when_backup_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let rom_path = tmp.path().join("rom");
        let backup_path = tmp.path().join("no_such_backup");

        let result = rebuild_rom_from_active_mods(&rom_path, &backup_path, &[]);
        assert!(matches!(result, Err(ModError::BackupMissing(_))));
    }

    /// Build a tiny zip archive at `zip_path` containing `<root_dir>/Metadata.xml` and
    /// `<root_dir>/Data/thing.xml`, simulating a single-root-folder `.slp` package.
    fn write_fixture_zip(zip_path: &Path, root_dir: &str) {
        let file = File::create(zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options: zip::write::FileOptions<()> = zip::write::FileOptions::default();

        zip.start_file(format!("{root_dir}/Metadata.xml"), options).unwrap();
        zip.write_all(b"<Metadata><Author>Tester</Author><Version>9.9</Version></Metadata>")
            .unwrap();

        zip.start_file(format!("{root_dir}/Data/thing.xml"), options).unwrap();
        zip.write_all(b"<xml/>").unwrap();

        zip.finish().unwrap();
    }

    #[test]
    fn add_mod_from_path_extracts_single_root_folder_and_reads_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let zip_path = tmp.path().join("MyMod.slp");
        write_fixture_zip(&zip_path, "MyMod");

        let mods_dir = tmp.path().join("mods");
        fs::create_dir_all(&mods_dir).unwrap();

        let mod_entry = add_mod_from_path(&zip_path, &mods_dir, "MyMod").unwrap();

        assert_eq!(mod_entry.name, "MyMod");
        assert_eq!(mod_entry.author, "Tester");
        assert_eq!(mod_entry.version, "9.9");
        assert!(!mod_entry.active);
        assert!(mod_entry.path.join("Metadata.xml").exists());
        assert!(mod_entry.path.join("Data").join("thing.xml").exists());
        // The single root folder ("MyMod/") must be unwrapped, not preserved as nesting.
        assert!(!mod_entry.path.join("MyMod").exists());
    }

    #[test]
    fn delete_mod_removes_directory_and_store_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let mod_dir = tmp.path().join("Doomed");
        write_file(&mod_dir.join("Data").join("x.xml"), "<x/>");

        let mut store = crate::store::Store::default();
        store.mods.push(Mod {
            name: "Doomed".into(),
            path: mod_dir.clone(),
            author: "A".into(),
            version: "1".into(),
            active: false,
        });

        delete_mod(&mut store, "Doomed").unwrap();
        assert!(store.mods.is_empty());
        assert!(!mod_dir.exists());

        // Deleting again reports not-found.
        assert!(delete_mod(&mut store, "Doomed").is_err());
    }

    #[test]
    fn backup_rom_copies_current_rom_into_backup_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let rom_path = tmp.path().join("rom");
        write_file(&rom_path.join("data").join("vanilla.xml"), "<vanilla/>");

        let backup_path = tmp.path().join("backup");
        backup_rom(&rom_path, &backup_path).unwrap();

        assert!(backup_path.join("data").join("vanilla.xml").exists());
    }

    #[test]
    fn backup_rom_checked_refuses_contaminated_rom_and_keeps_existing_backup() {
        let tmp = tempfile::tempdir().unwrap();

        // The rom still has a mod-added file.
        let mod_dir = tmp.path().join("mods").join("Dirty");
        write_file(&mod_dir.join("Data").join("added.xml"), "<added/>");
        let rom_path = tmp.path().join("rom");
        write_file(&rom_path.join("data").join("added.xml"), "<added/>");

        // An existing backup with known contents must survive a refused backup.
        let backup_path = tmp.path().join("backup");
        write_file(&backup_path.join("data").join("old.xml"), "<old/>");

        let mod_entry = Mod {
            name: "Dirty".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: false,
        };

        let result = backup_rom_checked(&rom_path, &backup_path, std::slice::from_ref(&mod_entry));
        match result {
            Err(ModError::RomNotVanilla(names)) => assert_eq!(names, vec!["Dirty".to_string()]),
            other => panic!("expected RomNotVanilla, got {other:?}"),
        }
        assert!(backup_path.join("data").join("old.xml").exists());
        assert!(!backup_path.join("data").join("added.xml").exists());
    }

    #[test]
    fn purge_deletes_only_mapped_mod_files_and_counts_them() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");

        // Capitalised folder with a nested path, and a lowercase folder on the mod side.
        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Meshes").join("sub").join("m.mesh"), "m");
        write_file(&mod_dir.join("meshes").join("n.mesh"), "n");
        write_file(&mod_dir.join("Data").join("d.xml"), "d");
        // Not under MOD_FOLDERS: must never be touched.
        write_file(&mod_dir.join("Unrelated").join("u.bin"), "u");

        write_file(&rom.join("meshes").join("sub").join("m.mesh"), "m");
        write_file(&rom.join("meshes").join("n.mesh"), "n");
        write_file(&rom.join("data").join("d.xml"), "d");
        // Vanilla file the mod does not ship, and a non-mapped rom file.
        write_file(&rom.join("data").join("vanilla.xml"), "v");
        write_file(&rom.join("unrelated").join("u.bin"), "u");

        let mod_entry = Mod {
            name: "Mod".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: false,
        };

        let removed = purge_mod_files(&rom, std::slice::from_ref(&mod_entry)).unwrap();
        assert_eq!(removed, 3);
        assert!(!rom.join("meshes").join("sub").join("m.mesh").exists());
        assert!(!rom.join("meshes").join("n.mesh").exists());
        assert!(!rom.join("data").join("d.xml").exists());
        assert!(rom.join("data").join("vanilla.xml").exists());
        assert!(rom.join("unrelated").join("u.bin").exists());
        // Directories are left in place.
        assert!(rom.join("meshes").join("sub").is_dir());
    }

    #[test]
    fn purge_leaves_directories_and_missing_files_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        // The rom has a directory where the mod ships a file, and no file for the other.
        fs::create_dir_all(rom.join("data").join("b.xml")).unwrap();

        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Data").join("b.xml"), "b");
        write_file(&mod_dir.join("Data").join("missing.xml"), "m");

        let mod_entry = Mod {
            name: "Mod".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: true,
        };

        let removed = purge_mod_files(&rom, std::slice::from_ref(&mod_entry)).unwrap();
        assert_eq!(removed, 0);
        assert!(rom.join("data").join("b.xml").is_dir());
    }

    #[test]
    fn purge_counts_a_shared_file_once() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("data").join("shared.xml"), "s");

        let mod_a_dir = tmp.path().join("mods").join("A");
        write_file(&mod_a_dir.join("Data").join("shared.xml"), "a");
        let mod_b_dir = tmp.path().join("mods").join("B");
        write_file(&mod_b_dir.join("Data").join("shared.xml"), "b");

        let mods = [
            Mod { name: "A".into(), path: mod_a_dir, author: "A".into(), version: "1".into(), active: true },
            Mod { name: "B".into(), path: mod_b_dir, author: "A".into(), version: "1".into(), active: false },
        ];
        assert_eq!(purge_mod_files(&rom, &mods).unwrap(), 1);
        assert!(!rom.join("data").join("shared.xml").exists());
    }

    fn registered_mod(name: &str, path: PathBuf) -> Mod {
        Mod { name: name.into(), path, author: "A".into(), version: "1".into(), active: true }
    }

    #[test]
    fn mods_for_purge_does_not_duplicate_a_registered_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("A").join("Data").join("a.xml"), "a");
        let registered = [registered_mod("A", mods_dir.join("A"))];

        let result = mods_for_purge(&mods_dir, &registered).unwrap();
        assert_eq!(result, registered.to_vec());
    }

    #[test]
    fn mods_for_purge_adds_unregistered_folder_as_inactive_synthetic_mod() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("Loose").join("Data").join("l.xml"), "l");

        let result = mods_for_purge(&mods_dir, &[]).unwrap();
        assert_eq!(
            result,
            vec![Mod {
                name: "Loose".into(),
                path: mods_dir.join("Loose"),
                author: "Unknown".into(),
                version: "Unknown".into(),
                active: false,
            }]
        );
    }

    #[test]
    fn mods_for_purge_skips_temp_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("__temp_Half").join("Data").join("h.xml"), "h");

        assert!(mods_for_purge(&mods_dir, &[]).unwrap().is_empty());
    }

    #[test]
    fn mods_for_purge_ignores_plain_files_in_mods_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("readme.txt"), "text");

        assert!(mods_for_purge(&mods_dir, &[]).unwrap().is_empty());
    }

    #[test]
    fn mods_for_purge_returns_registered_only_when_mods_dir_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("no_such_mods");
        let registered = [registered_mod("Elsewhere", tmp.path().join("Elsewhere"))];

        let result = mods_for_purge(&mods_dir, &registered).unwrap();
        assert_eq!(result, registered.to_vec());
    }

    #[test]
    fn mods_for_purge_keeps_registered_mod_located_outside_mods_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        fs::create_dir_all(&mods_dir).unwrap();
        let outside = tmp.path().join("outside").join("Far");
        write_file(&outside.join("Data").join("f.xml"), "f");
        let registered = [registered_mod("Far", outside)];

        let result = mods_for_purge(&mods_dir, &registered).unwrap();
        assert_eq!(result, registered.to_vec());
    }

    #[test]
    fn mods_for_purge_lists_registered_first_then_unregistered_sorted_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("Zeta").join("Data").join("z.xml"), "z");
        write_file(&mods_dir.join("Charlie").join("Data").join("c.xml"), "c");
        write_file(&mods_dir.join("Alpha").join("Data").join("a.xml"), "a");
        let registered = [registered_mod("Zeta", mods_dir.join("Zeta"))];

        let names: Vec<String> = mods_for_purge(&mods_dir, &registered)
            .unwrap()
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, vec!["Zeta", "Alpha", "Charlie"]);
    }

    #[test]
    fn purge_with_mods_for_purge_removes_unregistered_mod_file() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("data").join("u.xml"), "u");
        write_file(&rom.join("data").join("vanilla.xml"), "v");

        let mods_dir = tmp.path().join("mods");
        write_file(&mods_dir.join("Unreg").join("Data").join("u.xml"), "u");

        let purge_set = mods_for_purge(&mods_dir, &[]).unwrap();
        assert_eq!(purge_mod_files(&rom, &purge_set).unwrap(), 1);
        assert!(!rom.join("data").join("u.xml").exists());
        assert!(rom.join("data").join("vanilla.xml").exists());
    }

    #[test]
    fn backup_rom_checked_writes_backup_on_clean_rom() {
        let tmp = tempfile::tempdir().unwrap();
        let rom_path = tmp.path().join("rom");
        write_file(&rom_path.join("data").join("vanilla.xml"), "<vanilla/>");

        let mod_dir = tmp.path().join("mods").join("Other");
        write_file(&mod_dir.join("Data").join("other.xml"), "<other/>");

        let backup_path = tmp.path().join("backup");
        backup_rom_checked(&rom_path, &backup_path, &[Mod {
            name: "Other".to_string(),
            path: mod_dir,
            author: "A".into(),
            version: "1".into(),
            active: false,
        }])
        .unwrap();

        assert!(backup_path.join("data").join("vanilla.xml").exists());
    }
}

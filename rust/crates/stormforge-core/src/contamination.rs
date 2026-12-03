//! Detection of mod-contaminated ROMs: a rom (or a "vanilla" backup) that still contains
//! the files a mod installs. Such a rom cannot be made vanilla by deactivating mods,
//! because the mod-added files are never removed from it.

use std::fs;
use std::io;
use std::path::Path;

use crate::mods::MOD_FOLDERS;
use crate::store::Mod;

/// The result of a contamination scan: the names of the mods that are installed in the
/// scanned root, in the order the mods were supplied.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContaminationReport {
    pub installed_mods: Vec<String>,
}

impl ContaminationReport {
    /// True when no mod was found installed in the scanned root.
    pub fn is_clean(&self) -> bool {
        self.installed_mods.is_empty()
    }
}

/// Report which of `mods` are installed in `target_root`.
///
/// A mod counts as installed when it has at least one file under its `MOD_FOLDERS`
/// subfolders and every one of those files exists in `target_root` at the same relative
/// path with identical size and bytes. Requiring every file avoids false positives from
/// mods that happen to ship some unmodified vanilla files. Mods whose directory is
/// missing or that have no `MOD_FOLDERS` files are skipped.
pub fn find_installed_mods(target_root: &Path, mods: &[Mod]) -> io::Result<ContaminationReport> {
    let _ = (target_root, mods);
    Ok(ContaminationReport::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn write_file(path: &Path, contents: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = fs::File::create(path).unwrap();
        file.write_all(contents).unwrap();
    }

    fn make_mod(name: &str, path: PathBuf) -> Mod {
        Mod {
            name: name.to_string(),
            path,
            author: "A".into(),
            version: "1".into(),
            active: false,
        }
    }

    #[test]
    fn clean_target_is_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("data").join("vanilla.xml"), b"<vanilla/>");

        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Data").join("added.xml"), b"<added/>");

        let report = find_installed_mods(&rom, &[make_mod("Mod", mod_dir)]).unwrap();
        assert!(report.is_clean());
        assert!(report.installed_mods.is_empty());
    }

    #[test]
    fn fully_present_mod_is_reported_including_nested_and_lowercase_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");

        // Mod A: capitalised folder with a nested path.
        let mod_a_dir = tmp.path().join("mods").join("ModA");
        write_file(&mod_a_dir.join("Meshes").join("sama").join("a.mesh"), b"mesh-a");
        write_file(&mod_a_dir.join("Data").join("a.xml"), b"<a/>");
        write_file(&rom.join("meshes").join("sama").join("a.mesh"), b"mesh-a");
        write_file(&rom.join("data").join("a.xml"), b"<a/>");

        // Mod B: lowercase folder name on the mod side.
        let mod_b_dir = tmp.path().join("mods").join("ModB");
        write_file(&mod_b_dir.join("meshes").join("b.mesh"), b"mesh-b");
        write_file(&rom.join("meshes").join("b.mesh"), b"mesh-b");

        let report = find_installed_mods(
            &rom,
            &[make_mod("ModA", mod_a_dir), make_mod("ModB", mod_b_dir)],
        )
        .unwrap();
        assert!(!report.is_clean());
        assert_eq!(report.installed_mods, vec!["ModA".to_string(), "ModB".to_string()]);
    }

    #[test]
    fn same_size_different_content_is_not_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("data").join("x.xml"), b"<one/>");

        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Data").join("x.xml"), b"<two/>");

        let report = find_installed_mods(&rom, &[make_mod("Mod", mod_dir)]).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn mod_with_one_file_missing_in_target_is_not_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("data").join("present.xml"), b"<p/>");

        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Data").join("present.xml"), b"<p/>");
        write_file(&mod_dir.join("Data").join("absent.xml"), b"<a/>");

        let report = find_installed_mods(&rom, &[make_mod("Mod", mod_dir)]).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn mod_shipping_vanilla_identical_file_plus_absent_mod_only_file_is_not_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        // The rom has the vanilla file the mod also ships, but not the mod-only file.
        write_file(&rom.join("data").join("vanilla_shared.xml"), b"<same/>");

        let mod_dir = tmp.path().join("mods").join("Mod");
        write_file(&mod_dir.join("Data").join("vanilla_shared.xml"), b"<same/>");
        write_file(&mod_dir.join("Data").join("mod_only.xml"), b"<only/>");

        let report = find_installed_mods(&rom, &[make_mod("Mod", mod_dir)]).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn mod_directory_missing_is_skipped_without_error() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        fs::create_dir_all(&rom).unwrap();

        let missing = tmp.path().join("mods").join("Gone");
        let report = find_installed_mods(&rom, &[make_mod("Gone", missing)]).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn mod_without_mod_folder_files_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        write_file(&rom.join("Metadata.xml"), b"<m/>");

        let mod_dir = tmp.path().join("mods").join("MetaOnly");
        write_file(&mod_dir.join("Metadata.xml"), b"<m/>");
        write_file(&mod_dir.join("Unrelated").join("u.bin"), b"u");

        let report = find_installed_mods(&rom, &[make_mod("MetaOnly", mod_dir)]).unwrap();
        assert!(report.is_clean());
    }

    #[test]
    fn inactive_mods_are_checked_too() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");
        let mod_dir = tmp.path().join("mods").join("Inactive");
        write_file(&mod_dir.join("Data").join("i.xml"), b"<i/>");
        write_file(&rom.join("data").join("i.xml"), b"<i/>");

        let mut entry = make_mod("Inactive", mod_dir);
        entry.active = false;
        let report = find_installed_mods(&rom, &[entry]).unwrap();
        assert_eq!(report.installed_mods, vec!["Inactive".to_string()]);
    }

    #[test]
    fn report_order_follows_input_order() {
        let tmp = tempfile::tempdir().unwrap();
        let rom = tmp.path().join("rom");

        let mod_a_dir = tmp.path().join("mods").join("Alpha");
        write_file(&mod_a_dir.join("Data").join("a.xml"), b"a");
        write_file(&rom.join("data").join("a.xml"), b"a");

        let mod_b_dir = tmp.path().join("mods").join("Beta");
        write_file(&mod_b_dir.join("Data").join("b.xml"), b"b");
        write_file(&rom.join("data").join("b.xml"), b"b");

        // Supply Beta before Alpha: the report must follow the input, not the name.
        let report = find_installed_mods(
            &rom,
            &[make_mod("Beta", mod_b_dir), make_mod("Alpha", mod_a_dir)],
        )
        .unwrap();
        assert_eq!(report.installed_mods, vec!["Beta".to_string(), "Alpha".to_string()]);
    }
}

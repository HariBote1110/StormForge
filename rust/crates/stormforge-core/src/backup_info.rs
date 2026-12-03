//! Metadata recorded alongside the vanilla ROM backup: the Stormworks Steam build ID that
//! was current when the backup was taken. Comparing it with the installed build tells the
//! user when the game was updated and the backup is therefore out of date.
//!
//! The info file lives next to the backup directory, never inside it: the backup
//! directory is copied back into the rom, and this file must not end up there.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What was known about the game when the vanilla backup was taken.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BackupInfo {
    /// Steam build ID at backup time, or `None` when it could not be determined.
    pub build_id: Option<String>,
}

/// `<data_dir>/StormForge/vanilla_backup_info.json`, a sibling of the backup directory.
pub fn default_backup_info_path() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("StormForge").join("vanilla_backup_info.json"))
}

/// Read the info file. `None` when it is missing or unparsable (e.g. backups made before
/// the info file existed).
pub fn read_backup_info(path: &Path) -> Option<BackupInfo> {
    let contents = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

/// Write the info file atomically: a temporary sibling file is written first and then
/// renamed over `path`.
pub fn write_backup_info(path: &Path, info: &BackupInfo) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(info).map_err(io::Error::other)?;
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp_path = PathBuf::from(tmp_name);
    std::fs::write(&tmp_path, json)?;
    std::fs::rename(&tmp_path, path)
}

/// A warning when the recorded and installed build IDs are both known and differ.
/// `None` when they match or when either side is unknown.
pub fn stale_backup_message(recorded: Option<&str>, installed: Option<&str>) -> Option<String> {
    match (recorded, installed) {
        (Some(recorded), Some(installed)) if recorded != installed => Some(format!(
            "Stormworks was updated since the vanilla backup was taken (build {recorded} -> {installed}). Use \"Update Vanilla ROM Backup\" and choose to verify in Steam."
        )),
        _ => None,
    }
}

/// The recorded and installed build IDs, when both are known and differ.
/// `None` when they match or when either side is unknown.
pub fn stale_build_ids(recorded: Option<&str>, installed: Option<&str>) -> Option<(String, String)> {
    match (recorded, installed) {
        (Some(recorded), Some(installed)) if recorded != installed => {
            Some((recorded.to_string(), installed.to_string()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_build_ids_same_build_is_none() {
        assert_eq!(stale_build_ids(Some("100"), Some("100")), None);
    }

    #[test]
    fn stale_build_ids_different_builds_returns_both() {
        assert_eq!(
            stale_build_ids(Some("100"), Some("200")),
            Some(("100".to_string(), "200".to_string()))
        );
    }

    #[test]
    fn stale_build_ids_unknown_side_is_none() {
        assert_eq!(stale_build_ids(None, Some("200")), None);
        assert_eq!(stale_build_ids(Some("100"), None), None);
        assert_eq!(stale_build_ids(None, None), None);
    }

    #[test]
    fn write_then_read_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vanilla_backup_info.json");
        let info = BackupInfo { build_id: Some("12345678".to_string()) };
        write_backup_info(&path, &info).unwrap();
        assert_eq!(read_backup_info(&path), Some(info));
    }

    #[test]
    fn write_leaves_no_temporary_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vanilla_backup_info.json");
        write_backup_info(&path, &BackupInfo { build_id: None }).unwrap();
        assert!(path.is_file());
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        assert!(!PathBuf::from(tmp).exists());
    }

    #[test]
    fn read_missing_file_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_backup_info(&dir.path().join("nope.json")), None);
    }

    #[test]
    fn info_path_is_sibling_of_backup_dir() {
        let info = default_backup_info_path().unwrap();
        let backup = crate::mods::default_vanilla_backup_dir().unwrap();
        assert_eq!(info.parent(), backup.parent());
        assert!(!info.starts_with(&backup));
    }

    #[test]
    fn stale_message_same_build_is_none() {
        assert_eq!(stale_backup_message(Some("100"), Some("100")), None);
    }

    #[test]
    fn stale_message_different_build_names_both() {
        let msg = stale_backup_message(Some("100"), Some("200")).unwrap();
        assert!(msg.contains("100"), "{msg}");
        assert!(msg.contains("200"), "{msg}");
    }

    #[test]
    fn stale_message_unknown_side_is_none() {
        assert_eq!(stale_backup_message(None, Some("200")), None);
        assert_eq!(stale_backup_message(Some("100"), None), None);
        assert_eq!(stale_backup_message(None, None), None);
    }
}

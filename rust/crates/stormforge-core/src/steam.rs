//! Steam library detection, ported from `src/main/steamUtils.js` (`detectGamePath`).
//!
//! Filesystem/OS-dependent probing (checking `Stormworks.app` exists, querying the
//! Windows registry, etc.) can't be meaningfully unit tested here, so this module keeps
//! the pure, testable part — extracting library paths that contain a given Steam AppID
//! from a `libraryfolders.vdf` file — separate from the path-probing glue.

use std::path::{Path, PathBuf};

/// Stormworks' Steam AppID.
pub const STORMWORKS_APP_ID: &str = "573090";

/// Extract every `"path"` entry from a `libraryfolders.vdf` file whose block also
/// contains the given app ID, in file order.
///
/// This mirrors the simplified parsing in the JS implementation: rather than a full VDF
/// parser, it splits the file on `"path"` and inspects each resulting block for the
/// app ID and a following `"path" "<value>"` pair.
pub fn extract_library_paths_for_app(vdf_contents: &str, app_id: &str) -> Vec<String> {
    let mut results = Vec::new();
    let quoted_app_id = format!("\"{app_id}\"");

    // Splitting on `"path"` mirrors the JS `vdfContent.split('"path"')`; the first
    // fragment is header noise before any `"path"` key and is skipped.
    let fragments: Vec<&str> = vdf_contents.split("\"path\"").collect();
    for fragment in fragments.iter().skip(1) {
        let block = format!("\"path\"{fragment}");
        if !block.contains(&quoted_app_id) {
            continue;
        }

        if let Some(path_value) = extract_first_path_value(&block) {
            results.push(path_value);
        }
    }

    results
}

/// Extract the value of the first `"path" "<value>"` pair in a VDF fragment.
fn extract_first_path_value(block: &str) -> Option<String> {
    let after_key = block.strip_prefix("\"path\"")?;
    let trimmed = after_key.trim_start();
    let inner = trimmed.strip_prefix('"')?;
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

/// Given a Steam library path and the Stormworks AppID, build the expected game
/// directory: `<library>/steamapps/common/Stormworks`, with `Stormworks.app` appended
/// on macOS (the game directory is expected to point at the `.app` bundle there).
pub fn stormworks_path_from_library(library_path: &str) -> PathBuf {
    crate::platform::stormworks_path_from_library_for(crate::platform::Platform::current(), library_path)
}

/// The Steam installation directory for the current platform, if it exists. Mirrors
/// `getSteamPath()` in the JS: on Windows the registry is consulted first (via
/// [`crate::platform::steam_root_from_registry`]), falling back to the platform's usual
/// candidate directories (see [`crate::platform::steam_root_candidates_for`]). Returns
/// the first candidate that actually exists on disk.
fn get_steam_path() -> Option<PathBuf> {
    let dirs = crate::platform::BaseDirs::from_env();
    let platform = crate::platform::Platform::current();

    let mut candidates = Vec::new();
    if let Some(registry_path) = crate::platform::steam_root_from_registry() {
        candidates.push(registry_path);
    }
    candidates.extend(crate::platform::steam_root_candidates_for(platform, &dirs));

    candidates.into_iter().find(|candidate| candidate.is_dir())
}

/// Steam's content log: `<steam root>/logs/content_log.txt`. `Some` whenever the Steam
/// root exists; the log file itself may still be missing, so callers check that.
pub fn content_log_path() -> Option<PathBuf> {
    Some(get_steam_path()?.join("logs").join("content_log.txt"))
}

/// Detect the Stormworks installation by inspecting Steam's `libraryfolders.vdf`,
/// falling back to the default library when the VDF is absent or has no match. Returns
/// the game directory in the shape the store expects (the `.app` bundle on macOS).
/// Ported from `detectGamePath()` in `src/main/steamUtils.js`.
pub fn detect_game_path() -> Option<PathBuf> {
    let steam_path = get_steam_path()?;
    let vdf_path = steam_path.join("steamapps").join("libraryfolders.vdf");

    if let Ok(vdf_contents) = std::fs::read_to_string(&vdf_path) {
        for library in extract_library_paths_for_app(&vdf_contents, STORMWORKS_APP_ID) {
            // VDF escapes backslashes on Windows; undo that before path building.
            let library = library.replace("\\\\", "\\");
            let candidate = stormworks_path_from_library(&library);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    // Fall back to the default library inside the Steam directory itself.
    let default_candidate = stormworks_path_from_library(&steam_path.to_string_lossy());
    default_candidate.exists().then_some(default_candidate)
}

/// The `"buildid"` value of an app manifest (`appmanifest_<id>.acf`), digits only.
/// Returns `None` when the key is absent or its value is not a non-empty digit string.
pub fn parse_build_id(acf_contents: &str) -> Option<String> {
    const KEY: &str = "\"buildid\"";
    let key_pos = acf_contents.find(KEY)?;
    let rest = acf_contents[key_pos + KEY.len()..].trim_start();
    let inner = rest.strip_prefix('"')?;
    let value = &inner[..inner.find('"')?];
    (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())).then(|| value.to_string())
}

/// Path of Steam's app manifest for Stormworks, derived from the game directory: the
/// first ancestor named `steamapps` (case-insensitive) owns `appmanifest_<id>.acf`.
pub fn app_manifest_path(game_dir: &Path) -> Option<PathBuf> {
    game_dir
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("steamapps")))
        .map(|steamapps| steamapps.join(format!("appmanifest_{STORMWORKS_APP_ID}.acf")))
}

/// The installed Stormworks build ID, read from the game's Steam app manifest.
/// `None` on any failure (no `steamapps` ancestor, unreadable file, no build ID).
pub fn installed_build_id(game_dir: &Path) -> Option<String> {
    let manifest = app_manifest_path(game_dir)?;
    let contents = std::fs::read_to_string(manifest).ok()?;
    parse_build_id(&contents)
}

#[cfg(test)]
mod build_id_tests {
    use super::*;
    use std::path::Path;

    // Realistic appmanifest fragment: tabs, keys before "buildid" and after it.
    const ACF: &str = r#""AppState"
{
	"appid"		"573090"
	"Universe"		"1"
	"StateFlags"		"4"
	"installdir"		"Stormworks"
	"LastUpdated"		"1700000000"
	"buildid"		"12345678"
	"BytesToDownload"		"0"
	"SizeOnDisk"		"5000000000"
}
"#;

    #[test]
    fn parse_build_id_reads_value_among_other_keys() {
        assert_eq!(parse_build_id(ACF), Some("12345678".to_string()));
    }

    #[test]
    fn parse_build_id_missing_key_is_none() {
        let acf = ACF.replace("\"buildid\"", "\"othername\"");
        assert_eq!(parse_build_id(&acf), None);
    }

    #[test]
    fn parse_build_id_non_digit_is_none() {
        let acf = ACF.replace("\"12345678\"", "\"12a45678\"");
        assert_eq!(parse_build_id(&acf), None);
    }

    #[test]
    fn app_manifest_path_for_windows_like_layout() {
        let game = Path::new("D:/SteamLibrary/steamapps/common/Stormworks");
        assert_eq!(
            app_manifest_path(game),
            Some(Path::new("D:/SteamLibrary/steamapps").join("appmanifest_573090.acf"))
        );
    }

    #[test]
    fn app_manifest_path_for_macos_like_layout() {
        let game = Path::new("/Users/me/Library/Steam/steamapps/common/Stormworks/Stormworks.app");
        assert_eq!(
            app_manifest_path(game),
            Some(Path::new("/Users/me/Library/Steam/steamapps").join("appmanifest_573090.acf"))
        );
    }

    #[test]
    fn app_manifest_path_without_steamapps_is_none() {
        assert_eq!(app_manifest_path(Path::new("/opt/games/Stormworks")), None);
    }

    #[test]
    fn installed_build_id_end_to_end_with_temp_library() {
        let dir = tempfile::tempdir().unwrap();
        let steamapps = dir.path().join("steamapps");
        let game = steamapps.join("common").join("Stormworks");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(steamapps.join("appmanifest_573090.acf"), ACF).unwrap();
        assert_eq!(installed_build_id(&game), Some("12345678".to_string()));
    }

    #[test]
    fn installed_build_id_missing_manifest_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("steamapps").join("common").join("Stormworks");
        std::fs::create_dir_all(&game).unwrap();
        assert_eq!(installed_build_id(&game), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A trimmed-down but structurally faithful fixture of a real libraryfolders.vdf.
    const FIXTURE_VDF: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"123"		"1000"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"label"		""
		"apps"
		{
			"573090"		"5000000"
			"456"		"2000"
		}
	}
}
"#;

    #[test]
    fn finds_library_containing_app_id() {
        let paths = extract_library_paths_for_app(FIXTURE_VDF, STORMWORKS_APP_ID);
        assert_eq!(paths, vec!["D:\\\\SteamLibrary".to_string()]);
    }

    #[test]
    fn returns_empty_when_app_id_absent() {
        let paths = extract_library_paths_for_app(FIXTURE_VDF, "999999");
        assert!(paths.is_empty());
    }

    #[test]
    fn builds_expected_game_directory() {
        // `stormworks_path_from_library` is a thin delegation to
        // `platform::stormworks_path_from_library_for`; the per-platform branches
        // (macOS/Windows/Linux) are already exercised in `platform.rs`'s own tests, so
        // this test only needs to confirm the delegation itself, comparing `PathBuf`s
        // rather than OS-specific path-separator string literals (a literal-based
        // `ends_with` check here previously broke on Windows).
        let library = "/Users/test/Library/Application Support/Steam";
        let path = stormworks_path_from_library(library);
        let expected = crate::platform::stormworks_path_from_library_for(
            crate::platform::Platform::current(),
            library,
        );
        assert_eq!(path, expected);
    }
}

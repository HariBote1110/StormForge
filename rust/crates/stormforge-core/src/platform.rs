//! OS-dependent path resolution, centralised so every platform's behaviour is
//! unit-testable regardless of the host OS running the tests.
//!
//! Call sites elsewhere in the crate (`store.rs`, `rom.rs`, `steam.rs`) delegate to the
//! pure functions here rather than branching on `cfg!(target_os = ...)` themselves.

use std::path::{Path, PathBuf};

/// The OS whose path conventions we are resolving for. Explicit rather than `cfg!` at
/// each call site so every platform's behaviour stays unit-testable on any host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    /// The platform this binary was compiled for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// Base directories resolved from the environment. Injectable so tests can exercise
/// every platform without touching the real filesystem.
#[derive(Debug, Clone, Default)]
pub struct BaseDirs {
    pub home: Option<PathBuf>,
    /// Windows `%APPDATA%` (roaming).
    pub roaming_app_data: Option<PathBuf>,
    /// XDG config dir (Linux).
    pub config: Option<PathBuf>,
}

impl BaseDirs {
    /// Populate from the real environment via the `dirs` crate. On Windows,
    /// `dirs::config_dir()` resolves to `%APPDATA%` (roaming), which is what we want for
    /// `roaming_app_data`.
    pub fn from_env() -> Self {
        BaseDirs {
            home: dirs::home_dir(),
            roaming_app_data: dirs::config_dir(),
            config: dirs::config_dir(),
        }
    }
}

/// The path to the store.json file used by the *Electron* app, so the Rust native app
/// can read/write the same file and both versions stay in sync, matching Electron's
/// `app.getPath('userData')` convention for an app named `stormforge` on each OS.
pub fn electron_store_path_for(platform: Platform, dirs: &BaseDirs) -> Option<PathBuf> {
    match platform {
        Platform::MacOs => Some(
            dirs.home
                .as_ref()?
                .join("Library")
                .join("Application Support")
                .join("stormforge")
                .join("store.json"),
        ),
        Platform::Windows => Some(
            dirs.roaming_app_data
                .as_ref()?
                .join("stormforge")
                .join("store.json"),
        ),
        Platform::Linux => Some(dirs.config.as_ref()?.join("stormforge").join("store.json")),
    }
}

/// Resolve the `rom` directory for a given game directory on the given platform.
///
/// - If `game_directory`'s basename is already `rom`, it is returned unchanged.
/// - On macOS, the game directory is expected to be the `Stormworks.app` bundle, so the
///   rom lives at `<app>/Contents/Resources/rom`.
/// - On all other platforms, it is `<game_directory>/rom`.
pub fn rom_path_for(platform: Platform, game_directory: &Path) -> PathBuf {
    if game_directory.file_name().map(|n| n == "rom").unwrap_or(false) {
        return game_directory.to_path_buf();
    }

    match platform {
        Platform::MacOs => game_directory.join("Contents").join("Resources").join("rom"),
        Platform::Windows | Platform::Linux => game_directory.join("rom"),
    }
}

/// Given a Steam library path and the target platform, build the expected game
/// directory: `<library>/steamapps/common/Stormworks`, with `Stormworks.app` appended on
/// macOS (the game directory is expected to point at the `.app` bundle there).
pub fn stormworks_path_from_library_for(platform: Platform, library_path: &str) -> PathBuf {
    let common = Path::new(library_path).join("steamapps").join("common").join("Stormworks");
    match platform {
        Platform::MacOs => common.join("Stormworks.app"),
        Platform::Windows | Platform::Linux => common,
    }
}

/// Candidate Steam installation roots for the given platform, in priority order
/// (excluding any registry-derived value on Windows, which callers should prepend
/// separately via [`steam_root_from_registry`]).
pub fn steam_root_candidates_for(platform: Platform, dirs: &BaseDirs) -> Vec<PathBuf> {
    match platform {
        Platform::MacOs => dirs
            .home
            .as_ref()
            .map(|home| vec![home.join("Library").join("Application Support").join("Steam")])
            .unwrap_or_default(),
        Platform::Windows => vec![
            PathBuf::from("C:\\Program Files (x86)\\Steam"),
            PathBuf::from("C:\\Program Files\\Steam"),
        ],
        Platform::Linux => dirs
            .home
            .as_ref()
            .map(|home| vec![home.join(".steam").join("steam"), home.join(".local").join("share").join("Steam")])
            .unwrap_or_default(),
    }
}

/// Steam's install path from the Windows registry (`HKCU\Software\Valve\Steam`
/// `SteamPath`, falling back to `HKLM\SOFTWARE\WOW6432Node\Valve\Steam` `InstallPath`).
/// Always `None` off Windows.
#[cfg(windows)]
pub fn steam_root_from_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(steam_key) = hkcu.open_subkey("Software\\Valve\\Steam") {
        if let Ok(path) = steam_key.get_value::<String, _>("SteamPath") {
            return Some(PathBuf::from(path));
        }
    }

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(steam_key) = hklm.open_subkey("SOFTWARE\\WOW6432Node\\Valve\\Steam") {
        if let Ok(path) = steam_key.get_value::<String, _>("InstallPath") {
            return Some(PathBuf::from(path));
        }
    }

    None
}

/// Steam's install path from the Windows registry. Always `None` off Windows.
#[cfg(not(windows))]
pub fn steam_root_from_registry() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs_all() -> BaseDirs {
        BaseDirs {
            home: Some(PathBuf::from("/home/testuser")),
            roaming_app_data: Some(PathBuf::from("C:\\Users\\testuser\\AppData\\Roaming")),
            config: Some(PathBuf::from("/home/testuser/.config")),
        }
    }

    #[test]
    fn electron_store_path_for_macos() {
        let dirs = dirs_all();
        let expected = Path::new("/home/testuser")
            .join("Library")
            .join("Application Support")
            .join("stormforge")
            .join("store.json");
        assert_eq!(electron_store_path_for(Platform::MacOs, &dirs), Some(expected));
    }

    #[test]
    fn electron_store_path_for_windows() {
        let dirs = dirs_all();
        let expected = Path::new("C:\\Users\\testuser\\AppData\\Roaming")
            .join("stormforge")
            .join("store.json");
        assert_eq!(electron_store_path_for(Platform::Windows, &dirs), Some(expected));
    }

    #[test]
    fn electron_store_path_for_linux() {
        let dirs = dirs_all();
        let expected = Path::new("/home/testuser/.config").join("stormforge").join("store.json");
        assert_eq!(electron_store_path_for(Platform::Linux, &dirs), Some(expected));
    }

    #[test]
    fn electron_store_path_for_macos_none_when_home_missing() {
        let dirs = BaseDirs::default();
        assert_eq!(electron_store_path_for(Platform::MacOs, &dirs), None);
    }

    #[test]
    fn electron_store_path_for_windows_none_when_roaming_missing() {
        let dirs = BaseDirs::default();
        assert_eq!(electron_store_path_for(Platform::Windows, &dirs), None);
    }

    #[test]
    fn electron_store_path_for_linux_none_when_config_missing() {
        let dirs = BaseDirs::default();
        assert_eq!(electron_store_path_for(Platform::Linux, &dirs), None);
    }

    #[test]
    fn rom_path_for_macos_uses_app_bundle_layout() {
        let path = Path::new("/Applications/Stormworks.app");
        let expected = path.join("Contents").join("Resources").join("rom");
        assert_eq!(rom_path_for(Platform::MacOs, path), expected);
    }

    #[test]
    fn rom_path_for_windows_uses_flat_layout() {
        let path = Path::new("C:\\Games\\Stormworks");
        let expected = path.join("rom");
        assert_eq!(rom_path_for(Platform::Windows, path), expected);
    }

    #[test]
    fn rom_path_for_linux_uses_flat_layout() {
        let path = Path::new("/games/Stormworks");
        let expected = path.join("rom");
        assert_eq!(rom_path_for(Platform::Linux, path), expected);
    }

    #[test]
    fn rom_path_for_returns_unchanged_when_already_rom() {
        let path = Path::new("/some/game/rom");
        assert_eq!(rom_path_for(Platform::MacOs, path), path);
        assert_eq!(rom_path_for(Platform::Windows, path), path);
        assert_eq!(rom_path_for(Platform::Linux, path), path);
    }

    #[test]
    fn stormworks_path_from_library_for_macos_appends_app_bundle() {
        let path = stormworks_path_from_library_for(Platform::MacOs, "/Users/test/Library/Application Support/Steam");
        let expected = Path::new("/Users/test/Library/Application Support/Steam")
            .join("steamapps")
            .join("common")
            .join("Stormworks")
            .join("Stormworks.app");
        assert_eq!(path, expected);
    }

    #[test]
    fn stormworks_path_from_library_for_windows_has_no_app_bundle() {
        let path = stormworks_path_from_library_for(Platform::Windows, "C:\\Program Files (x86)\\Steam");
        let expected = Path::new("C:\\Program Files (x86)\\Steam")
            .join("steamapps")
            .join("common")
            .join("Stormworks");
        assert_eq!(path, expected);
    }

    #[test]
    fn stormworks_path_from_library_for_linux_has_no_app_bundle() {
        let path = stormworks_path_from_library_for(Platform::Linux, "/home/testuser/.steam/steam");
        let expected = Path::new("/home/testuser/.steam/steam")
            .join("steamapps")
            .join("common")
            .join("Stormworks");
        assert_eq!(path, expected);
    }

    #[test]
    fn steam_root_candidates_for_macos() {
        let dirs = dirs_all();
        let expected = vec![Path::new("/home/testuser")
            .join("Library")
            .join("Application Support")
            .join("Steam")];
        assert_eq!(steam_root_candidates_for(Platform::MacOs, &dirs), expected);
    }

    #[test]
    fn steam_root_candidates_for_windows() {
        let dirs = dirs_all();
        let expected = vec![
            PathBuf::from("C:\\Program Files (x86)\\Steam"),
            PathBuf::from("C:\\Program Files\\Steam"),
        ];
        assert_eq!(steam_root_candidates_for(Platform::Windows, &dirs), expected);
    }

    #[test]
    fn steam_root_candidates_for_linux() {
        let dirs = dirs_all();
        let expected = vec![
            Path::new("/home/testuser").join(".steam").join("steam"),
            Path::new("/home/testuser").join(".local").join("share").join("Steam"),
        ];
        assert_eq!(steam_root_candidates_for(Platform::Linux, &dirs), expected);
    }

    #[test]
    fn steam_root_candidates_for_macos_empty_when_home_missing() {
        let dirs = BaseDirs::default();
        assert_eq!(steam_root_candidates_for(Platform::MacOs, &dirs), Vec::<PathBuf>::new());
    }
}

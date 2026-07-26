//! Resolves the game's `rom` directory from a configured game directory.
//!
//! Ported from `getRomPath()` in `src/main/modService.js`. The OS-dependent branching
//! lives in [`crate::platform`] so it can be tested against every platform regardless
//! of the host OS.

use std::path::{Path, PathBuf};

/// Resolve the `rom` directory for a given game directory.
///
/// - If `game_directory`'s basename is already `rom`, it is returned unchanged (guards
///   against being handed an already-resolved path, matching the JS implementation).
/// - On macOS, the game directory is expected to be the `Stormworks.app` bundle, so the
///   rom lives at `<app>/Contents/Resources/rom`.
/// - On all other platforms, it is `<game_directory>/rom`.
pub fn get_rom_path(game_directory: &Path) -> PathBuf {
    crate::platform::rom_path_for(crate::platform::Platform::current(), game_directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_unchanged_when_already_rom() {
        let path = Path::new("/some/game/rom");
        assert_eq!(get_rom_path(path), path);
    }
}

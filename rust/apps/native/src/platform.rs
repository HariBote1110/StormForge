// OS-dependent bits: launching the game via the Steam protocol, and native confirm dialogs.

use stormforge_core::steam::STORMWORKS_APP_ID;

/// Open the game via the Steam protocol, like the Electron `launch-game` handler.
pub fn launch_game() -> Result<(), String> {
    open_url(&format!("steam://run/{STORMWORKS_APP_ID}"))
}

/// Ask Steam to verify the installed game files (Properties > Installed Files).
pub fn validate_game_files() -> Result<(), String> {
    open_url(&format!("steam://validate/{STORMWORKS_APP_ID}"))
}

/// Hand a URL to the OS, which routes `steam://` links to the Steam client.
fn open_url(url: &str) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg(url);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn confirm(title: &str, message: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(message)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

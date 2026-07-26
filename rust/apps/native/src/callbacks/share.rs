use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::share::{generate_share_string, import_share_as_playlist, ImportError, ShareMod, SharePlaylist};
use stormforge_core::store::{read_store, write_store};

use crate::model::refresh;
use crate::MainWindow;

pub fn register(window: &MainWindow, store_path: &Path) {
    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_export_share(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let store = read_store(&store_path);
            let playlist = SharePlaylist {
                mods: store
                    .mods
                    .iter()
                    .filter(|m| m.active)
                    .map(|m| ShareMod { name: m.name.clone(), version: m.version.clone() })
                    .collect(),
            };
            match generate_share_string(&playlist) {
                Ok(s) => window.set_share_text(s.into()),
                Err(err) => window.set_status_text(format!("Failed: {err}").into()),
            }
        });
    }

    {
        let window_weak = window.as_weak();
        window.on_copy_share(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let text = window.get_share_text().to_string();
            match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
                Ok(()) => window.set_status_text("Copied to clipboard.".into()),
                Err(err) => window.set_status_text(format!("Clipboard error: {err}").into()),
            }
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_import_share(move |text| {
            let Some(window) = window_weak.upgrade() else { return };
            let mut store = read_store(&store_path);
            let playlist_name = format!("Imported-{}", chrono::Local::now().format("%Y-%m-%d"));
            match import_share_as_playlist(&mut store, text.trim(), &playlist_name) {
                Ok(states) => {
                    // Reflect the imported states as pending checkbox changes (the user
                    // still clicks Apply), mirroring the Electron import flow.
                    for mod_entry in &mut store.mods {
                        mod_entry.active = states.get(&mod_entry.name).copied().unwrap_or(false);
                    }
                    let _ = write_store(&store_path, &store);
                    window.set_import_text("".into());
                    window.set_pending(true);
                    window.set_status_text(format!("Playlist '{playlist_name}' created.").into());
                }
                Err(ImportError::MissingMods(missing)) => {
                    window.set_status_text(format!("Missing mods: {}", missing.join(", ")).into());
                }
                Err(err) => window.set_status_text(format!("Failed: {err}").into()),
            }
            refresh(&window, &store_path);
        });
    }
}

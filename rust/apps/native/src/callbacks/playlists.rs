use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::playlists::{active_states, delete_playlist, load_playlist, overwrite_playlist, rename_playlist, save_playlist};
use stormforge_core::store::{read_store, write_store};

use crate::jobs::apply_job;
use crate::model::refresh;
use crate::platform::confirm;
use crate::worker::run_worker;
use crate::MainWindow;

use super::mutate_store;

pub fn register(window: &MainWindow, store_path: &Path) {
    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_save_playlist(move |name| {
            let Some(window) = window_weak.upgrade() else { return };
            mutate_store(&window, &store_path, |store| {
                let states = active_states(store);
                save_playlist(store, &name, states).map_err(|e| e.to_string())?;
                Ok(format!("Playlist '{name}' saved."))
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_load_playlist(move |name| {
            let Some(window) = window_weak.upgrade() else { return };
            let mut store = read_store(&store_path);
            match load_playlist(&mut store, &name) {
                Ok(()) => {
                    let _ = write_store(&store_path, &store);
                    refresh(&window, &store_path);
                    // Loading a playlist immediately applies it, like the Electron app.
                    let job_store_path = store_path.clone();
                    run_worker(&window, store_path.clone(), "Applying playlist...", true, move || {
                        apply_job(&job_store_path)
                    });
                }
                Err(err) => window.set_status_text(format!("Failed: {err}").into()),
            }
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_overwrite_playlist(move |name| {
            let Some(window) = window_weak.upgrade() else { return };
            if !confirm("Overwrite Playlist", &format!("Overwrite '{name}' with the current mod states?")) {
                return;
            }
            mutate_store(&window, &store_path, |store| {
                let states = active_states(store);
                overwrite_playlist(store, &name, states).map_err(|e| e.to_string())?;
                Ok(format!("Playlist '{name}' overwritten."))
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_rename_playlist(move |old_name, new_name| {
            let Some(window) = window_weak.upgrade() else { return };
            mutate_store(&window, &store_path, |store| {
                rename_playlist(store, &old_name, &new_name).map_err(|e| e.to_string())?;
                Ok(format!("Renamed '{old_name}' to '{new_name}'."))
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_delete_playlist(move |name| {
            let Some(window) = window_weak.upgrade() else { return };
            if !confirm("Delete Playlist", &format!("Really delete '{name}'? This cannot be undone.")) {
                return;
            }
            mutate_store(&window, &store_path, |store| {
                delete_playlist(store, &name).map_err(|e| e.to_string())?;
                Ok(format!("Playlist '{name}' deleted."))
            });
        });
    }
}

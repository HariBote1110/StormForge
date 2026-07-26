use std::path::Path;

use slint::ComponentHandle;

use stormforge_core::mods::delete_mod;
use stormforge_core::store::{read_store, write_store};

use crate::jobs::{add_mod_file, apply_job};
use crate::model::refresh;
use crate::platform::confirm;
use crate::worker::run_worker;
use crate::MainWindow;

use super::mutate_store;

pub fn register(window: &MainWindow, store_path: &Path) {
    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_toggle_mod(move |index, active| {
            let mut store = read_store(&store_path);
            if let Some(m) = store.mods.get_mut(index as usize) {
                m.active = active;
            }
            let _ = write_store(&store_path, &store);
            if let Some(window) = window_weak.upgrade() {
                window.set_pending(true);
                refresh(&window, &store_path);
            }
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_delete_mod(move |index| {
            let Some(window) = window_weak.upgrade() else { return };
            let store = read_store(&store_path);
            let Some(mod_entry) = store.mods.get(index as usize) else { return };
            let name = mod_entry.name.clone();

            if !confirm("Delete Mod", &format!("Really delete '{name}'? This cannot be undone.")) {
                return;
            }
            mutate_store(&window, &store_path, |store| {
                delete_mod(store, &name).map_err(|e| e.to_string())?;
                Ok(format!("Deleted mod '{name}'."))
            });
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_add_mod(move || {
            let Some(path) =
                rfd::FileDialog::new().add_filter("StormForge Package", &["slp", "zip"]).pick_file()
            else {
                return;
            };
            let Some(window) = window_weak.upgrade() else { return };

            match add_mod_file(&store_path, &path) {
                Ok(msg) => window.set_status_text(msg.into()),
                Err(err) => window.set_status_text(format!("Failed to add mod: {err}").into()),
            }
            refresh(&window, &store_path);
        });
    }

    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.on_apply_changes(move || {
            let Some(window) = window_weak.upgrade() else { return };
            let job_store_path = store_path.clone();
            run_worker(&window, store_path.clone(), "Applying changes...", true, move || apply_job(&job_store_path));
        });
    }
}

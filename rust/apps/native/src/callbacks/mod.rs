// Registers every Slint callback on the window. Split into one submodule per feature
// area to keep each file focused; `register_all` is the single entry point main.rs calls.

mod mods;
mod playlists;
mod settings;
mod share;
mod window;

use std::path::Path;

use stormforge_core::store::{read_store, write_store, Store};

use crate::model::refresh;
use crate::MainWindow;

/// Apply a mutation to the store on disk, then report the outcome and refresh the
/// list models. The shared shape of nearly every synchronous callback: read the store,
/// run `operation`, write it back only on success, show the resulting message (or the
/// error), and refresh. `operation` returns the status-line message on success.
fn mutate_store(window: &MainWindow, store_path: &Path, operation: impl FnOnce(&mut Store) -> Result<String, String>) {
    let mut store = read_store(store_path);
    match operation(&mut store) {
        Ok(msg) => {
            let _ = write_store(store_path, &store);
            window.set_status_text(msg.into());
        }
        Err(err) => window.set_status_text(format!("Failed: {err}").into()),
    }
    refresh(window, store_path);
}

pub fn register_all(window: &MainWindow, store_path: &Path) {
    mods::register(window, store_path);
    playlists::register(window, store_path);
    share::register(window, store_path);
    settings::register(window, store_path);
    window::register(window, store_path);
}

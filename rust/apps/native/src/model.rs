// Slint list-model conversions: turn the on-disk `Store` into the models the UI binds to.

use slint::{ModelRc, SharedString, VecModel};

use stormforge_core::store::{read_store, Store};

use crate::{MainWindow, ModItem, PlaylistItem};

pub fn mods_to_model(store: &Store) -> ModelRc<ModItem> {
    let items: Vec<ModItem> = store
        .mods
        .iter()
        .map(|m| ModItem {
            name: SharedString::from(m.name.clone()),
            author: SharedString::from(m.author.clone()),
            version: SharedString::from(m.version.clone()),
            active: m.active,
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

pub fn playlists_to_model(store: &Store) -> ModelRc<PlaylistItem> {
    let items: Vec<PlaylistItem> = store
        .playlists
        .keys()
        .map(|name| PlaylistItem {
            name: SharedString::from(name.clone()),
            loaded: store.selected_playlist.as_deref() == Some(name.as_str()),
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

/// Refresh both list models from the store on disk.
pub fn refresh(window: &MainWindow, store_path: &std::path::Path) {
    let store = read_store(store_path);
    window.set_mods(mods_to_model(&store));
    window.set_playlists(playlists_to_model(&store));
}

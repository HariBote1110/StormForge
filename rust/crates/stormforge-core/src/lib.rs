//! Core, UI-agnostic logic for StormForge: persisted store handling, ROM path
//! resolution, mod installation/rebuilding, share-string encoding, Metadata.xml parsing
//! and Steam library detection. Ported from the Electron app's `src/main/*.js` files so
//! it can be shared by multiple native frontends (Slint now, Tauri later).

pub mod apply;
pub mod backup_info;
pub mod contamination;
pub mod fsops;
pub mod manifest;
pub mod metadata;
pub mod mods;
pub mod platform;
pub mod playlists;
pub mod rom;
pub mod share;
pub mod steam;
pub mod steam_log;
pub mod store;

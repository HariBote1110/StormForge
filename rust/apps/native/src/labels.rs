// i18n label flush-through: pushes every translated string into the window.

use crate::i18n::I18n;
use crate::MainWindow;

/// Push all translated labels into the window.
pub fn apply_language(window: &MainWindow, tr: &I18n) {
    window.set_language_index(if tr.lang() == "ja" { 1 } else { 0 });
    window.set_l_mods(tr.t("INSTALLED_MODS").into());
    window.set_l_add_mod(tr.t("ADD_MOD").into());
    window.set_l_apply(tr.t("APPLY_CHANGES").into());
    window.set_l_delete(tr.t("DELETE_PLAYLIST").into()); // plain "Delete" in both locales
    window.set_l_playlists(tr.t("PLAYLISTS").into());
    window.set_l_save_as(tr.t("SAVE_AS_NEW_PLAYLIST").into());
    window.set_l_new_playlist_name(tr.t("NEW_PLAYLIST_NAME").into());
    window.set_l_load(tr.t("LOAD_PLAYLIST").into());
    window.set_l_overwrite(tr.t("OVERWRITE_PLAYLIST").into());
    window.set_l_rename(tr.t("RENAME_PLAYLIST").into());
    window.set_l_loaded(tr.t("LOADED_BADGE").into());
    window.set_l_share(tr.t("SHARE_CONFIG").into());
    window.set_l_export(tr.t("EXPORT").into());
    window.set_l_import(tr.t("IMPORT").into());
    window.set_l_copy(tr.t("COPY").into());
    window.set_l_paste_here(tr.t("PASTE_CONFIG_HERE").into());
    window.set_l_settings(tr.t("SETTINGS").into());
    window.set_l_language(tr.t("LANGUAGE").into());
    window.set_l_auto_detect(tr.t("AUTO_DETECT").into());
    window.set_l_update_backup(tr.t("UPDATE_VANILLA_ROM").into());
    window.set_l_repair(tr.t("REPAIR_FULL_REBUILD").into());
    window.set_l_validate_game_files(tr.t("VALIDATE_GAME_FILES").into());
    window.set_l_launch_game(tr.t("LAUNCH_GAME").into());
    window.set_l_drop_here(tr.t("DROP_HERE").into());
    window.set_l_controls(tr.t("CONTROLS").into());
    window.set_l_changes_pending(tr.t("CHANGES_PENDING").into());
    window.set_l_close(tr.t("CLOSE").into());
    window.set_l_cancel(tr.t("CANCEL").into());
    window.set_l_share_desc(tr.t("SHARE_CONFIG_DESC").into());
    window.set_l_import_desc(tr.t("IMPORT_CONFIG_DESC").into());
    window.set_l_settings_menu(tr.t("SETTINGS_MENU").into());
}

// Minimal i18n: the Electron app's locale files are embedded at compile time and
// looked up by key, with English as the fallback and the key itself as a last resort.
// A handful of labels that only exist in the Rust app are provided as extras.

use std::collections::HashMap;
use std::path::Path;

use stormforge_core::store::read_store;

// Reuses the Electron app's locale files so wording stays identical between versions.
const EN_JSON: &str = include_str!("../../../../locales/en.json");
const JA_JSON: &str = include_str!("../../../../locales/ja.json");

pub struct I18n {
    lang: String,
    map: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

fn parse(json: &str) -> HashMap<String, String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Labels the Rust app needs that have no key in the Electron locale files.
fn extras(lang: &str) -> HashMap<String, String> {
    let pairs: &[(&str, &str)] = if lang == "ja" {
        &[
            ("LOADED_BADGE", "適用中"),
            ("EXPORT", "エクスポート"),
            ("COPY", "コピー"),
            ("REPAIR_FULL_REBUILD", "修復（フル再構築）"),
            ("DROP_HERE", ".slp / .zip をここにドロップして MOD を追加"),
            ("VERIFY_BEFORE_BACKUP_TITLE", "バニラROMバックアップの更新"),
            (
                "VERIFY_BEFORE_BACKUP_MESSAGE",
                "バックアップの前に Steam で整合性確認をしますか？（推奨）\n\nStormForge が mods フォルダにあるすべての MOD のファイルをゲームから取り除き、Steam がバニラのファイルを復元します。その後バックアップを取り、有効な MOD を適用し直します。先にゲームを終了してください。",
            ),
            (
                "STARTUP_CONTAMINATION",
                "警告：バニラROMバックアップに MOD のファイルが含まれています：{0}。これらの MOD を無効にしても削除されません。「{1}」を使い、Steam での整合性確認を選んでください。",
            ),
            (
                "STARTUP_STALE_BUILD",
                "バニラROMバックアップの取得後に Stormworks が更新されています（ビルド {0} → {1}）。「{2}」を使い、Steam での整合性確認を選んでください。",
            ),
            ("BACKUP_BUSY_VERIFY", "Steam でゲームファイルの整合性を確認しています…"),
            ("BACKUP_BUSY_PLAIN", "バニラROMをバックアップ中..."),
            ("BACKUP_UPDATED", "バニラROMのバックアップを更新しました。"),
            (
                "BACKUP_REFUSED",
                "バックアップを中止しました：ROM に MOD のファイルが残っています：{0}。すべての MOD を無効にして「{1}」を実行するか、「{2}」を使い、Steam での整合性確認を選んでください。",
            ),
            (
                "AUTO_DETECT_BACKUP_SKIPPED",
                "{0}（バックアップを省略：ROM に MOD のファイルが含まれています：{1}）",
            ),
            ("VERIFY_ROM_NOT_FOUND", "ROM ディレクトリが見つかりません：{0}"),
            (
                "VERIFY_NO_CONTENT_LOG",
                "Steam のコンテンツログが見つからないため、確認の進行を追跡できません。Steam でゲームファイルを手動で確認してから、「いいえ」を選んで直接バックアップしてください。",
            ),
            (
                "VERIFY_NOT_STARTED",
                "Steam がゲームファイルの確認を開始しませんでした。Steam が起動していて、ゲームが終了していることを確認してから、もう一度お試しください。",
            ),
            ("VERIFY_TIMED_OUT", "Steam がゲームファイルの確認を終えるまでに、待機時間を超過しました。"),
            ("VERIFY_STEAM_RESULT", "ゲームファイルの確認中に Steam が「{0}」を報告しました。"),
            ("VERIFY_ROM_NOT_VANILLA", "確認後も ROM に MOD のファイルが残っています：{0}。"),
            ("VERIFY_DONE", "完了"),
            ("FAILED_PREFIX", "失敗しました：{0}"),
            ("VERIFY_SUCCESS", "ゲームファイルを確認（{0}）し、バニラROMをバックアップして MOD を再適用しました。{1}"),
            (
                "MODS_REMOVED_HINT",
                "確認のため MOD をゲームから取り除きました。「{0}」を使って MOD を再適用してください。",
            ),
        ]
    } else {
        &[
            ("LOADED_BADGE", "Loaded"),
            ("EXPORT", "Export"),
            ("COPY", "Copy"),
            ("REPAIR_FULL_REBUILD", "Repair (full rebuild)"),
            ("DROP_HERE", "Drop .slp / .zip files here to add mods"),
            ("VERIFY_BEFORE_BACKUP_TITLE", "Update Vanilla ROM Backup"),
            (
                "VERIFY_BEFORE_BACKUP_MESSAGE",
                "Verify the game files in Steam before taking the backup? (Recommended)\n\nStormForge removes the files of every mod in its mods folder from the game, has Steam restore the vanilla files, backs up the result and re-applies your active mods. Close the game first.",
            ),
            (
                "STARTUP_CONTAMINATION",
                "Warning: the vanilla ROM backup contains files from mods: {0}. Disabling those mods will not remove them. Use \"{1}\" and choose to verify in Steam.",
            ),
            (
                "STARTUP_STALE_BUILD",
                "Stormworks was updated since the vanilla backup was taken (build {0} -> {1}). Use \"{2}\" and choose to verify in Steam.",
            ),
            ("BACKUP_BUSY_VERIFY", "Verifying game files in Steam..."),
            ("BACKUP_BUSY_PLAIN", "Backing up vanilla ROM..."),
            ("BACKUP_UPDATED", "Vanilla ROM backup updated."),
            (
                "BACKUP_REFUSED",
                "Backup refused: the ROM still contains files from mods: {0}. Deactivate all mods and {1}, or use \"{2}\" and choose to verify in Steam.",
            ),
            ("AUTO_DETECT_BACKUP_SKIPPED", "{0} (backup skipped: the ROM contains files from mods: {1})"),
            ("VERIFY_ROM_NOT_FOUND", "ROM directory not found: {0}"),
            (
                "VERIFY_NO_CONTENT_LOG",
                "Could not find Steam's content log; cannot follow the verification. Verify the game files in Steam manually, then choose \"No\" to back up directly.",
            ),
            (
                "VERIFY_NOT_STARTED",
                "Steam did not start verifying the game files. Make sure Steam is running and the game is closed, then try again.",
            ),
            ("VERIFY_TIMED_OUT", "Timed out waiting for Steam to finish verifying the game files."),
            ("VERIFY_STEAM_RESULT", "Steam reported \"{0}\" while verifying the game files."),
            ("VERIFY_ROM_NOT_VANILLA", "The ROM still contains files from mods after verification: {0}."),
            ("VERIFY_DONE", "done"),
            ("FAILED_PREFIX", "Failed: {0}"),
            ("VERIFY_SUCCESS", "Verified ({0}), backed up the vanilla ROM, and re-applied mods. {1}"),
            (
                "MODS_REMOVED_HINT",
                "Your mods were removed from the game for the verification — use \"{0}\" to re-apply them.",
            ),
        ]
    };
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

impl I18n {
    pub fn new(lang: &str) -> Self {
        let lang = if lang == "ja" { "ja" } else { "en" };
        let source = if lang == "ja" { JA_JSON } else { EN_JSON };
        let mut map = parse(source);
        map.extend(extras(lang));
        let mut fallback = parse(EN_JSON);
        fallback.extend(extras("en"));
        Self { lang: lang.to_string(), map, fallback }
    }

    /// The translations for the language saved in the store at `store_path`.
    pub fn for_store(store_path: &Path) -> Self {
        let store = read_store(store_path);
        Self::new(store.settings.language.as_deref().unwrap_or("en"))
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn t(&self, key: &str) -> String {
        self.map
            .get(key)
            .or_else(|| self.fallback.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Look up `key` and substitute `{0}`, `{1}`, ... with `args`. A placeholder without a
    /// matching argument is left as it is.
    pub fn f(&self, key: &str, args: &[&str]) -> String {
        let template = self.t(key);
        let mut out = String::with_capacity(template.len());
        let mut rest = template.as_str();
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let parsed = after.find('}').and_then(|close| {
                let index: usize = after[..close].parse().ok()?;
                args.get(index).map(|arg| (close, *arg))
            });
            match parsed {
                Some((close, arg)) => {
                    out.push_str(arg);
                    rest = &after[close + 1..];
                }
                None => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_template(template: &str) -> I18n {
        let mut map = HashMap::new();
        map.insert("K".to_string(), template.to_string());
        I18n { lang: "en".to_string(), map, fallback: HashMap::new() }
    }

    #[test]
    fn f_substitutes_arguments_by_index() {
        assert_eq!(with_template("{1} before {0}").f("K", &["a", "b"]), "b before a");
    }

    #[test]
    fn f_replaces_every_occurrence_of_a_placeholder() {
        assert_eq!(with_template("{0}-{0}").f("K", &["x"]), "x-x");
    }

    #[test]
    fn f_leaves_a_placeholder_without_argument_as_is() {
        assert_eq!(with_template("{0} {2}").f("K", &["x"]), "x {2}");
    }

    #[test]
    fn f_does_not_substitute_inside_an_argument() {
        assert_eq!(with_template("{0}|{1}").f("K", &["{1}", "y"]), "{1}|y");
    }

    #[test]
    fn f_returns_the_key_when_missing() {
        assert_eq!(with_template("x").f("MISSING", &["a"]), "MISSING");
    }
}

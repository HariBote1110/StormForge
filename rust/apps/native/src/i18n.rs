// Minimal i18n: the Electron app's locale files are embedded at compile time and
// looked up by key, with English as the fallback and the key itself as a last resort.
// A handful of labels that only exist in the Rust app are provided as extras.

use std::collections::HashMap;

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

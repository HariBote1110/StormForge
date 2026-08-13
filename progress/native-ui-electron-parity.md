# RustネイティブUIをElectron版の見た目に揃える

## 決定
- `rust/apps/native/ui/theme.slint` に One Dark パレット（`global Palette`）とカスタムコンポーネント（`AppButton` / `IconButton` / `Card` / `AppLineEdit` / `AppCheckBox` / `Badge`）を新設し、std-widgets の素の Button/CheckBox/GroupBox/LineEdit を置き換えた。色値は `style.css` の CSS変数をそのまま踏襲。
- レイアウトを Electron 版と同じ「左サイドバー固定400px（MODリスト） + 右メインエリア（タイトルバー + カード群）」構成に全面書き換え。MODリストの各行・プレイリスト各行はカード風の角丸矩形にした。
- モーダル（設定・共有/エクスポート・インポート）は Slint にネイティブなモーダルが無いため、`if <bool>: Rectangle` の全画面オーバーレイ + 中央寄せのコンテンツボックスで実装。既存の `drop-hint` オーバーレイと同じパターン。背景クリックで閉じる `TouchArea` を重ねている。
- ステータス表示は「単一行のテキスト」から「トースト通知」に変更したが、Rust側の呼び出し規約（`window.set_status_text(...)`）は一切変更していない。Slint側で `changed status-text => { ... }` と `Timer`（3.5秒後に自動非表示）を使い、既存の `status-text` プロパティの変化をトーストの表示トリガーとして流用した。これにより callbacks/*.rs や worker.rs の呼び出し箇所を1行も触らずに済んだ（意図的なスコープ最小化）。
- `busy` 中は全画面の半透明オーバーレイ（Electron の `#loading-overlay` 相当）でステータス文言を表示するようにした。
- バージョン表示用に `in property <string> app-version` を追加し、`main.rs` で `env!("CARGO_PKG_VERSION")` をセット。
- 新規ラベル（`l-controls` / `l-changes-pending` / `l-close` / `l-cancel` / `l-share-desc` / `l-import-desc` / `l-settings-menu`）は Electron 版の `locales/en.json` / `locales/ja.json` の既存キー（CONTROLS, CHANGES_PENDING, CLOSE, CANCEL, SHARE_CONFIG_DESC, IMPORT_CONFIG_DESC, SETTINGS_MENU）をそのまま `labels.rs` の `apply_language` で流し込む形にし、ロケールファイル自体は変更していない。

## 代替案として検討したが採らなかったもの
- トーストを `in property <string> toast-text> + `in property <bool> toast-visible>` としてRust側から明示制御する案（仕様書の提案どおり）は、全callbackファイルの `set_status_text` 呼び出しをすべて `set_toast_text` 系に置き換える必要があり、Rust側の変更範囲が大きくなるため採用しなかった。既存の `status-text` プロパティをそのままトースト表示のトリガーにする方式で同じUXを実現できると判断した。
- Slintの `ListView` は右メインエリアのカード群スクロールには使えなかった（"A ListView can just have a single 'for' as children" エラー）。std-widgets の `ScrollView` に差し替えた。MODリストは単一の `for` のみなので `ListView` のまま維持。

## Slintのスタイリング上の制約（ハマりどころ）
- `border-width` は4値ショートハンド（CSSの `border-width: top right bottom left` 相当）をサポートしない。単一値のみ。片側だけ罫線を引きたい場合は、その辺に細い `Rectangle` を重ねる方式にした（`Card` タイトル下線、モーダルタイトル下線、サイドバー右端の縦線など）。
- `ListView` の子要素は単一の `for` ループでなければならず、複数の `Card` を並べて1つの `ListView` でスクロールさせることはできない。`ScrollView` を使うと任意の子要素を1つラップしてスクロール可能になる。
- カスタムコンポーネント内で `@children` を使うと、コンポーネント使用側で書いた子要素（`Card { ... }` の中身）をそのままレイアウトに差し込める。`Card` はこれで実装している。

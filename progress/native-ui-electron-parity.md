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

## 追記: プレイリスト行の重なり修正（初回リリース後のフィードバック対応）

### 症状
- プレイリスト行で要素同士が重なって見える。
- サイドバー見出し「Installed Mods」など、見出し類のスタイルがバラバラで統一感がない。

### 根本原因
1. **行の高さ**: `for item in root.playlists: Rectangle { height: prow.preferred-height + 16px; ... }` としていたが、行の中身は Text 1個 + 条件付き Badge + フルテキストの `AppButton` を4つ（Load / Overwrite / Rename / Delete）という、幅も高さもロケール依存で伸び縮みする要素の集合だった。特に日本語ロケールでは「上書き」「名前変更」など CJK 文字列でボタン内の `label.preferred-width` が英語より大きく伸び、カード幅（既定1080px幅・サイドバー400px差し引き後で約600px）に対してボタン4個+バッジ+スペーシングの合計幅が窮屈になり、行の折り返し・再配置がずれて隣接行や同一行内の要素が視覚的に重なって見える状態になっていた。加えて高さも `preferred-height` という「中身依存の推定値」に頼っており、フォントメトリクスの差で行間の見積もりが実際のレンダリング結果とずれる余地があった。
2. **見出しのフォントサイズ不統一**: `MainWindow` に `default-font-size` を設定していなかったため、明示的に `font-size` を指定していない `Text`（本文相当のテキスト）は Slint のデフォルトサイズ（見出し18px/本文14px/dim12pxといった意図した書式とは無関係な既定値）にフォールバックしていた。これが「見出しやテキストのスタイルがバラバラ」に見えた直接の原因。

### 対応
1. プレイリスト行のアクションボタンを、Electron版が実際にレンダリングしている方式（`src/renderer/ui.js` の `refreshPlaylistUI` — `.playlist-action-btn` という 28×28px の固定サイズ・アイコン限定ボタン、▶ / 💾 / ✎ / 🗑）に合わせて `theme.slint` に `IconActionButton` を新設し、置き換えた。これによりボタン4個の合計幅がロケールに関係なく一定（固定28px×4+スペーシング）になり、カード幅を超えて重なる余地がなくなった。
2. 行の高さも `preferred-height` からの推定をやめ、`height: 48px` の固定値にした（28pxボタン + 上下パディング10px×2 を根拠にした固定値）。中身のフォントメトリクスに一切依存しないため、ロケールやフォントが変わっても行が重ならないことを保証できる。
3. `MainWindow` に `default-font-size: 14px;` を追加し、style.css の `body { font-size: 14px }` に相当する基準値をSlint側にも導入。見出し（18px/700）・dimテキスト（12px）・バッジ（11px）は既存どおり明示指定のまま、それ以外の無指定テキストがすべて本文14pxに揃うようにした。
4. `theme.slint` に `SectionTitle`（下線付きh2相当・オプションの `trailing-text` でサイドバーの「Changes pending」表示に対応）を新設し、サイドバー見出し・`Card` タイトル・3つのモーダルタイトルをすべてこれ一本に統一した。以前は同じ見た目を複数箇所で手書きコピーしており、フォントウェイトやパディングの端数がずれる余地があった。

### ハマりどころ（追加）
- Slintの `preferred-height`/`preferred-width` を親コンテナの高さ・幅計算に使う設計は、中身がロケール非依存の固定サイズ要素（アイコンのみのボタンなど）のときは安全だが、可変長テキストを含む要素（多言語ラベル付きボタン）を並べた行の高さ・幅の根拠にすると、翻訳文字列の長さ次第でレイアウトが破綻しやすい。行に複数のアクションが並ぶ場合は、最初から固定サイズのアイコンボタンにするか、行自体を明示的な固定高さにするほうが安全。
- `default-font-size` を `Window` ルートに設定していないと、明示的に `font-size` を書いていない `Text` は「意図された本文サイズ」ではなく Slint 自体のデフォルトにフォールバックする。カスタムテーマを組む際は最初に `default-font-size` を決めておくべきだった。

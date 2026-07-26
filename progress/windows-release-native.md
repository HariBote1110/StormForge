# Rustネイティブ版（StormForge Native）のWindows配布

## Decision

- インストーラ形式は **NSIS** を採用した。`rust/scripts/installer.nsi` として実装し、`rust/scripts/bundle-windows.ps1`（PowerShell、`bundle-macos.sh` と対になる構成）から `makensis` を呼び出してビルドする。
- インストールは **per-user（`RequestExecutionLevel user`）** とし、既定の展開先は `$LOCALAPPDATA\Programs\StormForge Native` とした。管理者権限（UAC昇格）を要求しない。
- アンインストール時も `%APPDATA%\stormforge` および `%APPDATA%\StormForge` の**ユーザーデータは削除しない**。
- 配布物は署名なし（ad-hocですらない、Windows用のコード署名証明書は現状未取得）のまま公開する。SmartScreenの警告は避けられないため、README にmacOSのGatekeeper注記と同じトーンで手順（「詳細情報」→「実行」）を追記した。
- CIは新規ワークフロー `.github/workflows/rust-release.yml` を追加し、既存の `release.yml`（Electron版専用）には手を触れていない。`test` → `build-windows` / `build-macos` の3ジョブ構成。

## Alternatives considered

- **MSI（WiX等）**: Windows標準のインストーラ形式だが、XMLベースの定義が煩雑で、GUIDやアップグレードコードの管理コストが高い。個人開発規模のツールには過剰と判断。
- **cargo-wix**: Rustエコシステムに馴染むが、内部的にはWiXを使うため上記の複雑さがそのまま残る。カスタムページ（デスクトップショートカットのオプション化）を作り込む際の自由度もNSISのnsDialogsに劣る。
- **管理者権限インストール（`RequestExecutionLevel admin`、`Program Files` 配下）**: 「プログラムと機能」への正式な登録という観点ではより一般的だが、UAC昇格プロンプトが追加で発生する。未署名配布のためSmartScreenの警告は避けられず、その上にUAC昇格まで要求すると初回体験の摩擦が大きい。per-user配置でも `HKCU` 配下にレジストリを書けば「プログラムと機能」への登録は問題なく行えるため、per-userを選んだ。

## Constraints / Gotchas

- **store.jsonの共有**: Electron版とRustネイティブ版は `%APPDATA%\stormforge`（store.json）を共有している（`crates/stormforge-core/src/store.rs` の `electron_store_path` 参照）。アンインストーラでこれを消すと、もう一方のビルドのMOD/プレイリスト状態が壊れる。**アンインストール処理では絶対にこのディレクトリへ触れないこと。**
- **未署名配布とSmartScreen**: 現状コード署名証明書を保有していないため、NSISインストーラ・exe本体ともに未署名。ユーザーは初回起動時に「詳細情報」→「実行」の操作が必要になる。将来的に署名証明書を取得する場合は `bundle-windows.ps1` に signtool 呼び出しを追加する想定（未着手）。
- **CIのNSIS導入**: `windows-latest` ランナーにNSISがプリインストールされているか保証がないため、`choco install nsis -y` を実行し、`C:\Program Files (x86)\NSIS` を `$GITHUB_PATH` に追加している。
- **ローカル検証環境の制約**: 開発環境はmacOSのため、Windows実機でのインストーラ動作確認はできていない。Homebrewの `makensis` (arm64 bottle, v3.12) はごく単純なスクリプトでも `std::bad_alloc` を投げてクラッシュするバグを踏んだため、ローカルでのコンパイル検証は断念し、`installer.nsi` は目視レビューのみで仕上げている。実際の検証はCI（`windows-latest`）に委ねる方針。
- **exeリソース埋め込み**: `winresource` クレートで `build/icon.ico`・製品名・会社名・著作権・バージョンをexeに埋め込んでいる。非Windowsではこのビルド依存自体が使われない（`[target.'cfg(windows)'.build-dependencies]`）ため、macOS側のビルドに影響はない。
- **コンソール抑制**: `apps/native/src/main.rs` 先頭に `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` を追加。デバッグビルドではコンソールを残しログを見られるようにしている。

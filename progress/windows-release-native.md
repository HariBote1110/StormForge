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

## 実機検証（2026-07-27）

Windows 11 Pro実機（Stormworks実インストール済み）で初めて動作確認を行った。検証環境: Stormworksは `C:\Program Files (x86)\Steam\steamapps\common\Stormworks`（rom 14,919ファイル・約2.02GB）、Rust 1.97.1 (x86_64-pc-windows-msvc)。

**確認できたこと**:
- `cargo test` 62件全パス、`cargo build --release` 成功（3分14秒）。
- exeに `winresource` でアイコン・バージョン情報が正しく埋め込まれ、PE subsystemが2（Windows GUI）でコンソールが出ないことを確認。
- Steam自動検出が実機のレジストリ値（`HKCU\Software\Valve\Steam` の `SteamPath` は `c:/program files (x86)/steam` のようにスラッシュ区切り・小文字）で正しく動作した。
- romが `Program Files (x86)` 配下にあるにもかかわらず、Steamが `BUILTIN\Users` にFullControlを付与しているため管理者権限なしで書き込めることを確認した。これは本ドキュメントのper-userインストーラ方針（`RequestExecutionLevel user`）の裏付けとなる。
- 実romに対する適用→再適用→復元が全てバイト単位で正しいことを確認した。

**性能の実測値（NTFS、reflink非対応環境、`clone_dir_recursive`並列化前）**:

以下の表は `clone_dir_recursive` の並列化（[parallel-file-copy-optimisation.md](parallel-file-copy-optimisation.md)）を行う**前**の値である。並列化後は初回セットアップ合計が約18秒まで短縮されており、詳細は上記リンク先を参照のこと。

| 工程 | 実測（最適化前） |
|---|---|
| バニラrom バックアップ（初回のみ） | 129.1秒 |
| 初回適用（フルリビルド） | 108.4秒 |
| 同一構成の再適用（差分） | 0.023秒 |
| プレイリスト切替（MOD無効化20ファイル） | 0.046秒 |

- **NTFSにはreflink（ブロッククローン）がない**ため `reflink-copy` は通常コピーにフォールバックし、macOSのAPFS clonefileによる約11倍の高速化はWindowsでは得られない。一方で**マニフェストによる差分適用の恩恵はそのまま効いており**、2回目以降の適用・プレイリスト切替は0.05秒未満で完了する。初回セットアップの所要時間については、`clone_dir_recursive` の並列化（[parallel-file-copy-optimisation.md](parallel-file-copy-optimisation.md)）により約237秒から約18秒まで短縮され、解消済みである。
- ReFSやWindows 11のDev Driveではブロッククローンが使えるため、そこにSteamライブラリを置いている場合は高速化しうる（未検証）。

**実機検証で見つかったバグ**（同種の再発防止のため記録）:
- `steam.rs` のテストがパス区切り `/` 決め打ちの文字列比較をしており、Windows実機でのみ失敗した。CIのテストジョブは `ubuntu-latest` で走るため検出できなかった。**パスの比較は必ず `PathBuf` 同士で行うこと。** 文字列比較は区切り文字・大文字小文字の差異を吸収できない。
- `installer.nsi` がUTF-8 BOMなしで保存されていたため、makensis 3.12がソースをACP（Shift-JIS）として読み込み、日本語ラベルを不正なバイト列と判定してビルド失敗した。`Unicode true` ディレクティブは生成物の文字コード指定であり、ソースファイルの読み取りエンコーディングには影響しない点に注意。対応としてBOM付きUTF-8で保存し直し、`.gitattributes` に `*.nsi -text` を追加してgitによる改行・エンコーディング変換を防止した。

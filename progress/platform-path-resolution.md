# OS依存パス解決の集約（platform.rs）

## Decision
- `crates/stormforge-core/src/platform.rs` に `Platform` enum と `BaseDirs` 構造体、および純粋関数
  （`electron_store_path_for` / `rom_path_for` / `stormworks_path_from_library_for` /
  `steam_root_candidates_for` / `steam_root_from_registry`）を集約した。
  `cfg!(target_os = ...)` を各呼び出し箇所に散らすのではなく、`Platform` を明示的に渡す設計にすることで、
  ホストOSに関係なく全プラットフォームの分岐をユニットテストできるようにした。
- `store.rs::electron_store_path()` / `rom.rs::get_rom_path()` / `steam.rs::stormworks_path_from_library()` /
  `steam.rs::get_steam_path()` は上記関数への薄い委譲に変更。公開APIのシグネチャは維持。

## Alternatives considered
- 各モジュールに `#[cfg(target_os = "...")]` テストを残す案 → ホストOS上でしか対応する分岐がテストできず、
  クロスプラットフォームの不具合（今回のWindows2件）を検出できなかった反省から却下。

## Constraints / Gotchas
- Windows の `%APPDATA%`（roaming）は `dirs::config_dir()` が返す値と一致するため、
  `BaseDirs::from_env()` では `roaming_app_data` と `config` に同じ値を入れている。
- `steam_root_from_registry()` は `#[cfg(windows)]` / `#[cfg(not(windows))]` の2実装で、
  レジストリアクセスという環境依存の性質上ユニットテスト対象外（意図的）。
- `winreg` crate は `[target.'cfg(windows)'.dependencies]` に限定して追加。macOS/Linuxのビルドには影響しない。

## 修正した既存バグ2件
1. Electron store.json パスが macOS 決め打ちだった → Windows では `%APPDATA%\stormforge\store.json` を参照するよう修正。
2. Windows の Steam 検出がハードコードされた既定パス1つのみだった → レジストリ
   （`HKCU\Software\Valve\Steam\SteamPath` → フォールバックで `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath`）を優先し、
   `C:\Program Files (x86)\Steam` / `C:\Program Files\Steam` の両方を候補として確認するよう修正。

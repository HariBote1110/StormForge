# Progress Index

- [vanilla-backup-contamination.md](vanilla-backup-contamination.md) — 登録済みMODの全ファイル一致でバニラバックアップへの混入を検出。汚れたromのバックアップを拒否し、起動時に既存バックアップを警告。Steam整合性確認ボタンとbuildidによるゲーム更新検出も追加。Steamからの直接取得は認証の問題で却下
- [macos-native-signing.md](macos-native-signing.md) — StormForge Nativeの環境変数制御による署名・公証化。Developer ID署名（ランタイムハードウェア対応）とApple公証に対応。CIではGitHub Secretsと一時キーチェーンで署名・公証し、リリース時はSecrets必須
- [native-ui-electron-parity.md](native-ui-electron-parity.md) — RustネイティブUI（Slint）をElectron版のOne Darkデザインに刷新。パレット/カスタムコンポーネント化、レイアウト全面刷新、モーダル/トースト実装、既存のstatus-textをそのままトースト表示トリガーに流用してRust側の変更を最小化
- [parallel-file-copy-optimisation.md](parallel-file-copy-optimisation.md) — clone_dir_recursiveのツリー走査/コピー分離とrayon並列化、reflink判定の1回化、dst.exists()除去。Windows実機でウォーム比較4.3倍、初回セットアップ合計で約13倍（237秒→18秒）
- [windows-release-native.md](windows-release-native.md) — Rustネイティブ版をNSISインストーラでWindows配布可能に。per-userインストール・未署名配布・store.json共有への配慮・CI構成の決定記録
- [platform-path-resolution.md](platform-path-resolution.md) — OS依存パス解決を platform.rs に集約し全プラットフォームをテスト可能に。Windowsのstore.jsonパスとSteam検出の2件のバグを修正
- [tauri-migration-feasibility.md](tauri-migration-feasibility.md) — 脱Electron（Tauri移行）の実現可能性調査。結論: 実現可能性高、Tauri v2推奨、段階移行を提案

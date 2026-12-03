# StormForge

![GitHub All Releases](https://img.shields.io/github/downloads/haribote1110/StormForge/total)

macOS & Windowsで動作する、クロスプラットフォームStormworksMODマネージャーです。


## 概要

StormForgeは、これまでMODの導入が難しかったプレイヤーのために開発された、シンプルで使いやすいMOD管理ツールです。オリジナルのWindows版 `StormLoader` の便利な機能を取り入れつつ、**macOSとWindowsの両方で直感的に動作する**ように再設計されました。

## 免責事項 (Disclaimer)

* 本アプリケーション`StormForge`および開発者は、ゲーム`Stormworks`またはその開発元であるGeometaとは一切関係ありません。
* MODやMODパッケージで使用されるファイル形式やフォルダ構造について、`StormForge`の動作のために特別に設計されたものを除き、いかなる権利も主張しません。
* 非公式なソースからダウンロードおよびインストールされたMODの安全性は保証できません。MODの使用は、ご自身の責任において行ってください。

## 主な機能 ✨

* **クロスプラットフォーム対応**: macOSとWindowsの両方で同じ機能を提供します。
* **簡単なMOD管理**: `.slp` または `.zip` 形式のMODファイルをファイル選択ダイアログから簡単に追加できます。
* **安全なMOD適用**: 初回設定時にゲームのオリジナルファイル（`rom`フォルダ）を自動でバックアップ。MODを適用する際は、常にクリーンな状態からインストールを行うため、ファイルが破損する心配がありません。
* **プレイリスト機能**: MODの有効/無効の組み合わせを「プレイリスト」として名前をつけて保存できます。気分に合わせてMOD構成を瞬時に切り替えることが可能です。
* **多言語対応**: UIは日本語と英語に対応しており、画面内の設定ボタンから切り替えられます。
* **MODの削除**: 不要になったMODは、ボタン一つで安全に削除できます。
* **プライバシー保護**: ゲームのインストールパスはデフォルトで非表示になっており、クリックするまで表示されません。

## 使い方 🚀

1.  **初回設定**: アプリを初めて起動したら、お使いの`Stormworks.app`（macOS）またはStormworksのインストールフォルダ（Windows）を選択してください。これにより、MODを適用するための準備が整います。
2.  **MODの追加**: 「MODを追加 (.slp)」ボタンを押して、導入したいMODファイルを選択します。
3.  **MODの有効化/無効化**: リストに表示されたMODの右側にあるトグルスイッチで、有効/無効を切り替えます。
4.  **変更の適用**: MODの状態を変更したら、「変更を適用」ボタンを押してください。これにより、変更がゲームファイルに書き込まれます。
5.  **MODの削除**: 不要になったMODは、リストの右側にあるゴミ箱アイコンをクリックし、確認ダイアログで承認すると削除されます。

## インストール

### macOS ネイティブ版（推奨）

[Releases](https://github.com/haribote1110/StormForge/releases) ページから `StormForge Native-<version>-macos.zip` をダウンロードし、展開して Applications フォルダにドラッグ＆ドロップしてください。このバージョンはDeveloper IDで署名・公証されているため、通常のアプリケーションとして安全にインストールできます。

### macOS Homebrew 版

Homebrew でもインストール可能です：

```bash
brew tap haribote1110/tap
brew install --cask stormforge-native   # Rustネイティブ版 (軽量・高速, Apple Silicon)
```

### macOS Electron版

```bash
brew tap haribote1110/tap
brew install --cask stormforge          # Electron版（署名なし）
```

Electron版は署名なしアプリのため、初回起動時にGatekeeperにブロックされる場合があります。その場合は **システム設定 > プライバシーとセキュリティ** を開き、「このまま開く」をクリックしてください。

### 手動インストール（全プラットフォーム）

GitHubリポジトリの **[Releases](https://github.com/haribote1110/StormForge/releases)** ページから、お使いのOSに合った最新版をダウンロードしてインストールしてください。

> **Windows（Rustネイティブ版）でのインストールについて**: Rustネイティブ版のWindowsインストーラ（`StormForge-Native-<version>-windows-setup.exe`）も現時点では未署名です。実行するとSmartScreenに「WindowsによってPCが保護されました」と表示される場合がありますが、その場合は **「詳細情報」** をクリックし、続けて表示される **「実行」** ボタンを押してください。インストーラは管理者権限を要求せず、ユーザーごとのフォルダにインストールされます。zip形式のポータブル版も同梱していますので、インストール不要で使いたい場合はそちらをご利用ください。

## クレジット

このアプリケーションは、[lewinator56氏が開発したオリジナルのWindows版StormLoader](https://github.com/lewinator56/stormloader)に強くインスパイアされています。素晴らしい元祖ツールに感謝します。

## ライセンス

このプロジェクトはMITライセンスの下で公開されています。詳細は`LICENSE`ファイルをご覧ください。

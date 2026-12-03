# macOS ネイティブアプリの署名・公証化

**決定日:** 2026-12-03

## 決定内容

StormForge Native（Rust ネイティブアプリ）をDeveloper ID署名、ハードウェアランタイム、Apple公証（notarisation）に対応させました。

- **デフォルト動作は変更なし**：環境変数が未設定の場合、CI/CDは引き続き ad-hoc 署名を実行します
- **ローカルでの Developer ID 署名・公証**：ユーザーが環境変数を設定して実行可能
- **スクリプト分割**：署名・公証ロジックを `lib-sign-macos.sh` に分離し、テスト可能に

## 環境変数

| 変数 | デフォルト | 説明 |
|------|-----------|------|
| `SIGN_IDENTITY` | `-` (ad-hoc) | codesign に指定する署名アイデンティティ |
| `NOTARY_PROFILE` | (未設定) | xcrun notarytool の keychain プロファイル名 |

## 一度だけの設定手順

notarytool の keychain プロファイルを作成（Apple ID と team ID が必要）：

```bash
xcrun notarytool store-credentials "stormforge-notary" \
    --apple-id YOUR_APPLE_ID@example.com \
    --team-id HMMQ7Z6976
```

## 使用方法

### ad-hoc 署名（デフォルト、変更不要）

```bash
bash rust/scripts/bundle-macos.sh
```

### Developer ID 署名 + 公証

```bash
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
bash rust/scripts/bundle-macos.sh
```

## 技術仕様

### ad-hoc 署名（`-s -`）

- コマンド：`codesign --force --deep -s - $APP_DIR`
- 用途：ローカル開発、CI/CD（現状）
- Gatekeeper：警告あり

### Developer ID 署名

- コマンド：`codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" $APP_DIR`
- バンドル内に単一バイナリのため `--deep` は不使用
- ハードウェアランタイム：`--options runtime` で有効化
- タイムスタンプ：`--timestamp` を指定、Apple のタイムスタンプサーバーを使用

### 公証フロー

1. アプリをコード署名
2. zip に梱包
3. `xcrun notarytool submit --keychain-profile $PROFILE --wait` で Apple に送信、受理待機
4. `xcrun stapler staple $APP_DIR` で公証チケットをアプリに装着
5. `xcrun stapler validate $APP_DIR` で検証
6. 装着済みアプリを最終 zip に再梱包

## 対象外

- **Electron アプリ**：package.json の設定には手を付けず、引き続き unsigned
- **.github/workflows/rust-release.yml**：環境変数未設定のため ad-hoc 署名のまま変化なし

## テスト

```bash
bash rust/scripts/test-sign-macos.sh
```

5つのテストケースをカバー：
1. デフォルト（ad-hoc 署名）
2. Developer ID 署名（runtime、timestamp フラグの確認）
3. 公証リクエスト without 署名アイデンティティ（エラーハンドリング）
4. 公証フロー（notarytool submit → stapler → validate の順序確認）
5. 公証失敗時（notarytool が Invalid status を返した場合）

## 参考

- `rust/scripts/lib-sign-macos.sh`: 署名・公証ヘルパー関数
- `rust/scripts/bundle-macos.sh`: 本スクリプト（更新版）
- `rust/scripts/test-sign-macos.sh`: テストスイート

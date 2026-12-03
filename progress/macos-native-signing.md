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

## CI（GitHub Actions）での署名・公証（2026-12-03 追加）

`rust-release.yml` の `build-macos` ジョブは、GitHub Secrets が揃っていれば Developer ID 署名・公証・staple まで行い、配布 zip を展開して検証してからアップロードする。

| Secret | 内容 |
|---|---|
| `MACOS_CERT_P12_BASE64` | Developer ID Application 証明書（秘密鍵込み .p12）の base64 |
| `MACOS_CERT_PASSWORD` | .p12 書き出し時のパスワード |
| `MACOS_SIGN_IDENTITY` | `Developer ID Application: 氏名 (TEAMID)` |
| `APPLE_API_KEY_P8_BASE64` | App Store Connect API キー（.p8）の base64 |
| `APPLE_API_KEY_ID` | API キーの Key ID |
| `APPLE_API_ISSUER_ID` | Issuer ID |

### 決定
- **一時キーチェーン方式**：`ci-signing-macos.sh setup` が `runner.temp` に一時キーチェーンを作って .p12 を取り込み、API キーから notarytool プロファイル `stormforge-ci-notary` を同じキーチェーンに保存する。`SIGN_IDENTITY` / `NOTARY_PROFILE` / `NOTARY_KEYCHAIN` を `GITHUB_ENV` に書き、既存の `bundle-macos.sh` をそのまま使う。終了時に `cleanup` で必ず削除（`if: always()`）。
- **公証は Apple ID ではなく API キー**：CI に Apple ID のアプリ固有パスワードを置くより権限を絞れ、2FA とも無関係なため。
- **`NOTARY_KEYCHAIN`**：既定の検索リストに頼らず `notarytool submit --keychain` で明示する。ローカルでは未設定のままでよい。
- **リリース時は署名必須**：`release` イベントでは `REQUIRE_SIGNING=true`。Secrets 未設定・一部欠落ならジョブを失敗させ、ad-hoc 版を黙って配布する事故（Issue #2 の原因）を防ぐ。`workflow_dispatch` では Secrets なしの ad-hoc ビルドも許可。
- **Secrets はセットアップステップの env のみに渡す**：job レベルに置くと cargo の build script（依存クレート）からも読めてしまうため。
- **配布物そのものを検証**：`verify-macos-release.sh` が最終 zip を展開し、`codesign --verify --deep --strict`・`spctl --assess`・`stapler validate` を通す。失敗すればアップロードされない。

### 注意
- ローカルテスト（`test-ci-signing-macos.sh`）は `security`/`xcrun`/`openssl` をスタブ化しており、実キーチェーンや Apple への送信は検証していない。初回は `workflow_dispatch` で実 Secrets を使った通し確認が必要。
- 現状 `macos-latest`（arm64）でのビルドのみ（Intel Mac 非対応）。

## 対象外

- **Electron アプリ**：package.json の設定には手を付けず、引き続き unsigned

## テスト

```bash
bash rust/scripts/test-sign-macos.sh
bash rust/scripts/test-ci-signing-macos.sh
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

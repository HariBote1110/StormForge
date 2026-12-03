# Steam 整合性確認の完了を外部から検出する方法

## 目的 / 仮説
`steam://validate/573090` で始めた整合性確認の完了を、StormForge から自動で検出したい。
- 仮説 A：`appmanifest_573090.acf` の `StateFlags` に確認中を示すビット（Validating = 0x20000）が立ち、終わると消える。
- 仮説 B：Steam の `logs/content_log.txt` に開始と完了の行が出る。

## 環境
- macOS（Apple Silicon）の Steam クライアント、Stormworks（AppID 573090、BuildID 26998475）
- 2026-12-03 23:35:22 にユーザーが StormForge の「整合性確認」ボタンから実際に確認を実行したときのログを使った（MOD を適用中の rom に対して）

## 手順
- `~/Library/Application Support/Steam/logs/content_log.txt` を、時刻 `2026-12-03 23:3[45]` と `573090` で抽出した
- `stat` で acf の更新時刻を見た

## 結果

| 時刻 | content_log.txt の行（抜粋） |
|---|---|
| 23:35:22 | `Start validating appID 573090 on BuildID 26998475` |
| 23:35:22 | `AppID 573090 state changed : Fully Installed,Update Queued,Update Running,` |
| 23:35:22 | `AppID 573090 App update changed : Running Update,Verifying Installed,` |
| 23:35:22〜24 | `Validation: 1 chunks corrupt of 1 total in file "...rom\data\tiles\..."`（不一致ファイルごとに1行） |
| 23:35:27 | `Validation: full scan in ".../common/Stormworks" found 192/12640 mismatching files (9.96 MB/1.33 GB) in 4 seconds).` |
| 23:35:29 | `AppID 573090 scheduler finished : staying in schedule (result No Error, state 0xc)` ← ゲーム本体の修復が終わった時点。この後 Workshop の更新が続く |
| 23:35:39 | `AppID 573090 state changed : Fully Installed,` |
| 23:35:39 | `AppID 573090 scheduler finished : removed from schedule (result No Error, state 0xc)` ← 全体の完了 |

- acf の更新時刻は 23:35:40 で、**完了後に1回書かれただけ**だった。状態の遷移も `Update Queued` / `Update Running` で表され、Validating という表記はログにも出ていない。
- 1.33 GB / 12,640 ファイルの全数照合は **4秒** で終わった（この Mac の SSD）。

## 結論
- 仮説 A は**棄却済み**。acf は確認中に書き換えられないため、外から状態を追えない。
- 仮説 B は**採用**。次の手順で完了を検出できる。
  1. URL を開く直前に `content_log.txt` のサイズを記録する
  2. それ以降に追記された行から `Start validating appID 573090` を待つ（始まらなければ Steam が起動していないか、確認が拒否された）
  3. その後の `AppID 573090 scheduler finished : removed from schedule (result <結果>,` を完了とみなす。`<結果>` が `No Error` なら成功
  - `staying in schedule` は途中経過（Workshop の更新が続く）なので完了と見なさない
- 整合性確認は MOD が置き換えた 192 ファイルをバニラに戻した。MOD が**追加した**ファイルは照合の対象外で、消されない（Steam は depot にないファイルを無視する）。

## 次の一手 / 未検証事項
- Windows・Linux でも同じ書式か（ログの場所は `<Steam>/logs/content_log.txt`）。mainpc で確認する。
- ログのローテーション（`content_log.previous.txt` への切り替え）が確認中に起きた場合の扱い。サイズが記録より小さくなったら先頭から読み直す。
- 結果が `No Error` 以外になる場合の文言（ディスクエラーなど）。

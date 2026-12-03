# Research Notes Index

- [Steam 整合性確認の完了検出](steam-validation-completion.md) — acf は完了後にしか書かれず使えない（棄却）。content_log.txt の「Start validating」→「scheduler finished : removed from schedule (result …」で検出できる
- [StormForge バックアップ・適用の高速化：並列化と Reflink 二層構造](parallelized-backup-apply-optimization.md) — `clone_dir_recursive` を Rayon で並列化、Reflink キャッシング最適化、性能改善機構の詳細

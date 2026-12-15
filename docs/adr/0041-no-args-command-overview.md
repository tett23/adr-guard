# ADR 0041: 引数なしで起動したときにサブコマンドと `help` を案内する

Status: accepted-pending

## 文脈

現在の `adr-guard` を引数なしで起動すると、すべてのサブコマンドとオプションを 1 行につなげた `usage: ...` 文字列を標準エラーに出力して終了コード 64 で終わる。
コマンドが増えた結果、`usage:` の 1 行は長く読みづらくなっており、初めて実行する人やエージェントが利用可能なサブコマンドと `help` の呼び出し方をすぐに把握できない。

そのため、引数なしで起動したときはエラー扱いにせず、バージョン、サブコマンドの一覧、および `help` サブコマンドの案内を標準出力に表示して終了コード 0 で終わるようにする。

## 調査した事項

[src/main.rs](../../src/main.rs) の `parse_args` は `args.split_first()?` を使っているため、引数が空のとき `None` を返し、`main` の `None =>` 分岐で `USAGE` を標準エラーへ出して終了コード 64 を返している。
[src/ai.rs](../../src/ai.rs) は全 17 サブコマンドのメタデータ（`name`、`aliases`、`description` 等）を配列として保持している。

[tests/hooks.rs](../../tests/hooks.rs) の `usage_mentions_options` は引数なし呼び出し（`run(&[])`）に対して終了コード 64 と `stderr` 内の `--version` と `help [<subcommand>] [--human|--ai]` を検査している。
[docs/specifications.md](../specifications.md) は引数なしを含む未知の引数に対して `usage:` を標準エラーに出し終了コード 64 で終わると定めている。

## 実装すること

### 1. 引数なし起動の振る舞い

`adr-guard` を引数 0 個で起動したとき、`Subcommand::Overview`（または同等の専用分岐）として扱い、次の内容を標準出力へ出力して標準エラーを空にし、終了コード 0 を返す。

1. 1 行目: `adr-guard <バージョン>`
2. 概要: 保護と検査の概要を 1 文で示す。
3. サブコマンド一覧: [src/ai.rs](../../src/ai.rs) に登録された全サブコマンドについて、名前（別名があれば併記）と簡潔な説明を 1 行ずつ並べる。
4. `help` の案内: 全体ヘルプと個別ヘルプ、および `--ai` 出力（`adr-guard help`、`adr-guard help --ai`、`adr-guard help <subcommand>`、`adr-guard help <subcommand> --ai`）の使い方を示す。

### 2. 不正引数の扱いとの分離

引数が 1 つ以上あり、かつ解釈できない場合（未知コマンド、未知オプション、廃止した `--help` と `-h`、必須引数の過不足など）は、従来どおり `USAGE` を標準エラーに出し、標準出力を空にして終了コード 64 を返す。

### 3. 既存テストと文書の更新

- [tests/hooks.rs](../../tests/hooks.rs) の `usage_mentions_options` は不正な引数（例: `["--unknown"]`）で `USAGE` と終了コード 64 を確かめる形に改め、引数なしの振る舞いは新設するテストで確かめる。
- [docs/specifications.md](../specifications.md) と [README.md](../../README.md) に引数なし起動時の出力と終了コード 0 を記載する。

## CLI の呼び出しとヘルプ

```sh
adr-guard
```

引数なしで起動したときの出力形式は次のとおりである。

```text
adr-guard <バージョン>
コミット済みの ADR と監査・計測の記録を変更できないように保護し、ステータス遷移やリンクを検査するツール。

使い方: adr-guard <サブコマンド> [オプション]

サブコマンド:
  pre-commit      git の pre-commit hook として、ステージされた変更と ADR 参照リンク・ステータス遷移を検査する。
  ...
  help            ヘルプを表示する。
  --version (-V)  ツールのバージョンを表示する。

詳しいヘルプ:
  adr-guard help
  adr-guard help --ai
  adr-guard help <subcommand>
  adr-guard help <subcommand> --ai
```

## 実装しないこと

- 引数なし起動時の `--ai` 等のオプション受け付け（AI 向け一覧の取得には `adr-guard help --ai` を使う）。
- 引数なし起動時に規則の詳細や使用例までを含む全体ヘルプ全文を出力すること。

## 不変条件

- I1: 引数なしで起動した `adr-guard` は、標準出力にバージョン、登録済み全サブコマンド名、`adr-guard help` の案内を出力し、標準エラーを空にして終了コード 0 を返す。
- I2: 引数なし起動の一覧に含まれるサブコマンド集合は、`adr-guard help --ai` の `subcommands` に登録された全コマンドと一致する。
- I3: 1 つ以上の不正な引数を渡した場合は、従来どおり標準エラーに `usage:` を出力し、標準出力を空にして終了コード 64 を返す。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| `adr-guard`（引数なし） | 標準出力にバージョン、全 17 サブコマンド、`help` 案内、標準エラー空、終了コード 0 | I1, I2 |
| `adr-guard --unknown`、`adr-guard --help`、`adr-guard -h` | 標準エラーに `usage:`、標準出力空、終了コード 64 | I3 |

## 受けいれ条件

- A1: 引数なしで `adr-guard` を実行すると、すべてのサブコマンドと `help` の使い方が標準出力に表示され、終了コード 0 で終わる。
- A2: 既存の全テスト群（`usage_mentions_options` を除く対象更新後）と新規テストが通り、[docs/specifications.md](../specifications.md) と [README.md](../../README.md) が更新されている。

## テスト設計

実装前に [tests/hooks.rs](../../tests/hooks.rs)（または [tests/ai.rs](../../tests/ai.rs)）へ以下のテストを追加し、失敗を確かめる。

- `adr0041_i1_i2_no_args_lists_subcommands_and_help`: 引数なしで `adr-guard` を実行し、終了コード 0、標準エラー空、標準出力にバージョン、`adr-guard help` 案内、および `help --ai` に登録された全サブコマンド名が含まれることを確かめる。
- `adr0041_i3_invalid_args_still_fail_with_usage`: 不正な引数で終了コード 64、標準出力空、標準エラーの `usage:` を確かめる。
- A2: 既存テストスイートを再実行し、ビルド済みバイナリの出力と文書を突き合わせる。

## トレードオフ

引数なし起動を終了コード 64 のエラーから終了コード 0 の案内表示へ変えるため、引数なしで終了コード 64 を期待する既存の呼び出しやテストとは挙動が変わる。
しかし、引数なしは利用者が最初にツールを確認する自然な入口であり、1 行の長い `usage:` よりも見やすいサブコマンド一覧と `help` の案内を返す方が人間にとって分かりやすい。

一覧の元データを [src/ai.rs](../../src/ai.rs) の `subcommands` 定義と共有することで、新しいサブコマンドを足した際の更新漏れを防げる。

## 参考文献

- [ADR 0003](0003-version-and-help-options.md)
- [ADR 0037](0037-ai-json-output-and-help-format.md)
- [ADR 0040](0040-help-subcommand.md)

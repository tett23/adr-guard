# ADR 0040: `--help` と `-h` を廃止し、独立した `help` サブコマンドを追加する

Status: accepted-pending

## 文脈

これまで `adr-guard` のヘルプは [ADR 0003](0003-version-and-help-options.md) で定めたコマンド位置のオプション `--help` と `-h` から表示しており、[ADR 0037](0037-ai-json-output-and-help-format.md) で `--help [--human|--ai]` に拡張した。
しかし、他のすべての機能は `list` や `trace`、`deps` のようにサブコマンドとして呼び出す体系になっている。
ヘルプだけを `--help` オプションで扱うと体系が一貫せず、またサブコマンドごとのヘルプだけを絞って取得することもできない。

そのため、`--help` と `-h` を廃止して独立した `adr-guard help` サブコマンドに統一し、特定のサブコマンド名を指定した個別ヘルプの出力にも対応する。

## 調査した事項

[src/main.rs](../../src/main.rs) の `parse_args` は、先頭引数が `"--help" | "-h"` のときに `Subcommand::Help` へ振り分け、残りのオプションとして `["--human", "--ai"]` を受け付けている。
[src/ai.rs](../../src/ai.rs) の `help_json` は、`subcommands` 配列に各サブコマンドの `name`、`aliases`、`usage`、`description`、`options`、`positionals`、`exit_codes` を保持している。

既存の結合テスト（`tests/hooks.rs`、`tests/trace.rs`、`tests/context.rs`、`tests/commits.rs`、`tests/ai.rs`、`tests/deps.rs`）と `USAGE`、`HELP`、[docs/specifications.md](../specifications.md)、[README.md](../../README.md) は `--help` と `-h` の呼び出しを前提に記述されている。

## 実装すること

### 1. `--help` と `-h` の廃止

コマンド位置および任意のサブコマンドの後ろにおける `--help` と `-h` の受け付けを廃止する。
`adr-guard --help`、`adr-guard -h`、および `adr-guard <subcommand> --help` 等はいずれも引数の誤り（標準エラーに `usage: ...` を出し、標準出力を空にして終了コード 64）とする。
なお、`--version` と `-V`（`[--ai]` 付きを含む）は従来どおり維持する。

### 2. 独立した `help` サブコマンド

新しいサブコマンド `adr-guard help [<subcommand>] [--human|--ai]` を追加する。
`--human` と `--ai` は `help` の後ろのどの位置に置いてもよく、省略時は `--human` とする。
`--human` と `--ai` の同時指定、同じオプションの重複指定、未知オプション、および 2 つ以上の位置引数の指定は引数の誤り（終了コード 64）とする。

#### `<subcommand>` を省略した場合（全体ヘルプ）

- `--human`（省略時既定）:
  - 1 行目に `adr-guard <バージョン>`、続けて概要、ADR とステータス、規則、全サブコマンド（`help` を含み、`--help` と `-h` を除いたもの）、意図して書き換える場合の指定、終了コード、使用例を標準出力に出力し、終了コード 0 で終わる。
- `--ai`:
  - [ADR 0037](0037-ai-json-output-and-help-format.md) の全体ヘルプ JSON（`schema_version: 1`、`command: "help"`、`ok: true`、`name`、`version`、`summary`、`concepts`、`exit_codes`、`subcommands`）を標準出力に 1 行で出力し、標準エラーを空にして終了コード 0 で終わる。
  - `subcommands` 内の項目は `"--help"` に代えて `"help"`（`aliases: []`）を登録する。

#### `<subcommand>` を指定した場合（個別ヘルプ）

`<subcommand>` には `subcommands` に登録されたコマンド名（`pre-commit`、`claude-hook`、`codex-hook`、`check-range`、`trace`、`context`、`deps`、`list`、`proposed`、`unimplemented`、`links`、`fix`、`check-status`、`check-numbers`、`renumber`、`help`、`--version`）または別名（`-V`）を指定できる。
別名 `-V` を指定したときは、`--version` と同じ内容を返す。
登録されていない名前（`--help` と `-h` を含む）を指定した場合は、引数の誤り（終了コード 64）とする。

- `--human`（省略時既定）:
  - 1 行目に `adr-guard <バージョン>`、続けて空行、対象サブコマンドの呼び出し構文、説明、オプション、位置引数、終了コードを標準出力に出力し、終了コード 0 で終わる。
- `--ai`:
  - 次の構造の 1 行 JSON を標準出力に出力し、標準エラーを空にして終了コード 0 で終わる。
  - `{"schema_version":1,"command":"help","ok":true,"name":"adr-guard","version":"<バージョン>","subcommand":<対象の Subcommand オブジェクト>}`

### 3. 既存 ADR と既存テスト・文書の更新

- 本 ADR は [ADR 0003](0003-version-and-help-options.md) の「`--help` オプション」「`help` サブコマンドを設けないこと」「サブコマンドごとのヘルプを設けないこと」および [ADR 0037](0037-ai-json-output-and-help-format.md) の「`--help` と `-h` の仕様」を置き換える。採択時に両 ADR のステータスへこの置換を記録する。
- 既存テストで `--help` または `-h` の正常出力を前提にしていた箇所は `help` サブコマンドへ切り替え、[docs/specifications.md](../specifications.md)、[README.md](../../README.md)、`USAGE`、`HELP` を更新する。

## 型とデータ構造

`adr-guard help <subcommand> --ai` が出力する JSON オブジェクトは次のフィールドを持つ。

- `schema_version`: `1`
- `command`: `"help"`
- `ok`: `true`
- `name`: `"adr-guard"`
- `version`: パッケージのバージョン文字列
- `subcommand`: [ADR 0037](0037-ai-json-output-and-help-format.md) の `subcommands` の要素と同じ形式のオブジェクト（`name`、`aliases`、`usage`、`description`、`options`、`positionals`、`exit_codes`）

## CLI の呼び出しとヘルプ

```sh
adr-guard help
adr-guard help --ai
adr-guard help trace
adr-guard help deps --ai
```

`adr-guard help` 実行時の `usage:` と該当箇所は次のとおりとなる。

```text
usage: adr-guard <pre-commit ...|...|renumber [--dry-run] [--ai]|help [<subcommand>] [--human|--ai]|--version [--ai]>
```

```text
  adr-guard help [<subcommand>] [--human|--ai]
    ヘルプを表示する。<subcommand> を指定すると、そのサブコマンドだけのヘルプを表示する。
    --human が既定、--ai は JSON で返す。
```

`adr-guard help trace`（個別ヘルプの人間向け出力例）は次の形となる。

```text
adr-guard <バージョン>

adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>
  指定した ADR からステータス行の修正関係をたどる。

位置引数:
  <path>  起点とする ADR ファイルのパス。

オプション:
  --reverse    指定 ADR を修正先とする元の ADR へさかのぼる（--both とは併用できない）。
  --both       指定 ADR から元の ADR と修正先の ADR の両方向をたどる（--reverse とは併用できない）。
  --list       一覧形式で出力する（--graph とは併用できない）。
  --graph      ツリー形式で出力する（--list とは併用できない）。
  --depth <N>  起点からたどる最大段数を 0 以上の整数で指定する。
  --ai         単一行の JSON を標準出力に出し、標準エラーを空にする。

終了コード: 0, 1, 64
```

## 実装しないこと

- `--version` と `-V` の廃止（引き続きオプション形式で残す）。
- 任意のサブコマンドの後ろに `--help` や `-h` を付けてヘルプを出すこと。

## 不変条件

- I1: `adr-guard --help` と `adr-guard -h`、および他サブコマンドに `--help` や `-h` を付けた呼び出しは、標準エラーに `usage:` を出力し、標準出力を空にして終了コード 64 を返す。
- I2: `adr-guard help` と `adr-guard help --human` は完全に一致する出力を標準出力に返し、終了コード 0 で終わる。`adr-guard help --ai` は `"--help"` を含まず `"help"` を含む全サブコマンド配列 `subcommands` を 1 行 JSON で出力し、標準エラーを空にする。
- I3: 登録されたすべてのサブコマンド（別名 `-V` を含む）について、`adr-guard help <subcommand>` は対象サブコマンドの情報だけを出し、`adr-guard help <subcommand> --ai` は対応する単一の `subcommand` オブジェクトを持つ 1 行 JSON を出力して終了コード 0、標準エラー空で終わる。
- I4: 未知の `<subcommand>` 名、2 つ以上の位置引数、`--human` と `--ai` の同時指定または重複がある場合は、標準エラーに `usage:` を出し、標準出力を空にして終了コード 64 を返す。
- I5: ヘルプを除くすべてのサブコマンドと `--version` / `-V` の出力と終了コードは変わらない。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| `adr-guard --help`、`adr-guard -h`、`adr-guard list --help` | 標準エラーに `usage:`、標準出力空、終了コード 64 | I1 |
| `adr-guard help` と `adr-guard help --human` | 同じ全体ヘルプを標準出力に出し、終了コード 0 | I2 |
| `adr-guard help --ai` | `subcommands` に `help` を含み `--help` を含まない 1 行 JSON、終了コード 0 | I2 |
| `adr-guard help trace` と `adr-guard help -V` | `trace` または `--version` の個別ヘルプを標準出力に出し、終了コード 0 | I3 |
| `adr-guard help trace --ai` と `adr-guard help --ai trace` | `subcommand.name == "trace"` の 1 行 JSON、標準エラー空、終了コード 0 | I3 |
| `adr-guard help unknown`、`adr-guard help --help`、`adr-guard help trace list`、`adr-guard help --human --ai` | 標準エラーに `usage:`、標準出力空、終了コード 64 | I1, I4 |

## 受けいれ条件

- A1: `--help` と `-h` が廃止され、`adr-guard help` で全体ヘルプと個別サブコマンドのヘルプを `--human` と `--ai` の両方で取得できる。
- A2: 既存のテスト群（`help` へ切り替えたヘルプ参照テストを含む）と新規テストがすべて通り、[docs/specifications.md](../specifications.md) と [README.md](../../README.md) に反映されている。

## テスト設計

実装前に [tests/ai.rs](../../tests/ai.rs) と [tests/hooks.rs](../../tests/hooks.rs) 等へテストを追加して失敗させる。

- `adr0040_i1_removed_help_flags_fail`: `--help`、`-h`、`--help --ai`、`list --help`、`trace -h` 等がすべて終了コード 64 で標準出力が空になることを確かめる。
- `adr0040_i2_help_subcommand_human_and_ai`: `help` と `help --human` の一致、`help --ai` に `help` が含まれ `--help` が含まれないこと、かつ全登録サブコマンドが一致することを確かめる。
- `adr0040_i3_help_for_each_subcommand`: 登録された全サブコマンド名（および `-V`）について `help <name>`（`--human`）と `help <name> --ai`（前後オプション順序違いを含む）が成功し、対応する構文と `subcommand` オブジェクトを返すことを確かめる。
- `adr0040_i4_invalid_help_arguments`: 未知のサブコマンド名、位置引数 2 つ、`--human --ai`、重複オプションが終了コード 64 になることを確かめる。
- I5 / A2: `--help` を呼んでいた既存テストを `help` に切り替えた上で全テストスイートを再実行し、ビルドしたバイナリの出力と文書を突き合わせる。

## トレードオフ

`--help` と `-h` を廃止するため、一般的な Unix CLI の慣習どおり `adr-guard --help` を実行すると終了コード 64 の使い方エラーになる。
しかし、すべての操作をサブコマンドに統一する方針と、全サブコマンド（`help` を含む）に `--ai` や位置引数を一貫した規則で適用する設計を優先した。
エラー時にも `usage:` に `help [<subcommand>] [--human|--ai]` が表示されるため、利用者は正しい呼び出し方を即座に把握できる。

一方で、`help` の個別表示と `help --ai` の出力を同じメタデータ定義から生成することで、全体ヘルプ、個別ヘルプ、`--ai` JSON の説明が互いに乖離する危険を防げる。

## 参考文献

- [ADR 0003](0003-version-and-help-options.md)
- [ADR 0037](0037-ai-json-output-and-help-format.md)
- [ADR 0038](0038-status-line-dependencies-and-deps-command.md)
- [ADR 0039](0039-fix-committed-adr-body-and-broken-links.md)

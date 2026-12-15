# ADR 0037: 全サブコマンドに `--ai` の JSON 出力とヘルプの `--human` を追加する

Status: superseded [{"part":"--help と -h の仕様、サブコマンドごとの個別ヘルプ","by":["docs/adr/0040-help-subcommand.md"]}]

## 文脈

AI エージェントが `adr-guard` を呼び出すとき、現在の人間向け出力はコマンドごとに標準出力の TSV、ツリー、素のパスや、標準エラーの自然言語行に分かれている。
特に検査系サブコマンドは結果を標準エラーに出し、正常時は空出力になるため、エージェントは出力形式をコマンドごとに解釈し分ける必要がある。
また、`adr-guard --help` も人間向けの長い解説文であり、エージェントがコマンド体系やオプションを機械的に読み取る用途には冗長である。

そのため、すべてのサブコマンド（`--version` と `--help` を含む）に `--ai` オプションを追加して構造化 JSON を出力できるようにし、`--help` には明示的な `--human`（省略時の既定）と `--ai` の切り替えを設ける。

## 調査した事項

[Cargo.toml](../../Cargo.toml) には既に `serde = "1"` と `serde_json = "1"` が依存関係として含まれており、新たな外部クレートは不要である。

[src/main.rs](../../src/main.rs) の `parse_args` と `parse_listing_args` は、サブコマンド後の `--` 始まりの引数をオプションとして解釈し、重複や未知オプション、不正な値で `None` を返して `USAGE` を標準エラーに出し終了コード 64 を返している。
各サブコマンドの現在の出力先と終了コードは次のとおりである。

- 標準出力に出し終了コード 0 または 1（`list`, `proposed`, `unimplemented`, `trace`, `context`, `--version`, `--help`）。`--version` と `--help` は失敗しない。
- 標準エラーに結果や違反を出し終了コード 0 または 1（`links`, `check-status`, `check-numbers`, `renumber`, `pre-commit`, `check-range`）。
- 標準エラーに拒否理由を出し終了コード 0（許可）または 2（拒否）（`claude-hook`, `codex-hook`）。

[src/trace.rs](../../src/trace.rs) の `render` と `context` は TSV やツリー出力のために `escape` でバックスラッシュや改行をエスケープしている。
JSON シリアライズ時に `escape` を通すと二重エスケープになるため、`--ai` では生文字列を構造体から直接シリアライズする必要がある。

[src/status.rs](../../src/status.rs) の `count_violations` は違反文字列の `Vec<String>` を返し、[src/numbers.rs](../../src/numbers.rs) の `Duplicate` と `Rename` はフィールドを保持した構造体になっている。

## 実装すること

### オプションと引数の解釈

1. `--help` と `-h` に `[--human|--ai]` を追加する。
   - オプション無指定と `--human` は従来の人間向けヘルプを標準出力に出す。
   - `--ai` はヘルプ JSON を標準出力に出す。
   - `--human` と `--ai` の同時指定、いずれかの重複、または余分な位置引数がある場合は引数の誤り（終了コード 64）とする。
2. ほかのすべてのサブコマンド（`--version`/`-V`, `pre-commit`, `claude-hook`, `codex-hook`, `check-range`, `trace`, `context`, `list`, `proposed`, `unimplemented`, `links`, `check-status`, `check-numbers`, `renumber`）に `[--ai]` を追加する。
   - `--ai` はサブコマンドの後ろの任意の位置に置ける。
   - `--ai` を 2 回以上付けた場合は終了コード 64 とする。
   - これら他のサブコマンドでは `--human` を受け付けない（未知オプションとして終了コード 64）。

### `--ai` 出力の共通規約

`--ai` を指定し、かつ引数解釈に成功した（終了コード 64 でない）実行では、終了コード（`0`、`1`、`2`）や違反の有無にかかわらず次を守る。

- 標準出力に、妥当な単一の JSON オブジェクトを 1 行（整形なし、末尾 LF）で出力する。
- 標準エラー出力は空にする。
- 終了コードは `--ai` なしの場合と同じにする（成功 `0`、違反または実行失敗 `1`、hook 拒否 `2`）。
- すべての JSON オブジェクトはトップレベルに `"schema_version": 1`、`"command": "<コマンド名>"`、`"ok": <bool>` を持つ。
- 実行前提のエラーや途中の読み込みまたは書き換え失敗（git リポジトリの外、起点パス解決失敗、索引構築失敗、循環、`--scope` 解決失敗、`origin` 非 GitHub、`renumber` のファイル読み書き失敗など）でコマンドの結果データを組めない場合は、`{"schema_version":1,"command":"<コマンド名>","ok":false,"error":"<エラー文言>"}` を出して終了コード 1 を返す。

引数の誤り（終了コード 64）のときは `--ai` の有無にかかわらず、従来どおり `USAGE` を標準エラーに出し、標準出力を空にする。
`--ai` を指定しないときの挙動は、ヘルプ本文への新オプション追記を除いて一切変更しない。

## 型とデータ構造

各サブコマンドの `command` 値と固有フィールドは次のとおりとする。
エラーのみを返す失敗時は上の `error` オブジェクトを使う。

### 1. `--help --ai` (`command`: `"help"`)

`ok` は `true` である。
以下のフィールドを持つ。

- `name`: `"adr-guard"`
- `version`: パッケージのバージョン文字列
- `summary`: ツールの概要文
- `concepts`: 次のキーを持つオブジェクト
  - `adr_directories`: `["adr", "adrs", "decisions", "decision"]`
  - `record_directories`: `["audit", "audits", "benchmark", "benchmarks"]`
  - `status_headers`: `["Status:", "ステータス:"]`
  - `canonical_statuses`: `["proposed", "accepted-pending", "accepted", "rejected", "discarded", "deprecated", "superseded", "superseded-pending"]`
  - `change_kinds`: `["replace", "supplement", "note"]`
  - `allow_env`: `"ADR_GUARD_ALLOW"`
  - `allow_trailer`: `"ADR-Guard-Allow"`
- `exit_codes`: `{"0": "...", "1": "...", "2": "...", "64": "..."}`
- `subcommands`: 各サブコマンド（`--help` と `--version` を含む）を表すオブジェクトの配列。各要素は次のフィールドを持つ。
  - `name`: サブコマンド名（`"--help"`, `"--version"` 等）
  - `aliases`: 別名配列（例: `["-h"]`、`["-V"]`、なければ `[]`）
  - `usage`: 呼び出し構文文字列
  - `description`: 説明文字列
  - `options`: `{"name": string, "takes_value": bool, "value_name": string | null, "description": string}` の配列
  - `positionals`: `{"name": string, "required": bool, "description": string}` の配列
  - `exit_codes`: 取り得る終了コード整数の配列

### 2. `--version --ai` (`command`: `"version"`)

`ok` は `true` である。
`name` (`"adr-guard"`) と `version` (バージョン文字列) を持つ。

### 3. `list` / `proposed` / `unimplemented` (`command`: `"list"` / `"proposed"` / `"unimplemented"`)

- `recursive`: `bool`
- `mode`: `"plain"` | `"status"` | `"paths"`
- `items`: オブジェクト配列
  - `recursive == false` かつ `mode` が `"plain"` または `"paths"`: `{"path": string}`
  - `recursive == false` かつ `mode == "status"`: `{"path": string, "status": string | null}`（ステータス行がちょうど 1 つなければ `null`）
  - `recursive == true` かつ `mode` が `"plain"` または `"paths"`: `{"repository": string, "path": string}`（`--paths` の `path` は現在のディレクトリからの相対パス）
  - `recursive == true` かつ `mode == "status"`: `{"repository": string, "path": string, "status": string | null}`
- `errors`: `recursive == true` のときのみ出力し、`{"path": string, "message": string}` の配列とする。1 件以上あるときは `ok: false` かつ終了コード 1 とする。

### 4. `trace` (`command`: `"trace"`)

- `direction`: `"forward"` | `"reverse"` | `"both"`
- `format`: `"list"` | `"graph"`
- `depth`: `usize | null`（[ADR 0036](0036-trace-both-directions-and-depth.md) の `--depth` 指定時のみ数値、未指定は `null`）
- `root`: 起点のリポジトリ相対パス
- `format == "list"` のとき `edges` 配列を持つ。各要素は `{"direction": "forward"|"reverse", "depth": usize, "source": string, "target": string | null, "part": string | null, "kind": "replace"|"supplement"|"note", "note": string | null}` とし、`depth` は起点からの段数（1 始まり）を表す。
- `format == "graph"` のとき `tree` オブジェクト `{"path": string, "children": [TreeNode]}` を持つ。`TreeNode` は `{"direction": "forward"|"reverse", "source": string, "target": string | null, "path": string | null, "part": string | null, "kind": "replace"|"supplement"|"note", "note": string | null, "already_seen": bool, "children": [TreeNode]}` とする（外部 URL や注記のみの辺では `path` は `null` かつ `children` は `[]`）。
- すべての文字列値は TSV 用エスケープを通さず生の値をそのまま入れる。

### 5. `context` (`command`: `"context"`)

- `root`: `{"path": string, "status": string}`（`status` は正規化した状態値、未知の値は `"unknown"`）
- `adrs`: `{"path": string, "status": string}` の配列（起点以外の到達ローカル ADR、パス昇順、`status` は正規化した状態値）
- `edges`: `{"source": string, "target": string | null, "part": string | null, "kind": "replace"|"supplement"|"note", "note": string | null}` の配列
- すべての文字列値は TSV 用エスケープを通さず生の値をそのまま入れる。

### 6. `links` (`command`: `"links"`)

- `ok`: 残る問題が 0 件なら `true`、1 件以上なら `false`
- `fix`: `bool`
- `include_committed`: `bool`
- `commits`: `bool`
- `fixed_files`: `{"path": string, "count": usize, "committed_record": bool}` の配列
- `findings`: `{"path": string, "line": usize, "message": string, "fixable": bool, "protected": bool}` の配列
- `advice`: 案内文文字列の配列（問題が残らなければ `[]`）

### 7. `check-status` (`command`: `"check-status"`)

- `ok`: `violations` が空なら `true`、そうでなければ `false`
- `violations`: `{"path": string, "message": string}` の配列

### 8. `check-numbers` (`command`: `"check-numbers"`)

- `ok`: `duplicates` が空なら `true`、そうでなければ `false`
- `duplicates`: `{"dir": string, "number": string, "files": [string]}` の配列
- `advice`: 重複があれば修復コマンド案内文字列、なければ `null`

### 9. `renumber` (`command`: `"renumber"`)

- `ok`: 書き換えや読み込みの失敗がなければ `true`
- `dry_run`: `bool`
- `renames`: `{"dir": string, "old_file": string, "new_file": string}` の配列
- `fixed_links`: `usize`（`--dry-run` 時は `0`）
- `warnings`: `{"path": string, "line": usize, "number": string, "message": string}` の配列（`--dry-run` 時は `[]`）

### 10. `pre-commit` (`command`: `"pre-commit"`)

- `ok`: 失敗条件を満たさなければ `true`、そうでなければ `false`
- `allowed_by_env`: `ADR_GUARD_ALLOW` で許可した理由文字列、または `null`
- `adr_violations`: `{"record": bool, "message": string}` の配列（`ADR_GUARD_ALLOW` により許可したときは `[]`）
- `link_findings`: 文字列の配列
- `status_findings`: 文字列の配列
- `advice`: 案内文文字列の配列

### 11. `check-range` (`command`: `"check-range"`)

- `ok`: 失敗条件を満たさなければ `true`、そうでなければ `false`
- `range`: 検査したリビジョン範囲文字列
- `checked_commits`: 検査したマージ以外のコミット総数 (`usize`)
- `commits`: 問題、トレーラー許可、差分取得失敗のいずれかがあるコミットのみを並べた `{"commit": string, "allowed_by_trailer": string | null, "status_findings": [string], "violations": [{"record": bool, "message": string}], "error": string | null}` の配列
- `advice`: 案内文文字列の配列

### 12. `claude-hook` / `codex-hook` (`command`: `"claude-hook"` / `"codex-hook"`)

- `ok`: 許可なら `true`（終了コード 0）、拒否なら `false`（終了コード 2）
- `decision`: `"allow"` | `"deny"`
- `violations`: `{"record": bool, "message": string}` の配列
- `advice`: 案内文文字列の配列

## CLI の呼び出しとヘルプ

```sh
adr-guard --help [--human|--ai]
adr-guard -h [--human|--ai]
adr-guard --version [--ai]
adr-guard <サブコマンド> ... [--ai]
```

`adr-guard --help`（および `--help --human`）の `usage:` と該当箇所を更新する。

```text
usage: adr-guard <pre-commit [--allow-status] [--allow-links] [--allow-renumber] [--ai]|claude-hook [--allow-status] [--ai]|codex-hook [--allow-status] [--ai]|check-range [--allow-status] [--allow-links] [--allow-renumber] [--ai] <base> <head>|trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>|context [--ai] <path>|list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|links [--fix [--include-committed]] [--commits] [--ai]|check-status [--ai]|check-numbers [--ai]|renumber [--dry-run] [--ai]|--version [--ai]|--help [--human|--ai]>
```

ヘルプ本文の末尾に、全サブコマンド共通の `--ai` の説明と、`--help` / `-h` の `[--human|--ai]` の説明を追加する。

```text
  adr-guard --version, -V [--ai]     「adr-guard <バージョン>」を表示する
  adr-guard --help, -h [--human|--ai]  このヘルプを表示する。--human が既定、--ai は JSON で返す

  全サブコマンドに --ai を付けると、終了コードにかかわらず標準出力に1行の JSON を返し、標準エラーを空にする。
```

## 実装しないこと

- `--ai` 出力での Markdown 本文の抜粋や要約。
- サブコマンドごとの個別ヘルプ（`adr-guard list --help` 等）の追加。
- 引数の誤り（終了コード 64）時の JSON 出力。

## 不変条件

- I1: `--ai` を付けて引数解釈に成功した任意のサブコマンド実行は、終了コード `0`、`1`、`2` のいずれでも、標準出力に単一の妥当な JSON オブジェクト（`schema_version: 1`、`command`、`ok` を含む）を 1 行出力し、標準エラー出力を空にする。
- I2: `--help` と `--help --human`（および `-h` と `-h --human`）の出力と終了コードは互いに完全に一致する。`--help --ai`（および `-h --ai`）は登録されたすべてのサブコマンドとオプションを漏れなく `subcommands` 配列に含む JSON を返す。
- I3: `--ai` を指定したときの `ok` 判定と終了コードは、`--ai` を指定しない場合と一致する。
- I4: `trace --ai` と `context --ai` の JSON フィールドは、改行、タブ、バックスラッシュを TSV 用の二重エスケープにせず生の値を保持する。
- I5: `--ai` を指定しないすべてのサブコマンド（`--help` 本文の追記を除く）の出力と終了コードは本 ADR の前と変わらない。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| `--help` と `--help --human` | 同じ人間向けヘルプを標準出力に出し、終了コード 0 | I2 |
| `--help --ai` | 全 15 コマンド分の仕様を含む JSON を標準出力に出し、標準エラー空、終了コード 0 | I1, I2 |
| `--help --human --ai` または `list --human` | 標準エラーに `usage:`、標準出力空、終了コード 64 | I5 |
| `--version --ai` | `{"schema_version":1,"command":"version","ok":true,...}`、終了コード 0 | I1, I3 |
| 違反のある状態で `check-status --ai`、`check-numbers --ai`、`links --ai`、`pre-commit --ai`、`check-range --ai` | `ok: false` と違反配列を含む JSON を標準出力に出し、標準エラー空、終了コード 1 | I1, I3 |
| `claude-hook --ai` または `codex-hook --ai`（拒否対象、または対象外入力） | 拒否時は `ok: false, decision: "deny"` で終了コード 2、対象外時は `ok: true, decision: "allow"` で終了コード 0。どちらも標準出力に JSON、標準エラー空 | I1, I3 |
| git リポジトリ外で `list --ai` 等 | `ok: false` と `error` を含む JSON を標準出力に出し、標準エラー空、終了コード 1 | I1, I3 |
| `trace --ai` で改行やタブを含む部分名 | JSON 文字列として正しくパースでき、復元後の値が元の文字列と一致する | I4 |

## 受けいれ条件

- A1: すべてのサブコマンド（`--version` と `--help` を含む）で `--ai` による JSON 出力を検証でき、`jq` や `serde_json` でパースできる。
- A2: `adr-guard --help --ai` だけを読んで、AI エージェントが全サブコマンドの構文とオプションを判別できる。
- A3: `--help --human` と未指定の `--help` が同じであり、既存のテスト群がすべて通り、README と [docs/specifications.md](../specifications.md) に反映されている。

## テスト設計

結合テストファイル（`tests/ai.rs` を新設し、必要に応じて既存テストファイルにも追加する）で、実装前にテストを書いて失敗させる。

- `adr0037_i1_i2_help_human_and_ai`: `--help`、`-h`、`--help --human`、`-h --human` の完全一致と、`--help --ai`、`-h --ai` が `USAGE` や `parse_args` が受け付ける全サブコマンドとオプションを漏れなく記述した単一 JSON になることを確かめる。
- `adr0037_i1_i3_version_and_listings_ai`: `--version --ai`、および `list`、`proposed`、`unimplemented`（通常、`--status`、`--paths`、`--scope`、`--recursive`、読み込めないリポジトリ混在の失敗を含む）の JSON スキーマ、標準エラー空、終了コードを確かめる。
- `adr0037_i1_i3_i4_trace_and_context_ai`: `trace`（順方向、`--reverse`、`--both`、`--list`、`--graph`、`--depth`、エスケープ対象文字を含む部分名と注記、エラー時）と `context` の `--ai` JSON 出力を確かめる。
- `adr0037_i1_i3_checks_and_renumber_ai`: `links`（検出、`--fix`、`--commits`、エラー）、`check-status`、`check-numbers`、`renumber`（`--dry-run`、実行）の成功時と失敗時の JSON、標準エラー空、終了コードを確かめる。
- `adr0037_i1_i3_hooks_and_range_ai`: `pre-commit`、`check-range`、`claude-hook`、`codex-hook`（許可、拒否、対象外入力、`ADR_GUARD_ALLOW`、`ADR-Guard-Allow`）の JSON、標準エラー空、終了コード `0`、`1`、`2` を確かめる。
- `adr0037_i5_invalid_ai_flags`: `--help --human --ai`、`list --human`、`--ai --ai` 等が終了コード 64 になることを確かめる。
- I5 / A3: 既存の全テストを再実行して通ること、またビルドしたバイナリの `--help` / `--help --ai` と [docs/specifications.md](../specifications.md) / README を突き合わせる。

## トレードオフ

全サブコマンドが共通のトップレベル構造（`schema_version`, `command`, `ok`）を持つ単一 JSON オブジェクトを標準出力に出す設計にしたため、呼び出し元の AI エージェントはコマンドごとの stdout/stderr の使い分けや TSV エスケープを意識せずに処理できる。
`list --recursive` 等を JSONL ではなく単一 JSON オブジェクトにしたことで、一部リポジトリの読み込み失敗（`errors`）と成功項目（`items`）を同じ出力に安全に同居させられる。

一方で、既存の `links` や `check-status` 等は `--ai` なしでは標準エラーに診断を出し、`--ai` ありでは標準出力に JSON を出して標準エラーを空にするため、利用側が `--ai` を付けるときは標準出力を読み取る必要がある。
この仕様差は `--help` と仕様書に明記し、不変条件としてテストで固定する。

## 参考文献

- [ADR 0003](0003-version-and-help-options.md)
- [ADR 0023](0023-trace-amendments.md)
- [ADR 0030](0030-trace-amendments-in-reverse.md)
- [ADR 0031](0031-list-implementation-context.md)
- [ADR 0033](0033-list-adrs-across-repositories.md)
- [ADR 0035](0035-paths-relative-to-current-directory.md)
- [ADR 0036](0036-trace-both-directions-and-depth.md)

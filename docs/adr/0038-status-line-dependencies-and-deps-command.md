# ADR 0038: ステータス行に依存 ADR を記録し、`deps` で依存順を計算する

Status: accepted-pending

## 文脈

ある ADR を実装したり採択したりするとき、前提となる別の ADR が先に採択や実装を終えている必要がある場合がある。
現在の [ADR 0022](0022-status-transitions.md) と [ADR 0025](0025-extend-canonical-status-amendments.md) のステータス行は修正と補足と注記の記録だけを持ち、依存先の ADR を表す欄がない。
そのため、依存関係を計算するには本文の「参考文献」や散文を読む必要があり、実装順の決定や未実装 ADR のブロック判定を機械的に行えない。

本 ADR では、すべての状態の新形式ステータス行に依存先の ADR を記録できるようにし、依存関係をたどり実装順を計算する `adr-guard deps` サブコマンドを追加する。

## 調査した事項

[src/status.rs](../../src/status.rs) の `parse_canonical_value` は、単純状態トークン（`proposed`、`accepted`、`accepted-pending`、`rejected`、`discarded`、`deprecated`）では完全一致だけを受け付け、`superseded ` と `superseded-pending ` に続く `[` で始まる JSON 配列だけを解析している。
`is_reserved` は `superseded [` と `superseded-pending [` のみを予約しており、単純状態トークンの後ろに別の記法が続いた場合は旧形式の `english` 判定にフォールバックしうる構造になっている。
`valid_target` は `Target::of` を使って `https://` の URL とリポジトリルート相対パス（`/` 始まり、空セグメント、`.`、`..`、`\` を禁止）を検証している。

[src/lifecycle.rs](../../src/lifecycle.rs) の `check_document` は、変更前の状態と変更後の状態を `status::classify` に渡して遷移の妥当性を判定している。
[src/main.rs](../../src/main.rs) と [src/trace.rs](../../src/trace.rs) は、作業ツリーの ADR 列挙と状態読取、深さ優先探索、および [ADR 0037](0037-ai-json-output-and-help-format.md) の `--ai` JSON 出力を提供している。

## 実装すること

### 1. ステータス行の依存表記

新形式のステータス行のすべての状態トークンについて、トークンの後ろに半角空白 1 つを挟んで改行を含まない単一の JSON オブジェクト `{...}` を書けるようにする。

- 単純状態（`proposed`、`accepted-pending`、`accepted`、`rejected`、`discarded`、`deprecated`）:
  - 依存がないときは従来どおり `Status: <token>` と書く。
  - 依存があるときは `Status: <token> {"depends":[...]}` と書く。
  - オブジェクトの許されるキーは `"depends"` のみとし、必須とする。
- 変更付き状態（`superseded`、`superseded-pending`）:
  - 依存がないときは従来の `Status: <token> [<changes...>]` または `Status: <token> {"changes":[...]}` を書ける。
  - 依存があるときは `Status: <token> {"changes":[...],"depends":[...]}` と書く。
  - オブジェクトでは `"changes"` を必須（1 件以上）、`"depends"` を省略可とする。

`"depends"` の値は 1 件以上の文字列配列とする。
空の配列 `[]`、空のオブジェクト `{}`、余分なキー、重複キーは構文エラーとする。
キーの順序と JSON 内の空白は問わない。
`"depends"` の各要素は [ADR 0025](0025-extend-canonical-status-amendments.md) の `by` と同じ規則（`valid_target`）に従うリポジトリルートからの相対パスまたは `https://` URL とする。

`is_reserved` には従来の `superseded [` と `superseded-pending [` に加え、新形式の 8 トークンすべてに半角空白と `{` が続く接頭辞（`proposed {` など）を追加する。
予約接頭辞で始まる行が構文エラーのときは旧形式に読み替えず、`Status::Unknown` および構文検査違反とする。

### 2. 状態遷移検査の扱い

依存一覧は状態遷移（`Status`）と直交する情報として扱う。
`Status` 列挙型は変更せず、`StatusLine` と新形式パーサーが状態と依存一覧を別々に保持する。
そのため、`classify(before, after)` の遷移表は従来のまま保たれ、同じ状態のまま `"depends"` だけを追加、変更、削除する書き換えは `Unchanged` として許可される。
状態が変わる場合も、遷移表で許可された遷移であり、かつ変更後の行が新形式の構文検査を通るなら許可される。
旧形式の行から `"depends"` 付きの新形式へ移行するときも、[ADR 0022](0022-status-transitions.md) および [ADR 0025](0025-extend-canonical-status-amendments.md) と同じ遷移判定を行う。

### 3. 既存コマンドへの依存情報の出力

- `list`、`proposed`、`unimplemented` の人間向け出力（`--ai` なし）は変更しない（`--status` は元の生の行値をそのまま出す）。
- `list --status --ai`、`proposed --status --ai`、`unimplemented --status --ai`（`--recursive` を含む）では、各 `items` 要素に `"depends": [string]` を追加する（依存がない場合やステータス行が不定の場合は `[]`）。
- `context` の人間向け 7 列 TSV は互換維持のため変更しない。`context --ai` の `root` と `adrs` の各要素に `"depends": [string]` を追加する。

### 4. `adr-guard deps` サブコマンド

依存関係をたどり、実装順（依存先が先、依存元が後）を計算する `adr-guard deps` サブコマンドを追加する。

```text
adr-guard deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]
```

オプションの仕様は次のとおりとする。

- `<path>` を指定した場合:
  - 起点の指定と解決は `trace` と同じ規則とする。
  - 既定の表示形式は `--list` とする。`--list`、`--graph`、`--order` は排他とする。
  - 既定の向きは順方向（その ADR が依存している先をたどる）とする。`--reverse`（この ADR に依存している ADR をたどる）と `--both`（両方向）は排他とする。
  - `--depth <N>` は `trace` と同じ規則で最大段数を制限する。
  - `--unimplemented` と `--scope` は `<path>` と併用できない（終了コード 64）。
- `<path>` を省略した場合:
  - 作業ツリー全体の ADR を対象とする。
  - `--unimplemented` を付けると、実装待ち（`accepted-pending` と `superseded-pending`）の ADR だけに対象を絞る。
  - `--scope <ディレクトリ>` を付けると、`unimplemented --scope` と同じ規則で対象範囲の ADR に絞る。
  - 既定の表示形式は `--order` とする。`--order` と `--list` を使え、`--graph`、`--reverse`、`--both`、`--depth` の指定は終了コード 64 とする。
- 出力形式:
  - `--list`: 3 列 TSV（`種別\t依存元\t依存先`、エスケープと末尾 LF は `trace --list` と同じ）。`<path>` 指定時は先頭に `root\t\t<start>` 行を置き、続けて `edge` 行を出す（`--both` 時は逆方向を先、順方向を後に出す）。`<path>` 省略時は対象 ADR を依存元とする `edge` 行のみをパス昇順（同じ依存元内は記載順）に出す。
  - `--graph`: `trace --graph` と同じ枝線を使い、順方向の辺を `-> <依存先>`、逆方向の辺を `<- <依存元>`、合流先に ` [表示済み]` を付けて表示する。外部 URL は葉とする。
  - `--order`: 対象となるローカル ADR（外部 URL を除く）を依存先が先、依存元が後になるトポロジカル順で 1 行に 1 パスずつ標準出力に出す。同じ段位で並べられる ADR が複数あるときは、リポジトリ相対パスの昇順（辞書順最小優先の Kahn 法）で一意に並べる。`<path>` 指定時は到達範囲内のローカル ADR（起点を含む）を対象とし、`--reverse` や `--both` のときは逆方向の辺も「依存元が依存先より後」になる向きで整列する。`<path>` 省略時に対象集合（`--unimplemented` や `--scope`）の外部にあるローカル ADR への依存は、その外部 ADR が作業ツリーに存在し依存先として完結しているかを確認したうえで、出力行には対象集合内の ADR だけを出す。
  - `--ai`: [ADR 0037](0037-ai-json-output-and-help-format.md) の共通規約（単一 JSON を標準出力、標準エラー空、`schema_version: 1`、`command: "deps"`、`ok`）に従う。

### 5. 検査とエラー

`check-status` は、全 ADR について新形式の `"depends"` と `"changes"` の構文検査を行う。
`deps` は作業ツリーの ADR のステータス行を読む際、構文エラー、読込エラー、シンボリックリンク、またはローカル依存先の不存在（作業ツリーの ADR 一覧に無いパス）があれば失敗とする。
ローカル ADR の依存グラフの到達範囲（`<path>` 省略時は対象集合からたどれる範囲）に循環がある場合も失敗とする。
失敗時は理由を標準エラーに出して標準出力を空（`--ai` 時は JSON の `error` を標準出力に出して標準エラーを空）とし、終了コード 1 を返す。

## 型とデータ構造

### `src/status.rs` の拡張

`StatusLine<'a>` に `pub depends: Vec<String>` を追加し、`parse_canonical_line` が状態と依存一覧の組 `CanonicalLine { status: Status, depends: Vec<String> }` を返すようにする。
既存の `status::parse` は `Status` だけを返し、新たに `status::parse_line` または `StatusLine.depends` で依存一覧を取り出せるようにする。

### `adr-guard deps --ai` の JSON 形式

共通フィールド `schema_version` (`1`)、`command` (`"deps"`)、`ok` (`bool`) に加え、次を持つ。

- `mode`: `"order"` | `"list"` | `"graph"`
- `direction`: `"forward"` | `"reverse"` | `"both"`（`<path>` 省略時は `"forward"`）
- `depth`: `usize | null`
- `root`: `string | null`（`<path>` 指定時のみパス文字列）
- `unimplemented`: `bool`
- `scope`: `string | null`
- `mode == "order"` のとき `items` 配列を持つ。各要素は次のフィールドを持つ。
  - `path`: リポジトリ相対パス
  - `status`: 正規化した状態文字列（`context` と同じ小文字名）
  - `depends`: ステータス行の直接の依存先配列
  - `ready`: `bool`（直接および間接のローカル依存先に、状態が `accepted`、`superseded`、`deprecated` 以外の未完了または不採用の ADR が 1 件もなければ `true`）
  - `blocked_by`: 状態が `accepted`、`superseded`、`deprecated` 以外のローカル依存先（直接および間接）のリポジトリ相対パスを昇順に重複なく並べた配列
- `mode == "list"` のとき `edges` 配列を持つ。各要素は `{"direction": "forward"|"reverse", "depth": usize, "source": string, "target": string}`（`<path>` 省略時は `depth: 1`、`target` にはローカルパスまたは外部 URL が入る）とする。
- `mode == "graph"` のとき `tree` オブジェクト `{"path": string, "children": [DepsTreeNode]}` を持つ。`DepsTreeNode` は `{"direction": "forward"|"reverse", "source": string, "target": string, "path": string | null, "already_seen": bool, "children": [DepsTreeNode]}` とし、外部 URL の場合は `path` を `null` にする。

## CLI の呼び出しとヘルプ

```sh
adr-guard deps
adr-guard deps --unimplemented --ai
adr-guard deps --graph --both docs/adr/0038-status-line-dependencies-and-deps-command.md
adr-guard deps --order docs/adr/0038-status-line-dependencies-and-deps-command.md
```

`adr-guard --help` の `usage:` と `ADRとステータス`、`サブコマンド` に次を追加し、`--help --ai` の `subcommands` と `concepts` にも反映する。

```text
usage: adr-guard <...|deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]|...>
```

```text
  adr-guard deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]
    ステータス行の depends から依存関係をたどり、依存順（依存先が先、依存元が後）や依存グラフを表示する。
    <path> を省略すると作業ツリー全体（--unimplemented で実装待ちのみ、--scope でディレクトリ絞り込み）を対象に
    既定で --order（1行1パス）を出力する。<path> を指定すると既定で --list（3列TSV）を出力する。
    --reverse       指定ADRに依存しているADRをたどる（<path> 指定時のみ）。
    --both          依存先と被依存元の両方向をたどる（<path> 指定時のみ）。
    --list          種別、依存元、依存先の3列TSVで出力する。
    --graph         依存関係を枝線ツリーで表示する（<path> 指定時のみ）。
    --order         ローカル依存先が先になるトポロジカル順で1行に1パスずつ出力する。
    --depth <N>     起点からたどる最大段数を0以上の整数で指定する（<path> 指定時のみ）。
    --unimplemented 実装待ちのADRだけを対象にする（<path> 省略時のみ）。
    --scope <ディレクトリ> 指定ディレクトリ以下のADRだけを対象にする（<path> 省略時のみ）。
    --ai            結果を標準出力に1行のJSONで出し、標準エラーを空にする。
    終了コード: 0 成功、1 構文エラー・依存先欠落・循環など、64 引数の誤り
```

## 実装しないこと

- 依存の種類や注記を表すオブジェクト配列（`{"by":...,"note":...}`）のサポート。
- 本文中の「参考文献」やリンクからの自動的な依存推測。
- 複数リポジトリをまたぐ（`--recursive` での）外部 URL 先の取得や依存順計算。

## 不変条件

- I1: 新形式の 8 つの状態トークンすべてについて、`{"depends":[...]}`（変更付き状態は `"changes"` を必須とし `"depends"` は任意）を持つステータス行を一意に解析でき、予約接頭辞 ` <token> {` の構文誤りは旧形式に読み替えられない。
- I2: `classify` は `depends` の変化によって遷移結果を帰属不能（`Unclassified`）にせず、許可された遷移および同一状態の `depends` 更新を `pre-commit` と `check-range` で通す。
- I3: `deps --order` の成功時出力において、すべての辺 `(依存元, ローカル依存先)` について、両者が対象に含まれるなら依存先は必ず依存元より前の行に出力され、循環や欠落がある場合は終了コード 1 で標準出力（`--ai` 時は `ok: true` の結果）を出さない。
- I4: `deps --ai` の `ready` が `true` であることは、その ADR からたどれるすべてのローカル依存先が `accepted`、`superseded`、`deprecated` のいずれかであることと同値である。
- I5: `"depends"` を持たない既存のすべての ADR とコマンド出力（`--help` 追記を除く）は、本 ADR の前と変わらない。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| `Status: accepted-pending {"depends":["docs/adr/0001-a.md"]}` | `AcceptedNotImplemented` と依存 1 件として読める | I1 |
| `Status: superseded {"changes":[{"part":null,"by":["docs/adr/0002-b.md"]}],"depends":["docs/adr/0001-a.md"]}` | `Superseded` と変更 1 件、依存 1 件として読める | I1 |
| `Status: proposed {}` または `Status: proposed {"depends":[]}` または `Status: accepted-pending {"depends":["../x.md"]}` | 構文エラーとして `check-status` と `pre-commit` が失敗する | I1 |
| `Status: accepted` から `Status: accepted {"depends":["docs/adr/0001-a.md"]}` への変更 | `pre-commit --allow-status` と `check-range --allow-status` が通る | I2 |
| `A` が `B` に依存、`B` が `C` に依存する状態で `deps --order` | `C`、`B`、`A` の順で出力される | I3 |
| `A` が `B`（`accepted-pending`）に依存する状態で `deps --unimplemented --ai` | `B` は `ready: true`、`A` は `ready: false, blocked_by: ["...B..."]` になる | I4 |
| `A -> B -> A` の循環依存で `deps` | 終了コード 1、標準出力空（`--ai` 時は `ok: false` のエラー JSON） | I3 |

## 受けいれ条件

- A1: 全状態のステータス行に `"depends"` を書いて `check-status`、`pre-commit`、`check-range` を通せ、不正な形式は拒否される。
- A2: `adr-guard deps` と `adr-guard deps --unimplemented --ai` で、依存順とブロック有無を一度に取得できる。
- A3: `list --status --ai`、`proposed --status --ai`、`unimplemented --status --ai`、`context --ai` に `"depends"` が出力される。
- A4: 既存テストがすべて通り、README、[docs/specifications.md](../specifications.md)、`--help`（`--human` と `--ai`）が更新されている。

## テスト設計

実装前に [tests/amend.rs](../../tests/amend.rs)、[tests/hooks.rs](../../tests/hooks.rs)、`tests/ai.rs` および新設する `tests/deps.rs` にテストを書いて失敗させる。

- `adr0038_i1_canonical_depends_syntax`: 全 8 トークンの有効例、変更付き状態の `changes` と `depends` の組み合わせ、キー順や空白の変化、および境界表の無効例（空配列、空オブジェクト、余分なキー、重複キー、不正パス、予約接頭辞の誤記）の単体・結合テスト。
- `adr0038_i2_lifecycle_allows_depends_updates`: 一時リポジトリで `proposed` から `accepted-pending {"depends":...}`、`accepted` から `accepted {"depends":...}`、`superseded [...]` から `superseded {"changes":...,"depends":...}` が通り、不正遷移は止まることを `pre-commit` と `check-range` で確かめる。
- `adr0038_i3_deps_order_list_graph_and_cycles`: `deps` の `--order`（辞書順最小トポロジカルソート、同順位、外部依存解決済み扱い）、`--list`、`--graph`、`--reverse`、`--both`、`--depth`、`--unimplemented`、`--scope`、欠落と循環のエラー、引数エラー 64 を確かめる。
- `adr0038_i3_i4_ai_outputs_and_ready_status`: `deps --ai` の `ready` / `blocked_by` 計算、`list --status --ai` / `proposed --status --ai` / `unimplemented --status --ai` / `context --ai` の `depends` 出力、`--help --ai` への反映を確かめる。
- I5 / A4: 既存テストをすべて実行し、ビルドしたバイナリの `--help` と文書を突き合わせる。

## トレードオフ

変更付き状態以外では従来どおり `Status: <token>` をそのまま保ち、依存があるときだけ後ろに `{...}` を続ける形にしたため、既存のすべての ADR ファイルとツールは移行作業なしでそのまま動作し続ける。

一方で、人間向けの `list --status` は元の生の行値をそのまま出す仕様を維持したため、依存一覧を機械的に取り出す用途では `--ai`（JSON）または `deps` を使う前提とした。

## 参考文献

- [ADR 0012](0012-status-line-and-status-adt.md)
- [ADR 0022](0022-status-transitions.md)
- [ADR 0025](0025-extend-canonical-status-amendments.md)
- [ADR 0031](0031-list-implementation-context.md)
- [ADR 0036](0036-trace-both-directions-and-depth.md)
- [ADR 0037](0037-ai-json-output-and-help-format.md)

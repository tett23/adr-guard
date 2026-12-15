# ADR 0039: コミット済み ADR の本文を修正する `fix` サブコマンドを追加する

Status: accepted-pending

## 文脈

[ADR 0009](0009-require-links-for-adr-references.md)、[ADR 0017](0017-link-commit-hashes.md)、[ADR 0019](0019-module-qualified-adr-references.md) により、文書中の ADR 参照とコミットハッシュへのリンク付けは `adr-guard links --fix --include-committed --commits` で行える。
しかし、現行の `links` には次の課題がある。

1. コミット済み ADR を対象にするには毎回 `--fix --include-committed` を並べる必要があり、通常の文書検査とコミット済み ADR の保守作業が同じコマンドに混在している。
2. 修飾子のないリンクのリンク切れ（リンク先のファイルが移動や削除で存在しないもの）を検出して修復する手段がない。
3. 将来、用語の表記統一など、リンク以外のコミット済み ADR 本文の保守処理を追加する受け皿がない。

本 ADR では、コミット済み ADR を含む ADR 本文の保守と修復を担う新しいサブコマンド `adr-guard fix` を追加し、第 1 段階として未リンクの ADR 参照、リンク切れ、未リンクのコミットハッシュの検査と自動修正を実装する。

## 調査した事項

[src/links.rs](../../src/links.rs) の `Segment` と `check` は、フェンスで囲んだコードブロックとインラインのコードを除外し、テキスト区間とインラインリンク（`InlineLink`）を区別して走査している。
`Adrs` と `Resolve` は、文書からの相対順位で修飾子なしまたは修飾子付きの ADR 番号を 1 件のパスへ解決できる。

[src/main.rs](../../src/main.rs) の `links` は、全 `.md` ファイル（シンボリックリンクを除く）を検査対象とし、コミット済み ADR には `--include-committed` がないと書き換えを拒む。
[docs/specifications.md](../specifications.md) は、修飾子のない既存リンクを `links` の検査対象外としている。

## 実装すること

### 1. サブコマンドの構文と既定の動作

新しいサブコマンド `adr-guard fix` を追加する。

```text
adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]
```

- 対象ファイルは、作業ツリーのすべての ADR（`.md` ファイル、シンボリックリンクを除く）とする。コミット済みか未コミットかを問わず対象にする。
- 処理項目オプション（`--adr-links`、`--broken-links`、`--commits`）のいずれも指定しない場合は、すべての項目を有効にする。1 つ以上指定した場合は、指定した項目だけを実行する。
- `--commits` を明示的に指定し、かつ `origin` が GitHub リポジトリでない場合は `fix: origin が GitHub のリポジトリではありません` を出して終了コード 1 とする。項目オプション無指定で `origin` が GitHub でない場合は、エラーにせずコミットハッシュの検査と修正だけを省く。
- `--dry-run` を付けると、ファイルを書き換えずに修正予定の項目と直せない問題を報告する。
- オプションの位置は `fix` の後ろで自由とし、同じオプションの 2 回以上の指定や未知のオプションは終了コード 64 とする。

### 2. 検査と修復の規則

1. **`--adr-links`（未リンクの ADR 参照と誤った修飾子リンク）**:
   - [ADR 0009](0009-require-links-for-adr-references.md) と [ADR 0019](0019-module-qualified-adr-references.md) の規則を使い、リンクのない `ADR NNNN` をリンク化し、修飾子の付いた誤リンクを正しいリンクへ直す。
   - 解決できない修飾子参照は直せない問題として報告する。
2. **`--broken-links`（相対パスのリンク切れ）**:
   - コードブロック、インラインコード、参照定義を除いた本文中のインラインリンク `[text](dest)`（画像 `![alt](dest)` も含む）のうち、`dest` から `#` 以降のフラグメントを除いた対象が空でなく、かつ `http://`、`https://`、`mailto:` で始まらないものを検査する。
   - 文書の親ディレクトリから見た相対パス（またはリポジトリ基準として解決したパス）のファイルが作業ツリーに存在しない場合、リンク切れとする。
   - リンク切れが次のどちらかの条件で一意に解決できる場合は、正しい相対パス（元の `#` 以降のフラグメントがあれば保持）に書き換える。
     - リンクの表示テキストが `<修飾子> ADR <番号>`、`ADR <番号>`、または既存の連続参照の `<番号>` であり、ADR 参照解決規則（`links` と同じ優先順と曖昧さ判定）で 1 件の ADR に決まる場合。ただし画像リンク（`!` 付き）は ADR 参照として解決しない。
     - リンク先パスの末尾のファイル名と一致する実在ファイルが作業ツリー全体（`work_tree_files`）にちょうど 1 つだけ存在する場合。
   - 一意に解決できない場合は、`<パス>:<行>: リンク切れです: <元のリンク先>` を報告し、直せない問題として残す。
3. **`--commits`（未リンクのコミットハッシュ）**:
   - [ADR 0017](0017-link-commit-hashes.md) と同じ候補抽出と `git cat-file --batch-check` により一意に解決するコミットハッシュを `[<元の文字列>](https://github.com/<owner>/<repo>/commit/<完全なハッシュ>)` に書き換える。

### 3. 出力、終了コード、コミット許可

- 書き換えを行ったファイルごとに `<パス>: <件数>件を修正しました`（`--dry-run` では `<パス>: <件数>件を修正予定です`）を標準エラーに出す。
- 変更がコミット済み ADR のリンク変更だけにとどまる場合は、コミット時に `pre-commit --allow-links` と `check-range --allow-links` で通る。
- 終了コードは、直せない問題が残らず実行失敗がなければ `0`（`--dry-run` でも修正予定のものがすべて直せる場合は `0`、直せない問題が 1 件でも残る場合は `1`）、実行エラーまたは直せない問題が残った場合は `1`、引数誤りは `64` とする。
- `--ai` を付けたときは [ADR 0037](0037-ai-json-output-and-help-format.md) の共通規約（単一 JSON を標準出力、標準エラー空、`schema_version: 1`、`command: "fix"`、`ok`）に従う。

### 4. 既存 `links` との責務整理

既存の `adr-guard links` の挙動とオプションは後方互換のため維持し、セグメント分割やリンク解決の実装は共通化して重複を避ける。

## 型とデータ構造

`adr-guard fix --ai` は共通フィールド `schema_version` (`1`)、`command` (`"fix"`)、`ok` (`bool`) に加え、次を持つ。

- `dry_run`: `bool`
- `checks`: 実行した項目名の配列（`"adr-links"`, `"broken-links"`, `"commits"` の順の部分列）
- `updated_files`: `{"path": string, "count": usize}` の配列（`--dry-run` 時は修正予定件数）
- `unfixable`: `{"path": string, "line": usize, "kind": "adr-link"|"broken-link", "message": string}` の配列

## CLI の呼び出しとヘルプ

```sh
adr-guard fix
adr-guard fix --dry-run
adr-guard fix --broken-links --ai
```

`adr-guard --help` の `usage:` とコマンド一覧、および `--help --ai` の `subcommands` に次を追加する。

```text
usage: adr-guard <...|fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]|...>
```

```text
  adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]
    コミット済みのADRを含むすべてのADR（.md）の本文のリンクを検査し、修正する。
    項目オプションを省くと、adr-links、broken-links、commits（origin が GitHub の場合）をすべて実行する。
    --dry-run       ファイルを書きかえずに、修正予定と直せない問題だけを表示する。
    --adr-links     リンクの無いADRの参照と誤った修飾子リンクを修正する。
    --broken-links  相対パスのリンク切れを検査し、一意に特定できるリンク先へ修正する。
    --commits       リンクの無いコミットハッシュを修正する（origin が GitHub でなければ失敗する）。
    --ai            結果を標準出力に1行のJSONで出し、標準エラーを空にする。
    終了コード: 0 直せない問題なし、1 直せない問題ありまたは失敗、64 引数の誤り
```

## 実装しないこと

- ADR 以外の通常文書（`README.md` や `docs/specifications.md`）の書き換え（それらは既存の `links` が扱う）。
- Markdown の見出しアンカー（`#見出し`）の実在検査。
- 用語統一や散文の書き換え機能そのもの（将来のオプションとして拡張できるようにのみ設計する）。
- `--fix` に伴う自動的な `git commit` やフックのバイパス。

## 不変条件

- I1: `fix` は対象 ADR の本文からリンク対象以外の文言（コードブロック、インラインコード、URL 内テキストを含む）を変更せず、すべての自動修正結果は `pre-commit --allow-links` を通過する。
- I2: リンク切れはファイル名または ADR 解決規則で候補がちょうど 1 件に定まる場合に限り書き換え、候補が 0 件または 2 件以上の場合は元のファイルを保って直せない問題として報告する。
- I3: `--dry-run` では、対象ファイルのバイト列を一切変更せず、実際に書き換えた場合と同じ修正対象ファイルと未解決報告を返す。
- I4: `--adr-links`、`--broken-links`、`--commits` のいずれも指定しない場合、`origin` が GitHub でないリポジトリでも失敗せず `--adr-links` と `--broken-links` を完了する。
- I5: `--ai` 時は [ADR 0037](0037-ai-json-output-and-help-format.md) の出力規約を満たし、既存の `links` コマンドと他コマンドの挙動を変えない。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| コミット済み ADR に未リンク `ADR 0001` とコミットハッシュ | 相対リンクと GitHub コミットリンクに書き換わり、終了コード 0、`pre-commit --allow-links` が通る | I1 |
| `[ADR 0001](0001-old.md#sec)` で `0001-new.md` が一意に存在 | `[ADR 0001](0001-new.md#sec)` に修復され、フラグメント `#sec` を保つ | I1, I2 |
| `[図](missing.png)` で候補ファイルが 0 件または 2 件 | 書き換えず `<パス>:<行>: リンク切れです: missing.png` を報告し、終了コード 1 | I2 |
| `--dry-run` で未リンク参照とリンク切れ | ファイルは変更されず、報告だけを出して終了コード 1（全件修復可能なら 0） | I3 |
| GitHub リモートなしで `fix`（無指定）と `fix --commits` | 前者は終了コード 0、後者は終了コード 1（`origin` エラー） | I4 |
| バッククォート内の `[x](missing.md)` や `0001-old` | 検査も書き換えもしない | I1 |

## 受けいれ条件

- A1: コミット済み ADR にある未リンク ADR 参照、一意に特定できるリンク切れ、未リンクコミットハッシュを `adr-guard fix` で一括修正し、`pre-commit --allow-links` でコミットできる。
- A2: 直せないリンク切れと修正予定が `--dry-run` と `--ai` の両方から正確に取得できる。
- A3: 既存テストがすべて通り、`--help`（`--human` と `--ai`）、README、[docs/specifications.md](../specifications.md) に反映されている。

## テスト設計

実装前に新設する `tests/fix.rs` にテストを書いて失敗させる。

- `adr0039_i1_fix_committed_adr_links_and_commits`: コミット済み ADR に未リンク ADR 参照、誤修飾リンク、未リンクコミットハッシュを置き、`fix` 後に `pre-commit --allow-links` と `links --commits` が終了コード 0 になることと、コードブロックやインラインコード内が変更されないことを確かめる。
- `adr0039_i2_broken_links_repair_and_ambiguity`: 存在する相対リンク、フラグメント付きリンク切れの一意修復、ファイル名一致による非 ADR ファイル修復、候補 0 件と 2 件以上が書き換わらず終了コード 1 になることを確かめる。
- `adr0039_i3_dry_run_preserves_files`: `--dry-run` 実行前後のファイル内容が完全一致することと、修正可能のみなら終了コード 0、未修復ありなら 1 になることを確かめる。
- `adr0039_i4_commits_flag_and_origin_handling`: GitHub リモートなしでの無指定 `fix` と `fix --commits` の終了コード差、および項目オプション単独指定を確かめる。
- `adr0039_i5_ai_json_and_invalid_options`: `fix --ai` の JSON スキーマと標準エラー空、`--help --ai` への `fix` 掲載、重複・未知オプションの終了コード 64 を確かめる。
- I5 / A3: 既存の `tests/commits.rs` と `tests/hooks.rs` 等を再実行し、ビルド結果のヘルプと文書を突き合わせる。

## トレードオフ

既存の `links --fix --include-committed --commits` にも似た機能があるが、コマンドを `fix` として独立させることで、`links` を「検査中心で全文書対象、ADR 変更はオプトイン」、`fix` を「コミット済み ADR の本文修復専用で既定で書き換え」と役割を明確に分離できた。

リンク切れの自動修正は、一意に特定できる場合（ADR 解決規則または作業ツリー内でファイル名が唯一一致）に限ったため、複数のモジュールに同名ファイルがある場合などは自動修復されないが、誤った文書へ繋ぎ替える破壊的な修復を防げる。

## 参考文献

- [ADR 0008](0008-allow-intentional-adr-rewrites.md)
- [ADR 0009](0009-require-links-for-adr-references.md)
- [ADR 0015](0015-allow-link-changes.md)
- [ADR 0017](0017-link-commit-hashes.md)
- [ADR 0019](0019-module-qualified-adr-references.md)
- [ADR 0037](0037-ai-json-output-and-help-format.md)

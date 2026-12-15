# adr-guard

[![CI](https://github.com/tett23/adr-guard/actions/workflows/ci.yml/badge.svg)](https://github.com/tett23/adr-guard/actions/workflows/ci.yml)

コミット済みのADR（`docs/adr/`、モノレポでは `docs/<モジュール>/adr/` や `packages/<パッケージ>/docs/adr/` なども。`adr` の代わりに `adrs`、`decisions`、`decision` も使える）を変更できないようにするツール。ステータスの行（`ステータス:` か `Status:` で始まる行）の変更と、ADRの参照のリンクだけの変更は、オプションで許可する。

ADRは決定の記録であり、あとから書きかえると経緯が失われる。
仕様を変える場合は、元のADRを書きかえずに新しいADRを作成する。
adr-guard は、この規則をgitのpre-commit hook、Claude CodeとCodexのhook、CIで強制する。

## 規則

- 対象は `docs/adr/` と `docs/<モジュール>/adr/`（例：`docs/server/adr/`）以下のファイル。どの深さにあってもよく、`packages/server/docs/adr/` や `apps/web/docs/api/adr/` も対象になる（[ADR 0011](docs/adr/0011-nested-adr-directories.md)）。モジュールは1段だけで、`docs/a/b/adr/` は対象外。
- ディレクトリの名前は `adr` のほか、`adrs`、`decisions`、`decision` も使える（例：`docs/adrs/`、`docs/decisions/`、`packages/server/docs/decisions/`。[ADR 0014](docs/adr/0014-directory-name-variants.md)）。`docs/adr-old/`、`docs/architecture/`、大文字の `docs/Decisions/` などは対象外。
- 設定は不要。モノレポでモジュールごとにADRを分けても、導入の手順は変わらない。
- 監査や計測の記録（`docs/audit/`、`docs/audits/`、`docs/benchmarks/`、`docs/benchmark/` 以下のすべてのファイル。どの深さの `docs/` でも、`docs/<モジュール>/` でもよい）も、コミット済みのものは変更・削除・移動できない（[ADR 0013](docs/adr/0013-protect-audit-and-benchmark-records.md)、[0014](docs/adr/0014-directory-name-variants.md)）。`--allow-status` と `--allow-links` は記録には効かない。記録を直す場合は、新しい記録を作成する。
- ADRは、行頭が `ステータス:` か `Status:` のステータスの行をちょうど1つ持つ（[ADR 0012](docs/adr/0012-status-line-and-status-adt.md)）。`- Status:` や `status:` は認めない。ステータスの行が無い、または2つ以上あるADRは違反になる。
- 新規ADRは `Status: proposed` で一度コミットする。採択して実装を待つ場合は `accepted-pending`、採択または実装完了は `accepted`、却下は `rejected`、取り下げは `discarded`、廃止は `deprecated` を使う。修正時は `Status: superseded [{"part":null,"by":["docs/adr/0002-example.md"]}]` のように部分名と修正先パスを書く。 実装を待つADRが修正を受けたときは `superseded-pending` を使う。変更には、種類 `kind`（`replace`（既定）、`supplement`（補足）、`note`（修正先のない注記））と注記 `note` を付けられる。修正先には、リポジトリのルートからのパスのほか、別のリポジトリなどの `https://` の URL を書ける。URL は存在を確かめず、たどらない（[ADR 0025](docs/adr/0025-extend-canonical-status-amendments.md)）。また、すべての新形式トークンの後ろに `{"depends":[...]}`（`superseded` と `superseded-pending` は `{"changes":[...],"depends":[...]}`、`"depends"` 省略可）を続けて依存先の ADR や `https://` URL を記録できる（[ADR 0038](docs/adr/0038-status-line-dependencies-and-deps-command.md)）。初回コミットを含め、pre-commit と check-range は状態遷移を検査する。違反は書き換えの許可オプションやトレーラーでも終了コード1になる（[ADR 0022](docs/adr/0022-status-transitions.md)）。
- 旧形式はそのまま読み取れる。ステータス行を書き換える際は新形式を使う。移行するには対象リポジトリのルートで adr-guard のソースにある `scripts/migrate-adr-status --dry-run` を実行して差分を確認し、`scripts/migrate-adr-status --write` で適用する。引数なしは使い方の誤りになる。どちらのモードも全ADRを調べ、移行できないADRを1件ずつ表示し、最後に `移行できる: N件、移行済み: K件、移行できない: M件` を標準エラーに表示する。移行できないADRが1件でもあれば終了コード1で終わり、`--write` でも何も書き込まない（[ADR 0024](docs/adr/0024-migration-dry-run-and-error-count.md)）。スクリプトは `採択（未実装）→…` を `superseded-pending` に、URL のリンク先を URL の修正先に移す。補足と注記は移さないので、手で新形式に書く（[ADR 0025](docs/adr/0025-extend-canonical-status-amendments.md)）。
- 旧形式のステータスの値は、`提案`／`Proposed`、`採択`／`Accepted`、`採択（未実装）`／`Accepted (not implemented)`（括弧は全角でも半角でもよい。[ADR 0016](docs/adr/0016-accepted-not-implemented-status.md)）、`採択→…`／`Superseded by …`、`置換（…）`（修正を受けた状態として読む。[ADR 0027](docs/adr/0027-read-legacy-replaced-status.md)）、`却下`／`Rejected`、`破棄`／`Discarded`、`廃止`／`Deprecated` として解釈する。どれにも当たらない値も違反にはしない。
- コミット済みのADRは変更できない。ただし、検査に `--allow-status` を付けるとステータスの行の変更を、`--allow-links` を付けるとリンクだけの変更を許可する。ADRの採択などでステータスを変えるため、通常は両方を付ける。
- コミット済みのADRは、削除・リネームできない。
- 新しいADRの追加と、未コミットのADRの編集は自由にできる。
- `docs/adr/` から `docs/<モジュール>/adr/` への移動も、コミット済みのADRの移動として拒否する。移す場合は、新しい場所に新しいADRを作成する。
- 文書（`.md`）の中のADRの参照（`ADR 0001` の形）には、ADRのファイルへのリンクを付ける（例：`[ADR 0001](docs/adr/0001-xxx.md)`、続く番号は `[ADR 0005](...)、[0006](...)`）。インラインのコード、コードブロック、リンクのテキストの中と、ADR自身の番号は対象外。参照先のADRが見つからない番号は検査しない。
- ほかのモジュールやディレクトリのADRは、`golem-driver ADR 0015`、`docs/adr ADR 0187` のように前に修飾子を付けて書く。修飾子のディレクトリ（`docs/golem-driver/adr/`、`docs/adr/`）のADRへ `[golem-driver ADR 0015](...)` の形でつなぐ（[ADR 0019](docs/adr/0019-module-qualified-adr-references.md)）。`-` か `/` を含む修飾子の参照先が無ければ誤りとし、すでにあるリンクのリンク先が修飾子と食い違うものや、修飾子がリンクの外にあるもの（`golem-driver [ADR 0015](...)`）も誤りとする。
- シンボリックリンクの `.md` は、ADRの参照の検査（`links`、pre-commit hook）と書きかえ（`links --fix`、`fix`、`renumber`）の対象にしない。実体のファイルを実体のパスで検査する（[ADR 0020](docs/adr/0020-skip-symlinked-documents.md)）。

## サブコマンド

| サブコマンド | 用途 |
|---|---|
| `adr-guard pre-commit [--allow-status] [--allow-links]` | gitのpre-commit hookとして、ステージされた変更を検査する。ステージされた `.md` のリンクの無いADRの参照も拒否する |
| `adr-guard claude-hook [--allow-status]` | Claude CodeのPreToolUse hookとして、Write・Edit・MultiEditによるコミット済みADRの変更を拒否する |
| `adr-guard codex-hook [--allow-status]` | CodexのPreToolUse hookとして、`apply_patch` のパッチ（シェルから当てるものも含む）によるコミット済みADRの変更・削除・移動を拒否する |
| `adr-guard check-range <base> <head> [--allow-status] [--allow-links]` | `<base>..<head>` のマージ以外の各コミットを、親コミットとの差分で検査する。`<base>` が無いコミットならルートコミットから検査する |
| `adr-guard trace [--reverse\|--both] [--list\|--graph] [--depth <N>] <パス>` | 修正先を深さ優先にたどる。`--reverse` では元のADRにさかのぼり、`--both` では逆方向と順方向をまとめて表示する（[ADR 0036](docs/adr/0036-trace-both-directions-and-depth.md)）。`--depth <N>` で最大段数を0以上の整数に絞れる。既定の `--list` は6列のTSV（種別、元のパス、修正先、部分名、変更の種類、注記）、`--graph` は変更部分とたどる先を枝線で表示する |
| `adr-guard context <パス>` | 起点から順方向と逆方向を別々にたどり、関係するADRと変更を7列のTSV（種別、パス、正規化した状態、修正先、部分名、変更の種類、注記）で返す。関連ADRの注記と外部URLへの変更も含む。終了コードは成功が0、索引・循環・起点のエラーが1、引数の誤りが64 |
| `adr-guard deps [<パス>] [--reverse\|--both] [--list\|--graph\|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>]` | ステータス行の `depends` から依存関係をたどり、依存順（`--order`、依存先が先）や 3 列 TSV（`--list`）、枝線ツリー（`--graph`）を表示する。`<パス>` 省略時は既定で `--order`（`--unimplemented` や `--scope` で絞り込み可）、`<パス>` 指定時は既定で `--list` を出力する（[ADR 0038](docs/adr/0038-status-line-dependencies-and-deps-command.md)） |
| `adr-guard list [--status\|--paths]` | 作業ツリーにあるADR（未コミットのものも含む）のパスを一覧する。`--status` では `<ステータス><タブ><パス>` で出力する（ステータスの行が無ければステータスは空）。`--paths` では、現在のディレクトリからの相対パスで出力する（`--status` とは一緒に使えない。[ADR 0035](docs/adr/0035-paths-relative-to-current-directory.md)） |
| `adr-guard proposed [--status\|--paths]` | ステータスが提案（`提案…` か `Proposed`）のADRのパスを一覧する。`--status` では `<ステータス><タブ><パス>` で出力する。`--paths` は `list` と同じ（`adr-guard proposed --paths \| xargs bat` のように使える） |
| `adr-guard unimplemented [--status\|--paths] [--scope <ディレクトリ>]` | ステータスが `accepted-pending`、`superseded-pending`、または `採択（未実装）`（か `Accepted (not implemented)`）の、採択されたがまだ実装されていないADRのパスを一覧する。`--status` では `<ステータス><タブ><パス>` で出力する。`--scope` は指定ディレクトリ以下に絞る。作業ツリー外、存在しないディレクトリ、通常ファイル、シンボリックリンク経由の指定は終了コード 1。オプションの値の欠落や重複は 64（[ADR 0029](docs/adr/0029-scope-unimplemented-adrs.md)）。`--paths` は `list` と同じ |
| `adr-guard list\|proposed\|unimplemented --recursive [--dir <ディレクトリ>] [--depth <N>]` | ディレクトリ（省けば現在のディレクトリ）の下のリポジトリを探し、各リポジトリのすべての worktree の ADR を、重複を除いて `<リポジトリ><タブ><行>` で一覧する。`--depth` で探す深さを限る（[ADR 0033](docs/adr/0033-list-adrs-across-repositories.md)）。`--paths` を付けると、同じ ADR を1行にして（主な作業ツリーを優先）、現在のディレクトリからの相対パスだけを出す（[ADR 0035](docs/adr/0035-paths-relative-to-current-directory.md)） |
| `adr-guard links [--fix [--include-committed]] [--commits]` | 作業ツリーの `.md` にある、リンクの無いADRの参照と、修飾子の付いた参照の誤りを報告する。`--fix` でリンクに置きかえ、修飾子の付いたリンクを直す（コミット済みのADRは `--include-committed` を付けたときだけ）。`--commits` を付けると、リンクの無いコミットハッシュ（7〜40文字の小文字の16進数で、リポジトリのコミットに解決するもの）も報告し、`--fix` で `origin` のGitHubのコミットへのリンクにする（[ADR 0017](docs/adr/0017-link-commit-hashes.md)） |
| `adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]` | コミット済みADRを含むすべてのADR（`.md`）の本文について、未リンクのADR参照、相対パスのリンク切れ、未リンクのコミットハッシュを検査して修復する。項目オプション無指定時は全項目（`origin` が GitHub でなければ `--commits` を除く）を実行し、`--dry-run` ではファイルを書きかえずに予定だけを表示する（[ADR 0039](docs/adr/0039-fix-committed-adr-body-and-broken-links.md)） |
| `adr-guard check-status` | 作業ツリーのすべてのADRについて、ステータスの行がちょうど1つあるかと、新形式の JSON（`changes` / `depends`）の構文を検査する |
| `adr-guard check-numbers` | 各ADRのディレクトリの直下で、同じ番号のADRが2つ以上ないかを検査する |
| `adr-guard renumber [--dry-run]` | 重複したADRの番号を振りなおし、ファイル名・タイトルの行・リンクを直す。`--dry-run` では一覧だけを表示する |
| `adr-guard --version [--ai]`、`-V [--ai]` | バージョンを表示する |
| `adr-guard` | 引数なしで起動すると、バージョン、概要、全サブコマンドの一覧、および `help` の使い方を標準出力に表示し、終了コード 0 で終わる（[ADR 0041](docs/adr/0041-no-args-command-overview.md)） |
| `adr-guard help [<subcommand>] [--human\|--ai]` | ヘルプを表示する。`<subcommand>` を指定すると、そのサブコマンドだけのヘルプを表示する。既定の `--human` では人間向けの解説を出し、`--ai` では全サブコマンド（または指定サブコマンド）の仕様を JSON で返す（[ADR 0037](docs/adr/0037-ai-json-output-and-help-format.md)、[0040](docs/adr/0040-help-subcommand.md)） |

- `--allow-status`：コミット済みのADRで、ステータスの行の変更を許可する（`pre-commit`、`claude-hook`、`codex-hook`、`check-range`）。許可された状態遷移、新形式への移行、ステータスの行が無かったADRへの1行の追加が許可される。付けないと、ステータスの行も変更できない。
- `--allow-links`：コミット済みのADRで、リンクだけが異なる変更を許可する（[ADR 0009](docs/adr/0009-require-links-for-adr-references.md)、[0015](docs/adr/0015-allow-link-changes.md)）。ADRの参照に限らず、リンク（インライン・参照形式）を付ける・外す・リンク先を変える変更と、画像のリンク先やリンクの参照定義の行（`[1]: URL`）の変更が通る。リンクのテキストの変更、画像の追加・削除、自動リンク（`<URL>`）と本文のURLの変更は通らない。
- `--allow-renumber`：`adr-guard renumber` で行った、重複した番号の振りなおしを許可する（`pre-commit`、`check-range`。[ADR 0018](docs/adr/0018-repair-duplicate-adr-numbers.md)）。
- `--ai`：すべてのサブコマンド（`--version` と `help` を含む）に付けられる。引数の誤り（終了コード64）を除き、終了コードにかかわらず標準出力に1行の JSON（`schema_version: 1`、`command`、`ok` を含む）を返し、標準エラーを空にする（[ADR 0037](docs/adr/0037-ai-json-output-and-help-format.md)）。AI エージェントはまず `adr-guard help --ai`（または `adr-guard help <subcommand> --ai`）を実行して構文とオプションを取得できる（[ADR 0040](docs/adr/0040-help-subcommand.md)）。
- オプションは、サブコマンドの後ろならどの位置に置いてもよい。

レビュー待ちのADRを開く例：

```sh
adr-guard proposed | xargs "$EDITOR"
```

## インストール

### リリースから

[Releases](https://github.com/tett23/adr-guard/releases) から、環境に合うアーカイブと `SHA256SUMS` をダウンロードする。

| 環境 | ターゲット |
|---|---|
| macOS（Apple Silicon） | `aarch64-apple-darwin` |
| Linux（x86_64） | `x86_64-unknown-linux-gnu` |

```sh
tag=v0.18.0
target=aarch64-apple-darwin
archive="adr-guard-$tag-$target.tar.gz"
curl -fsSLO "https://github.com/tett23/adr-guard/releases/download/$tag/$archive"
curl -fsSLO "https://github.com/tett23/adr-guard/releases/download/$tag/SHA256SUMS"
grep "$archive" SHA256SUMS | shasum -a 256 -c   # Linuxでは sha256sum -c
tar -xzf "$archive"
mv "${archive%.tar.gz}/adr-guard" ~/.local/bin/
adr-guard --version   # adr-guard 0.18.0
```

macOS向けのバイナリは、Apple Developer IDによる署名と公証をしていない。
`curl` や `gh` でダウンロードすれば検疫属性は付かない。
ブラウザでダウンロードした場合は、チェックサムを確かめてから `xattr -d com.apple.quarantine <パス>` で検疫を外す。

### ソースから

```sh
cargo install --git https://github.com/tett23/adr-guard --tag v0.18.0
```

手元の adr-guard のバージョンは `adr-guard --version` で確かめる。

## リポジトリへの導入

### gitのpre-commit hook

`.githooks/pre-commit` を作り、実行権限を付ける。

```sh
#!/bin/sh
exec adr-guard pre-commit --allow-status --allow-links
```

```sh
chmod +x .githooks/pre-commit
git config core.hooksPath .githooks
```

`core.hooksPath` はクローンごとの設定なので、導入先のREADMEにも手順を書いておく。

### Claude Codeのhook

`.claude/settings.json` に追加する。

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Write|Edit|MultiEdit",
        "hooks": [{ "type": "command", "command": "adr-guard claude-hook --allow-status" }]
      }
    ]
  }
}
```

### Codexのhook

リポジトリの `.codex/hooks.json`（すべてのリポジトリで使うなら `~/.codex/hooks.json`）に追加する。

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "^(apply_patch|Bash)$",
        "hooks": [{ "type": "command", "command": "adr-guard codex-hook --allow-status" }]
      }
    ]
  }
}
```

Codexはファイルを `apply_patch` のパッチで編集する。`codex-hook` はパッチの消す行と足す行で判定するため、ステータスの行だけを変えるパッチは通し、本文に触れるパッチは中身が変わらなくても拒否する。シェルのコマンドの中のパッチを調べるため、`matcher` に `Bash` を含める。`sed -i` などパッチ以外のコマンドによる変更は検査しない。

Codex（0.166.0で確認）は、新しく足した hook と、変えた hook を、利用者が信頼するまで動かさない。hook を足したら、Codex の対話の画面で `/hooks` を開き、この hook を信頼する。信頼していない hook は何も止めないため、パッチはそのまま当たる。

### CI（GitHub Actions）

このリポジトリのcomposite actionを使う。リリースのバイナリをダウンロードし、`SHA256SUMS` で検証してから `check-range` を実行する。
Linux（x86_64）のランナーだけに対応する。

```yaml
jobs:
  adr:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
          persist-credentials: false
      - uses: tett23/adr-guard@v0.18.0
        with:
          base: ${{ github.event_name == 'pull_request' && github.event.pull_request.base.sha || github.event.before }}
          head: ${{ github.event_name == 'pull_request' && github.event.pull_request.head.sha || github.sha }}
          allow-status: true
          allow-links: true
```

- 範囲内の全コミットを読むため、`fetch-depth: 0` でチェックアウトする。
- `check-range` の後に、チェックアウトした作業ツリーで `adr-guard links` を実行する。入力 `links: false` で止められる。
- 入力 `allow-status: true`、`allow-links: true` で、`check-range` に `--allow-status`、`--allow-links` を付ける。どちらも既定は `false`。
- actionはタグかコミットのSHAで指定する。使う adr-guard のバージョンは、actionの `Cargo.toml` のバージョンになる。`version` 入力（例：`v0.18.0`）で変えられる。

### v0.8.1 に上げる場合

v0.8.1 から、`adrs`、`decisions`、`decision` のディレクトリもADRとして、`audits`、`benchmark` のディレクトリも記録として保護する（[ADR 0014](docs/adr/0014-directory-name-variants.md)）。
これらの名前のディレクトリをADRや記録のつもりでなく使っている場合は、上げる前に名前を変える。
ADRとして扱われるため、ステータスの行の検査とリンクの検査もかかる。上げる前に `adr-guard check-status` と `adr-guard links` を実行して確かめる。

### v0.5.0 に上げる場合

v0.5.0 から、ステータスの行の変更も `--allow-status` を付けたときだけ許可する（[ADR 0010](docs/adr/0010-allow-status-option.md)）。
v0.4.0 以前から上げる場合は、pre-commit hook、Claude Codeのhook（`~/.claude/settings.json` を含む）、actionのすべてに `--allow-status`（actionは `allow-status: true`）を付ける。
付けないと、ADRの採択などでステータスの行を変えられなくなる。

### 修正ADRをたどる

`adr-guard trace --graph docs/adr/0001-standalone-adr-guard.md` は、指定した決定のどの部分がどのADRで変わったかを表示する。
スクリプトからは既定の TSV を使える。次の例は起点から到達した辺の修正先パスを表示する。

```sh
adr-guard trace docs/adr/0001-standalone-adr-guard.md | awk -F '\t' '$1 == "edge" {print $3}'
```

修正用ADRから、変更を受けた元のADRを調べるには `--reverse` を、元のADRと修正先の両方を一度に表示するには `--both` を使う。
`--depth <N>` を付けると、起点からたどる最大段数を0以上の整数に絞れる（[ADR 0036](docs/adr/0036-trace-both-directions-and-depth.md)）。
TSVの列の意味は同じなので、逆引きや両方向でも `edge` の第2列で元のパス、第3列で修正先を取得できる。

```sh
adr-guard trace --reverse --graph docs/adr/0002-module-adr-directories.md
adr-guard trace --both --graph --depth 1 docs/adr/0002-module-adr-directories.md
```

逆引き用の索引を作れない場合は、原因を標準エラーに表示して終了コード1にする。
逆引きの規則は [ADR 0030](docs/adr/0030-trace-amendments-in-reverse.md) に、両方向と深さ制限の規則は [ADR 0036](docs/adr/0036-trace-both-directions-and-depth.md) に記録した。

### ステータスの行が無いADRがある場合

v0.7.0 から、ステータスの行が無いADRと、2つ以上あるADRは、pre-commit hookと `check-status` で違反になる（[ADR 0012](docs/adr/0012-status-line-and-status-adt.md)）。
`- Status: Accepted` のように書いた古いADRは、ステータスの行が無いとみなされる。次の手順で移行する。

1. 移行が済むまで、actionに `check-status: false` を付ける。
2. `adr-guard check-status` で、違反のあるADRを一覧する。
3. 各ADRに新形式の `Status: <値>`の行を1行だけ加える。空行などは足さない。古い `- Status:` の行は本文として残る。
4. pre-commit hookとactionに `--allow-status`（`allow-status: true`）が付いた状態でコミットする。トレーラーは要らない。
5. `adr-guard check-status` が終了コード0で終わることを確かめ、actionの `check-status: false` を外す。

### ADRの番号が重複した場合

別々のブランチで同じ番号のADRを作ってマージすると、`0017-a.md` と `0017-b.md` のように番号が重複する（[ADR 0018](docs/adr/0018-repair-duplicate-adr-numbers.md)）。
actionは既定で `adr-guard check-numbers` を実行し、重複があればCIが失敗する（入力 `check-numbers: false` で止められる）。次の手順で直す。

1. `adr-guard renumber --dry-run` で、振りなおしの一覧を確かめる。履歴で先に追加されたADRの番号が残り、ほかのADRにはディレクトリの最大の番号の次が割り当てられる。
2. `adr-guard renumber` で、ファイル名とタイトルの行の番号を変え、振りなおしたADRを指すリンクを直す。リンクの無い `ADR NNNN` は直さないので、表示された箇所を手で確かめる。
3. 振りなおしをほかの変更と分けた1つのコミットにする。pre-commit hookとactionに `--allow-renumber`（`allow-renumber: true`）が要る。一時的に付けてもよい。

### 注意

- adr-guard が手元に無いと、pre-commit hookはコマンドが見つからずにコミットを拒否し、Claude CodeとCodexのhookは編集を止めない。どちらの場合もCIで検査される。
- `git commit --no-verify` やGitHubのWeb UIでの編集はhookを通らない。CIで検査する。
- CIでは、範囲内で一度でもADRを書きかえたコミットがあれば、後のコミットで戻していても失敗する。履歴を書きかえて（rebaseなどで）直す。

### 既存のリポジトリでリンクの検査を導入する

1. pre-commit hookを `exec adr-guard pre-commit --allow-status --allow-links` にし、actionに `allow-status: true` と `allow-links: true` を付ける。移行が済むまではactionに `links: false` を付けてもよい。
2. `adr-guard links --fix --include-committed` で、コミット済みのADRも含めて参照をリンクにする。
3. 書きかえをほかの変更と分けて1つのコミットにする。`--allow-links` により、トレーラーは要らない。
4. `adr-guard links` が終了コード0で終わることを確かめ、actionの `links: false` を外す。

### 意図してADRや記録を書きかえる場合

リンクを付ける・外す・リンク先を直すだけなら、上の `--allow-links` を使う。
記録（`docs/audit/`、`docs/audits/`、`docs/benchmarks/`、`docs/benchmark/`）には例外が無いため、誤記を直す場合なども次の手段が要る。`adr-guard links --fix --include-committed` でコミット済みの記録のリンクを直した場合も同じ。
次の手段は、それ以外の書きかえのための緊急用であり、通常は使わない。

書式の修正など、人間が判断したうえでコミット済みのADRを書きかえる場合は、書きかえをほかの変更と分けて1つのコミットにし、次の2つを行う。

- 手元のpre-commit hookは、環境変数 `ADR_GUARD_ALLOW` に理由を入れて通す。`--no-verify` と違い、同じhookのほかの検査は迂回しない。
- CIの検査は、コミットメッセージの最後の段落に `ADR-Guard-Allow: <理由>` のトレーラーを付けて通す。

```sh
ADR_GUARD_ALLOW="ADRの参照をリンクにするため" git commit -F - <<'MSG'
Link ADR references

ADR-Guard-Allow: ADRの参照をリンクにするため
MSG
```

許可はトレーラーを付けたコミットだけに及ぶ。理由は履歴に残るので、プルリクエストのレビューで確かめる。
Claude CodeとCodexのhookには許可の手段がないため、エージェントに書きかえさせる場合はシェルから書きかえる。

## 開発

クローン後、gitのhookを有効化する。このリポジトリでは、開発中の adr-guard 自身で検査する（`cargo run`）。

```sh
git config core.hooksPath .githooks
```

テストは `cargo test` で実行する。
設計判断は `docs/adr/` にADRとして記録する。仕様は [docs/specifications.md](docs/specifications.md) を参照。

### リリース

`Cargo.toml` の `version` を更新してコミットし、`v<version>` のタグをpushする。
`-` を含むタグ（例：`v0.1.0-rc`）はプレリリースになる。

## License

[MIT](LICENSE)

## 文書変更時の CI

ビルドやテストの入力に当たらない文書だけを変更したときは、CI でビルドとテストを省略する。文書、ADR、記録に必要な検査は実行する。コード、設定、ビルド・テストの入力を含む変更では、既存の検査を実行する。 [workflow](.github/workflows/ci.yml)

# ADR 0035: 一覧のサブコマンドに、現在のディレクトリからの ADR のパスだけを出す `--paths` を足す

Status: accepted-pending

## 文脈

`adr-guard list`、`proposed`、`unimplemented` は、ADR のパスをリポジトリの根からの相対パスで出す ([ADR 0005](0005-list-and-proposed-subcommands.md))。
`--recursive` を付けると、行の頭にリポジトリの名前とタブが付き、パスは各 worktree の根からの相対パスになる ([ADR 0033](0033-list-adrs-across-repositories.md))。

指示者は、`adr-guard proposed | xargs bat` のように、一覧した ADR をまとめて読みたいと頼んだ。
しかし、今の出力は、その行をそのままファイルのパスとして渡せない。
`--recursive` の行はリポジトリの名前を含み、パスは worktree の根からの相対パスである。
`--recursive` を付けないときも、リポジトリの根でないディレクトリで動かすと、パスが現在のディレクトリから解決できない。

そのため、現在のディレクトリから開けるパスだけを1行ずつ出すオプション `--paths` を足す。
指示者は、同じ ADR が二つ以上の worktree にあるときも重複させず、パスは現在のディレクトリからの相対パスにすると決めた。

## 調査した事項

`--recursive` を付けないときの行は、作業ツリーの根からの相対パスである。
2026-12-14 に `~/repositories/src/github.com/tett23` で `adr-guard proposed --recursive` を動かすと、行は次の形だった。

```text
NablaSKK	docs/adr/0031-docs-only-ci.md
adr-guard	docs/adr/0017-link-commit-hashes.md
aleph	docs/adr/0258-update-adr-guard-to-v0.14.0.md
```

このうち NablaSKK の行の ADR は、主な作業ツリー (`~/repositories/src/github.com/tett23/NablaSKK`) で `adr-guard proposed` を動かしても出なかった。
提案中のこの ADR は、別の worktree にだけある。
そのため、行のパスを主な作業ツリーの下で開いても、ファイルが無いことがある。

`src/recursive.rs` は、worktree のパスを `git worktree list --porcelain` の値のまま持ち、リポジトリの名前を求めるときだけ `canonicalize` している。

## 実装すること

`list`、`proposed`、`unimplemented` に、オプション `--paths` を足す。
`--recursive` を付けるときも付けないときも使える。
`--paths` を付けると、対象の ADR のファイルのパスを、現在のディレクトリからの相対パスで1行に一つずつ出す。

### 現在のディレクトリからの相対パス

ADR のファイルの絶対パスは、worktree の根 (シンボリックリンクを解いた絶対パス) に、リポジトリの根からの相対パスを足したものとする。
ファイル自体のシンボリックリンクは解かない。
現在のディレクトリもシンボリックリンクを解いた絶対パスにし、その二つから相対パスを求める。
ファイルが現在のディレクトリの下になければ、`..` を使う。
現在のディレクトリ自身の下のファイルは、`./` を付けずに `docs/adr/0001-a.md` のように書く。
`--dir` は、リポジトリを探す基準のディレクトリだけを変え、相対パスの基準は変えない。

### `--recursive` を付けないとき

行は、`--paths` を付けないときと同じ ADR を同じ順に出し、各行のリポジトリの根からの相対パスを、現在のディレクトリからの相対パスに変えたものとする。

### `--recursive` を付けるとき

一つのリポジトリの一つの ADR (リポジトリの根からの相対パスが同じもの) は、一行だけ出す。
ADR のステータスが worktree ごとに違っても、一行である。
出すファイルは、次の順に選ぶ。

1. 主な作業ツリー (`git worktree list --porcelain` の最初の項目) が、bare でなく、ディレクトリがあり、[ADR 0034](0034-skip-prunable-worktrees.md) で飛ばされず、そこにその ADR が対象として現れれば、主な作業ツリーのファイル。
2. そうでなければ、その ADR が対象として現れる worktree のうち、worktree のパス (シンボリックリンクを解いた絶対パス) がバイト順で最初のもののファイル。

「対象として現れる」は、その worktree で `--recursive` を付けずに同じサブコマンドを動かしたときに、その ADR の行が出ることを指す。
行は、リポジトリの名前のバイト順、リポジトリの中では ADR のリポジトリの根からの相対パスのバイト順に並べる。
リポジトリの名前と ADR のリポジトリの根からの相対パスの組ごとに一行を出すので、一つの ADR が二行になることは無い。

worktree を飛ばす規則と、失敗の報告と終了コードは、`--paths` を付けないときと同じである ([ADR 0033](0033-list-adrs-across-repositories.md)、[ADR 0034](0034-skip-prunable-worktrees.md))。

### 引数

- `--paths` と `--status` を一緒に付けたら、使い方の誤りとして終了コード64で終わる。
- `--paths` を二つ以上付けたら、終了コード64で終わる。
- `--paths` は、`--scope` と `--recursive` のそれぞれと組み合わせられる。`--scope` と `--recursive` の組は、[ADR 0033](0033-list-adrs-across-repositories.md) のとおり終了コード64である。
- `--dir` と `--depth` は、[ADR 0033](0033-list-adrs-across-repositories.md) のとおり `--recursive` を付けたときに限って使える。

### 文書

`--help`、使い方の1行、README、`docs/specifications.md` に `--paths` を書く。

## 実装しないこと

- 絶対パスを出すオプション。
- NUL 区切りの出力 (`xargs -0` 向け)。ADR のファイル名は ADR の決まりで kebab-case なので空白を含まないが、現在のディレクトリから worktree までのディレクトリの名前に空白があれば、`xargs` の既定の区切りでは渡せない。この制約は受け入れる。
- `--paths` のときに、ステータスが違う worktree のファイルを両方出すこと。

## CLI の呼び出しとヘルプ

```text
adr-guard list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]]
adr-guard proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]]
adr-guard unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]]
```

実行例:

```console
$ cd ~/repositories/src/github.com/tett23
$ adr-guard proposed --recursive --paths
../../../../.codex/worktrees/docs-only-ci/NablaSKK/docs/adr/0031-docs-only-ci.md
adr-guard/.claude/worktrees/commit-links/docs/adr/0017-link-commit-hashes.md
aleph/docs/adr/0258-update-adr-guard-to-v0.14.0.md
$ adr-guard proposed --recursive --paths | xargs bat
```

(2026-12-14 の手元の worktree の場所に当てはめた例。NablaSKK の ADR は `~/.codex/worktrees/docs-only-ci/NablaSKK` にだけある。)

`--help` の、`list`、`proposed`、`unimplemented` の説明に、次の行を足す。

```text
  --paths      対象の ADR のファイルのパスを、現在のディレクトリからの相対パスで1行ずつ出す。
               --recursive では、同じ ADR は主な作業ツリーのものを優先して1行だけ出す。
               --status とは一緒に使えない。
```

## 不変条件

- I1: `--paths` の出力の各行は、現在のディレクトリから開けるファイルのパスであり、そのファイルはその ADR が対象として現れる worktree のものである。
- I2: `--recursive` を付けないとき、`--paths` の行の集合は、`--paths` を付けない行のパスを現在のディレクトリからの相対パスに変えたものの集合と同じで、順も同じである。
- I3: `--recursive` を付けるとき、一つのリポジトリの一つの ADR (リポジトリの根からの相対パスが同じもの) は、`--paths` の出力にちょうど一行だけある。
- I4: `--recursive` を付けるとき、`--paths` の出力の ADR の集合 (リポジトリの名前と、リポジトリの根からの相対パスの組) は、`--status` も `--paths` も付けない `--recursive` の出力のそれと同じである。
- I5: `--recursive` を付けるとき、主な作業ツリーに対象として現れる ADR の行は、主な作業ツリーのファイルを指す。
- I6: `--paths` の出力は、`--dir` の値にかかわらず、現在のディレクトリからの相対パスである。
- I7: `--paths` を付けないときの出力と終了コードは、この ADR の前と変わらない。
- I8: `--paths` と `--status` を一緒に付けるか、`--paths` を二つ以上付けると、標準出力は空で、終了コードは64である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 対象の ADR が無い | 空の出力、終了コード0 | I1, I2 |
| リポジトリの根で `proposed --paths`、提案中の ADR が一つ | `docs/adr/<名前>.md` の一行 | I1, I2 |
| リポジトリの `src/` で `proposed --paths` | `../docs/adr/<名前>.md` | I1, I2 |
| 同じ ADR が主な作業ツリーと worktree の両方にある (`--recursive`) | 主な作業ツリーのファイルの一行 | I3, I5 |
| ADR が worktree にだけある (`--recursive`) | その worktree のファイルの一行 | I1, I3, I4 |
| ADR が二つの worktree にだけあり、ステータスが違う (`list --recursive --paths`) | worktree のパスがバイト順で最初のもののファイルの一行 | I3 |
| 基準のディレクトリの外の worktree にだけある ADR | `..` を使ったパス | I1 |
| `--recursive --dir sub` で、現在のディレクトリは `sub` の親 | 現在のディレクトリからの相対パス (`sub/...`) | I6 |
| `--paths --status` | 終了コード64 | I8 |
| `--paths --paths` | 終了コード64 | I8 |
| 現在のディレクトリがシンボリックリンクの先 | 解いた先からの相対パスで、開ける | I1 |

## 受けいれ条件

- A1: `~/repositories/src/github.com/tett23` で `adr-guard proposed --recursive --paths | xargs bat` を動かすと、`adr-guard proposed --recursive` に出るすべての ADR が、ファイルが無いという誤りなく表示される。
- A2: リポジトリの `src/` などの下で `adr-guard proposed --paths | xargs bat` を動かすと、そのリポジトリの提案中の ADR が表示される。

## テスト設計

結合テストで、一時ディレクトリにリポジトリと worktree を作り、`adr-guard` を動かして確かめる。
テストの名前は、確かめる番号をつないだ `adr0035_i<番号>_..._<内容>` の形にする。

- `adr0035_i1_i2_paths_without_recursive` (`tests/` の一覧のテストに足す): 不変条件の表の上から3行。`src/` で動かすテストでは、出た各パスが現在のディレクトリから開けることも確かめる。
- `adr0035_i1_i3_i4_i5_recursive_selection` (`tests/recursive.rs`): 表の4行目から7行目。出た各パスについて、ファイルがあり、その中身のステータスがサブコマンドの対象であることを確かめる。
- `adr0035_i6_dir_does_not_change_base` (`tests/recursive.rs`): 表の `--recursive --dir sub` の行。
- `adr0035_i1_symlinked_current_directory`: 表の最後の行。
- `adr0035_i8_invalid_arguments`: `--paths --status` と `--paths --paths` が終了コード64になること。
- I7: 既存の一覧のテストを変えずに通す。

A1 と A2 は、実装の後に手で確かめる。

## トレードオフ

一つの ADR を一行にするので、worktree ごとに中身が違っても、一つのファイルしか読めない。
主な作業ツリーを優先するのは、多くの場合そこが既定のブランチの内容で、ほかの worktree より読む前提に合うからである。
worktree ごとの違いを見たいときは、`--paths` を付けずに `--status` で見る。

相対パスは、現在のディレクトリから離れた worktree (`/private/tmp` の下など) では `../../..` の長い列になる。
絶対パスのほうが読みやすいが、指示者は現在のディレクトリからの相対パスを選んだ。

## 参考文献

なし

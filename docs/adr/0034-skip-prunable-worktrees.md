# ADR 0034: `--recursive` で、git が片付けてよいとした worktree を黙って飛ばす

Status: accepted-pending

## 文脈

[ADR 0033](0033-list-adrs-across-repositories.md) は、`list`、`proposed`、`unimplemented` に `--recursive` を足し、見つけたリポジトリのすべての worktree の ADR をまとめて一覧すると決めた。
[ADR 0033](0033-list-adrs-across-repositories.md) は、ある worktree で ADR を列挙できなければ、標準エラーに `<サブコマンド>: <worktree のパス>: ADRを列挙できませんでした` を出し、最後に終了コード1で終わると決めた。

しかし、この報告の多くは、使い終わって中身だけが残った worktree から出る。
たとえば、一時ディレクトリに作った worktree の `.git` ファイルが消えると、git はその worktree を登録したまま、ディレクトリだけが残る。
指示者は、この種の行は出さなくてよいと決めた。
こうした worktree には読むべき ADR が無く、毎回の報告と終了コード1は、本当の失敗を見つけにくくする。

そのため、git が片付けてよいと判定した worktree は、報告せずに飛ばす。

## 調査した事項

2026-12-14 に `~/repositories/src/github.com/tett23` で adr-guard 0.13.1 の `adr-guard proposed --recursive` を動かすと、標準エラーに次の2行が出た。

```text
proposed: /private/tmp/claude-501/s/020389780792/scratchpad/skk-probe: ADRを列挙できませんでした
proposed: /private/tmp/claude-501/s/020389780792/scratchpad/wt: ADRを列挙できませんでした
```

どちらも aleph リポジトリの worktree として登録されていた。
`git worktree list --porcelain` は、この二つの項目に次の行を付けていた。

```text
prunable gitdir file points to non-existent location
```

手元の git は `git version 2.56.0` だった。
`prunable` の行を出さない古い git では、何も飛ばさず、今までどおり報告する。

二つのディレクトリはどちらも残っていたが、`.git` ファイルが無く、`git -C <ディレクトリ> rev-parse HEAD` は `fatal: not a git repository` で失敗した。

`src/recursive.rs` は、`git worktree list --porcelain` の項目のうち、bare のものとディレクトリの無いもの (`!worktree.bare && worktree.path.is_dir()`) を除いている。
ディレクトリが残っている上の二つは除かれず、ADR の列挙に失敗して報告される。

git の文書は、`git worktree list --porcelain` の `prunable` の行を、`git worktree prune` で片付けられる worktree に付けると説明している。
その後に理由が続くことがある。

## 実装すること

`--recursive` で worktree を読むとき、`git worktree list --porcelain` の項目に、`prunable` と一致する行か `prunable ` (後ろに空白) で始まる行があれば、その worktree を飛ばす。
`prunable` の後に続く理由の文面には依らない。
飛ばした worktree については、標準エラーに何も出さず、終了コードを1にしない。
bare の worktree とディレクトリの無い worktree を除く今の規則は変えない。

この変更は、[ADR 0033](0033-list-adrs-across-repositories.md) の「失敗」の節の、worktree で ADR を列挙できなければ報告して終了コード1にするという規定を、`prunable` の worktree について変える。
`prunable` でない worktree で ADR を列挙できなければ、今までどおり報告して終了コード1にする。

`docs/specifications.md` の `--recursive` の項目の、行を作る worktree の説明に、`prunable` のものを除くことを書き、この ADR へのリンクを付ける。

## 実装しないこと

- `git worktree prune` を動かすなど、worktree を片付けること。adr-guard は読むだけにする。
- `prunable` でない worktree の失敗の報告を抑えること。
- `--recursive` を付けないときの振る舞いを変えること。
- `prunable` の後に続く理由で、飛ばすかどうかを分けること。

## 不変条件

- I1: `git worktree list --porcelain` の項目に、`prunable` と一致する行か `prunable ` で始まる行がある worktree について、標準エラーに行は出ない。
- I2: `prunable` の worktree だけが ADR を列挙できない場合、終了コードは0である。
- I3: `prunable` の worktree を除いた、ほかの worktree の行は、`prunable` の worktree が無いときと同じに出る。
- I4: `prunable` でない worktree で ADR を列挙できなければ、標準エラーに `<サブコマンド>: <worktree のパス>: ADRを列挙できませんでした` が出て、終了コードは1である。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `prunable` の worktree が無い | 今までと同じ出力、終了コード0 | I3 |
| ディレクトリが残り `.git` ファイルが無い worktree が一つ | 標準エラーは空、終了コード0、ほかの行は出る | I1, I2, I3 |
| 上の worktree が二つ | 標準エラーは空、終了コード0 | I1, I2 |
| `prunable` の worktree と、`prunable` でなく列挙に失敗する worktree | 後者だけ報告、終了コード1 | I1, I4 |
| ディレクトリの無い worktree | 今までと同じく飛ばす | I3 |

## 受けいれ条件

- A1: `~/repositories/src/github.com/tett23` で `adr-guard proposed --recursive` を動かすと、上の2行が標準エラーに出ず、終了コードが0である (ほかに失敗が無いとき)。

## テスト設計

`tests/recursive.rs` に、テストを足す。
一時ディレクトリにリポジトリと worktree を作り、worktree の `.git` ファイルを消して `prunable` にする。
テストの名前は `adr0034_i1_i2_i3_prunable_worktree_is_skipped` と `adr0034_i1_i4_other_failures_are_reported` とする。
後者では、`prunable` の worktree と、[ADR 0033](0033-list-adrs-across-repositories.md) のテストと同じ壊れたリポジトリを並べ、壊れたリポジトリの報告だけが出ることを確かめる。

[ADR 0033](0033-list-adrs-across-repositories.md) のテスト (`recursive_broken_repository_is_reported` を含む `tests/recursive.rs` の既存のテスト) は変えずに通す。

A1 は、メンテナーの手元の worktree の状態に依るので、実装の後に手で確かめる。振る舞いの正は、上の自動テストとする。

## トレードオフ

`prunable` の worktree に、まだ読みたい ADR が残っていても一覧に出ない。
しかし、git がその worktree を壊れたものと判定している時点で、adr-guard もその中の ADR を git で列挙できないので、失うものは報告の行だけである。

ディレクトリが残っていて `.git` が無いことを adr-guard が自分で調べる方法もある。
しかし、git が `prunable` と判定する条件はほかにもあり、git の判定に合わせるほうが、git の振る舞いとずれない。

## 参考文献

- git-worktree の `--porcelain` の形式: https://git-scm.com/docs/git-worktree#_porcelain_format

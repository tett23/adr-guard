# ADR 0036: trace で前後の ADR を両方向と深さ指定でたどる

Status: accepted-pending

## 文脈

修正や仕様変更の ADR を読むときは、その ADR が何を変え、その後にどの ADR に変えられたかの両方を一度に確かめたいことがある。
[ADR 0023](0023-trace-amendments.md) の `trace` は起点から次の ADR へ進む向きだけをたどり、[ADR 0030](0030-trace-amendments-in-reverse.md) の `trace --reverse` は起点から前の ADR へさかのぼる向きだけをたどる。
[ADR 0031](0031-list-implementation-context.md) の `context` は前後両方向をたどるが、7 列の TSV だけを出し、枝線で構造を見る木や深さを絞った取得はできない。

そのため、修正前後の関係を一つの木や一覧として得るには `trace` に両方向をたどる指定と深さの上限の指定が要る。
本 ADR では `trace` に `--both` と `--depth <N>` を追加し、前の ADR と次の ADR をツリーやリストで取得できるようにする。

## 調査した事項

[src/trace.rs](../../src/trace.rs) の `walk` と `render` は、開始パス `start` から `reverse` の真偽値に応じて片方向だけを深さ優先でたどる。
`render` のグラフ形式は、`Step` の `later_siblings` と `last` を使って `├── `、`└── `、`│   `、`    ` を出力し、リスト形式は `root` 行の後に 6 列 TSV の `edge` 行を出力する。

[src/main.rs](../../src/main.rs) の `parse_args` は `trace` に対して `--graph`、`--list`、`--reverse` だけを受け付け、値を取るオプションを扱っていない。
一方、`parse_listing_args` は `list`、`proposed`、`unimplemented` で `--depth <N>` を受け付けており、`--` で始まる値や 0 以上の整数でない値、重複指定を引数の誤り（終了コード 64）としている。

[docs/specifications.md](../specifications.md) は、`trace` の `--list`（既定）と `--graph`、逆方向の `<-` と順方向の `->` の表示、および循環や索引エラー時に標準出力を空にして終了コード 1 を返すことを定めている。

## 実装すること

`adr-guard trace` に `--both` と `--depth <N>` を追加する。

### 両方向をたどる `--both`

`--both` は、起点から逆方向（前の ADR）と順方向（次の ADR）の両方を起点から独立にたどり、結果をまとめて出力する。
逆方向で見つけた ADR から順方向へたどり直すことと、順方向で見つけた ADR から逆方向へさかのぼり直すことはしない。
`--reverse` と `--both` は同時に指定できない。

探索の順序は、逆方向を先、順方向を後とする。
逆方向の辺は [ADR 0030](0030-trace-amendments-in-reverse.md) に従って参照元のリポジトリ相対パスの昇順（同じ参照元内ではステータス行の出現順）でたどり、順方向の辺は [ADR 0023](0023-trace-amendments.md) と [ADR 0025](0025-extend-canonical-status-amendments.md) に従ってステータス行の出現順でたどる。
`seen`（既出 ADR 集合）と `ancestors`（循環検出用の祖先集合）は逆方向と順方向でそれぞれ独立に持つ。

`--both` と `--list`（省略時の既定）を組み合わせたときは、先頭に `root` 行を 1 行だけ置き、続けて逆方向でたどった `edge` 行、次に順方向でたどった `edge` 行を 6 列 TSV で出力する。
`edge` 行の各列の意味、エスケープ、レコード末尾は従来の `trace --list` と同じである。

`--both` と `--graph` を組み合わせたときは、1 行目に起点パスを置き、その下に逆方向の部分木（`<-`）、続けて順方向の部分木（`->`）を展開する。
起点直下の枝線（`├── ` か `└── `）と 2 段目以降の祖先縦線（`│   ` か `    `）は、逆方向の直下の辺と順方向の直下の辺を合わせた並びに対して決める。
そのため、逆方向と順方向の両方に辺があるときは、逆方向の最後の直接の辺にも `├── ` と `│   ` を付け、順方向の最後の直接の辺に `└── ` を付ける。

### 深さを制限する `--depth <N>`

`--depth <N>` は起点からたどる辺の最大段数を `N`（0 以上の整数）に制限する。
`--depth` は順方向（オプションなし）、`--reverse`、`--both` のいずれとも併用できる。

深さは起点の節点を 0 とし、直接の辺を 1 段目、その先の辺を 2 段目と数える。
深さが `N` に達した節点からは、次の辺を展開しない。
したがって `--depth 0` では `root` 行（グラフ形式では起点パスの 1 行）だけを出し、辺は出力しない。
`--depth 1` では起点の直接の前の ADR（`--reverse` / `--both`）と起点自身の直接の変更辺（順方向 / `--both`）だけを出力する。
起点自身の注記だけの変更と外部 URL への変更は深さ 1 の辺として出力する。

### 索引と循環と引数の検査

`--reverse` または `--both` を指定したときは、`--depth 0` を含め、作業ツリー全体のステータス行から逆引きの索引を作る。
起点が一覧にない場合、シンボリックリンクを経由する場合、索引を作れない場合は、理由を標準エラーに出し、標準出力を空にして終了コード 1 を返す。
到達範囲（`--depth` を指定したときは制限内の範囲）で順方向の状態、参照解決、または循環の規則に違反する場合も同様とする。

引数の誤りは終了コード 64 とし、使い方の 1 行を標準エラーに出して標準出力を空にする。
誤りになる組み合わせは次のとおりである。

- `--reverse` と `--both` の同時指定
- `--list` と `--graph` の同時指定
- 同じオプション（`--reverse`、`--both`、`--list`、`--graph`、`--depth`）の 2 回以上の指定
- `--depth` の値が無い、値が `--` で始まる、または 0 以上の整数として解釈できない
- 位置引数のパスが 1 つでない、または未知のオプションがある

## 実装しないこと

- 逆方向で見つけた兄弟枝へ順方向で折り返す全連結成分の探索（`context` と同じく起点基準の前後探索に限る）。
- `context` サブコマンドへの `--graph` や `--depth` の追加。
- 本文のリンクや Git 履歴からの前後関係の推測。

## CLI の呼び出しとヘルプ

```sh
adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>
adr-guard trace --both --graph docs/adr/0003-c.md
adr-guard trace --both --depth 1 --list docs/adr/0003-c.md
```

`--both --graph` の出力例（`0003-c.md` に前の ADR `0001-a.md` と `0000-init.md`、次の ADR `0005-e.md` がある場合）は次のとおりである。

```text
docs/adr/0003-c.md
├── 入力 <- docs/adr/0001-a.md
│   └── 初期 <- docs/adr/0000-init.md
└── 出力 -> docs/adr/0005-e.md
```

`adr-guard --help` の `trace` の説明と `usage:` を次のように更新する。

```text
usage: adr-guard <...|trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>|...>
```

```text
  adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>
    指定したADRから修正先をたどる。既定と --list は種別、元のパス、修正先、部分名、変更の種類、注記の
    6列のTSVを出力する。--graph は変更部分と修正先を枝線で表示する。URL の修正先と注記はたどらない。
    --reverse    指定ADRから、それを修正先とする元のADRへさかのぼる。
    --both       指定ADRから元のADRと修正先のADRの両方向をたどる（--reverse とは併用できない）。
    --depth <N>  起点からたどる最大段数を0以上の整数で指定する。0なら起点だけを出す。
    参照切れや循環は終了コード1で報告する。逆引き用の索引を作れない場合も終了コード1にする。
```

## 不変条件

- I1: `--both` の辺の集合と順序は、逆方向（`--reverse`）の辺列のあとに順方向の辺列を並べたものと一致し、`root` 行は先頭に 1 行だけ出力される。
- I2: `--both --graph` の各行の枝線プレフィックスは、逆方向の直接の子と順方向の直接の子を合わせた根直下の子の並びに沿って木構造の法則どおりに付く。
- I3: `--depth N` を指定したとき、出力されるすべての辺は起点から深さ `1..=N` の範囲にあり、起点が一覧に無いか索引または到達範囲の検査が失敗したときは終了コード 1 で標準出力が空になる。
- I4: `--both` と `--depth` を指定しないときの既存の `trace`（順方向と `--reverse`）の出力と終了コードは変わらない。

| 入力 | 期待結果 | 不変条件 |
| --- | --- | --- |
| `--both --graph` で前後に辺がある起点 | 先頭に起点行、逆方向が `├── ... <-`、順方向が `└── ... ->` で 1 つの木になる | I1, I2 |
| `--both --list` で前後に辺がある起点 | 先頭に `root` 行 1 行、続いて逆方向の `edge` 行、次に順方向の `edge` 行が出る | I1 |
| `--both` で前だけ、または後だけの起点 | それぞれ `trace --reverse`、または `trace` と同じ辺列と枝線になる | I1, I2 |
| `--depth 0` | `root` 行（`--graph` は起点 1 行）のみ。索引または起点のエラー時は終了コード 1 で空出力 | I3 |
| `--both --depth 1` で多段チェーンの起点 | 直接の前の辺と直接の次の辺（注記と URL を含む）だけを出力する | I1, I3 |
| `--depth 1` で `A -> A`（自己参照） | 到達範囲の循環として終了コード 1、標準出力は空 | I3 |
| `--reverse --both`、または `--depth -1`、`--depth --graph`、`--depth` 値なし | 標準エラーに `usage:` を出し、終了コード 64 | I4 |

## 受けいれ条件

- A1: 修正や仕様変更の ADR を起点に、`trace --both --graph` と `trace --both --list` で前後の ADR をツリーとリストとして取得でき、`--depth 1` で直前・直後の ADR だけを取得できる。
- A2: 既存の `trace` テストがすべて通り、`--help`、README、[docs/specifications.md](../specifications.md) に `--both` と `--depth <N>` を反映する。

## テスト設計

[tests/trace.rs](../../tests/trace.rs) に以下の結合テストを追加し、実装前に失敗させる。

- `adr0036_i1_i2_both_graph_and_list`: 多段の前後チェーン（分岐、合流、注記、外部 URL を含む）に対し、`--both --graph` と `--both --list` の出力をバイト単位で確かめる。片側のみの起点で `--reverse` や順方向と一致することも確かめる。
- `adr0036_i3_depth_limits_and_zero`: `--depth 0`、`--depth 1`、`--depth 2` を順方向、`--reverse`、`--both` それぞれで確かめ、多段先の先の辺が出ないこと、`--depth 0` でも壊れた索引や存在しない起点では終了コード 1 かつ標準出力が空になること、自己参照は `--depth 1` で循環エラーになることを確かめる。
- `adr0036_i4_invalid_arguments`: `--reverse --both`、オプション重複、`--depth` の値欠落、`--` 始まり、非数値、負数が終了コード 64 かつ標準出力が空になることを確かめる。
- `adr0036_a2_help_mentions_both_and_depth`: `--help` に `--both` と `--depth` の説明が含まれることを確かめる。
- I4 / A2: 既存の `tests/trace.rs`、`tests/context.rs`、`tests/hooks.rs` を再実行して通ることを確かめる。

## トレードオフ

`context` に `--graph` を足す案と比べ、`trace` に `--both` と `--depth <N>` を足す方法は、既存の `--list` / `--graph` の仕様と `list --recursive --depth` のオプション名をそのまま流用でき、コマンド同士の責務（`trace` は辺の経路、`context` は実装対象の関連 ADR 一覧）が分かれたまま保たれる。

一方で、起点が同じでも逆方向から見つけた別の枝の先に伸びる別の修正先（兄弟の分岐）は `--both` に含まれない。
これを含めると木ではなく一般の無向連結成分になり、起点を根とした親子表示と意味が合わなくなるため、実装しないこととした。

## 参考文献

- [ADR 0023](0023-trace-amendments.md)
- [ADR 0025](0025-extend-canonical-status-amendments.md)
- [ADR 0030](0030-trace-amendments-in-reverse.md)
- [ADR 0031](0031-list-implementation-context.md)
- [ADR 0033](0033-list-adrs-across-repositories.md)

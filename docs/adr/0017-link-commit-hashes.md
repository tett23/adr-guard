# ADR 0017: `links --commits` で、文書の中のコミットハッシュをGitHubのコミットへのリンクにする

Status: accepted-pending

## 文脈

ADR、仕様、README、リリースノートの下書きでは、変更を行ったコミットを `9317dab` のように短いハッシュで書くことがある。
ユーザーの全体の規則でも、リリースノートの各変更にはコミット（またはプルリクエスト）を添えることになっている。

GitHubの画面では、Issueやプルリクエストの本文のハッシュは自動でリンクになるが、リポジトリの中の `.md` のファイルのハッシュはリンクにならない。
読み手は、ハッシュを手でコピーして検索するか、URLを組み立てる必要がある。

ADRの参照（`ADR 0001`）は、`adr-guard links --fix` でリンクに置きかえられる（[ADR 0009](0009-require-links-for-adr-references.md)）。
コミットハッシュも同じ仕組みでリンクにできれば、手でURLを書く手間と書き誤りを減らせる。

ただし、コミットハッシュの検出はADRの参照より誤りやすい（英数字の並びがたまたま16進数の語になる、別のリポジトリのハッシュを書いている、など）。
また、既存のリポジトリでは、リンクの無いハッシュが多く残っている。
既定の `links` でハッシュも検査すると、`links` を実行しているCI（composite actionの既定）が一斉に失敗する。
そこで、コミットハッシュの検査と修正は、オプションを付けたときだけ行う。

コミット済みのADRにリンクを付ける変更は、v0.8.2 から `--allow-links` で許可される（[ADR 0015](0015-allow-link-changes.md)）。
そのため、コミット済みのADRのハッシュをリンクにしてコミットするのに、新しい許可のオプションは要らない。

## 実装すること

### コミットハッシュの検出

- 7文字以上40文字以下の、小文字の16進数（`0-9`、`a-f`）の並びを、コミットハッシュの候補とする。
  - 前後が英数字、`_`、`-`、`/`、`.`、`#`、`@` のいずれかに続く場合は候補としない（`v0.8.3`、`a-b-c`、パスやURLの一部、UUID、`#123`、`user@host` など）。
  - 大文字を含む並び（`DEADBEEF`）は候補としない。`git` の出力するハッシュは小文字のため。
- 次の箇所にある候補は対象外とする（[ADR 0009](0009-require-links-for-adr-references.md) のADRの参照と同じ箇所に加え、URLの中）。
  - フェンスで囲んだコードブロックの中
  - インラインのコードの中
  - リンクのテキストの中と、リンク先（`[9317dab](...)`、`[...](https://.../commit/9317dab)`）
  - 自動リンク（`<https://...>`）の中
  - 本文のURL（空白で区切った語のうち、`http://` か `https://` で始まるもの）の中
  - リンクの参照定義の行（`[1]: https://...`）
- 候補のうち、リポジトリのコミットを一意に指すものだけをコミットハッシュとする。
  - `git cat-file --batch-check` に `<候補>^{commit}` を1行ずつ与え、`commit` と答えたもの（ちょうど1つのコミットに解決したもの）を採る。
  - 見つからない候補（ほかのリポジトリのハッシュ、16進数の語）と、短すぎて複数のオブジェクトに当たる候補は、エラーにも修正の対象にもしない。

### リンク先

- リンクは `[<元の文字列>](https://github.com/<owner>/<repo>/commit/<40文字のハッシュ>)` とする。リンクのテキストは書かれていたとおり（短いハッシュなら短いまま）にし、リンク先には解決した完全なハッシュを使う。
- `<owner>/<repo>` は、リモート `origin` のURL（`git remote get-url origin`）から求める。次の形を認める。
  - `git@github.com:<owner>/<repo>.git`、`git@github.com:<owner>/<repo>`
  - `ssh://git@github.com/<owner>/<repo>.git`
  - `https://github.com/<owner>/<repo>.git`、`https://github.com/<owner>/<repo>`
- `origin` が無い場合と、GitHub（`github.com`）のURLでない場合は、`links: origin が GitHub のリポジトリではありません` を標準エラーに表示し、終了コード1で終わる（`--commits` を付けたときだけ）。

### `adr-guard links [--fix [--include-committed]] [--commits]`

- `--commits` を付けると、`links` はADRの参照に加えて、リンクの無いコミットハッシュを検査する。
  - `--commits` を付けない場合の挙動は変えない（コミットハッシュは検査も修正もしない）。
- リンクの無いコミットハッシュは、`<パス>:<行>: コミット <元の文字列> にリンクがありません` の形で1件ずつ標準エラーに表示する。
- `--fix --commits` は、ADRの参照と同じ規則（コミット済みのADRと記録は `--include-committed` を付けたときだけ）で、コミットハッシュもリンクに置きかえる。
  - 書きかえたファイルごとの表示は、ADRの参照とコミットハッシュを合わせた件数で `<パス>: <件数>件の参照をリンクにしました` とする。
- 終了コードと最後の案内は、ADRの参照とコミットハッシュを合わせて判定する（従来どおり。残っていれば1）。案内に、コミットハッシュは `--commits` を付けて修正することを加える。
- オプションの位置は自由（`links --commits --fix` と `links --fix --commits` は同じ）。`--commits` を2回付けた場合は終了コード64。
- 使い方の1行の `links [--fix [--include-committed]]` を `links [--fix [--include-committed]] [--commits]` に変える。

### `pre-commit`、`check-range`、composite action

- `pre-commit` のリンクの検査（[ADR 0009](0009-require-links-for-adr-references.md)）は変えない。コミットハッシュは検査しない。
- composite actionの入力は変えない。CIでコミットハッシュを検査したい場合は、使う側のワークフローで `adr-guard links --commits` を実行する。

### `--help`、README、仕様

- `--help` の `links` に `--commits` を加え、検出の規則（7〜40文字の小文字の16進数、リポジトリのコミットに一意に解決するもの）、リンク先の形、`origin` が GitHub である必要を書く。例に `adr-guard links --fix --commits` を加える。
- README と `docs/specifications.md` に、`--commits` を記載する。

### リリース

- オプションの追加であり、既定の挙動（`links`、`pre-commit`、`check-range`、action）は変わらない。リリースの版は、リリースのときに決める。
- 採択のとき、[ADR 0009](0009-require-links-for-adr-references.md) のステータスの変更の配列に、この ADR を補足 (`"kind":"supplement"`) として足す。

## 実装しないこと

- 既定の `links`、`pre-commit`、composite action でのコミットハッシュの検査。既存のリポジトリのCIを壊さないため、オプションで明示したときだけ行う。
- GitHub 以外のホスティング（GitLab、GitHub Enterprise Server など）のURL。`origin` 以外のリモートを選ぶオプション。必要になったらADRで追加する。
- ほかのリポジトリのコミット（`owner/repo@9317dab` など）の解決。
- 大文字の16進数、6文字以下の短いハッシュ。
- コミット以外のオブジェクト（タグ、ツリー）へのリンク。
- プルリクエストやIssueの番号（`#123`）のリンク。
- リンク済みのコミットのリンク先が正しいかの検査。
- コミットハッシュのリンクだけの変更を許可する専用のオプション。`--allow-links` で許可される（[ADR 0015](0015-allow-link-changes.md)）。

## テスト設計

### 既存のテスト

既存のテストは変えずにすべて通す。`--commits` を付けない `links` の出力と終了コードは変わらない。

### 単体テスト

候補の検出（リポジトリでの解決の前）：

- `9317dab`、`9317dab4c2`、40文字のハッシュを候補とする。
- 文中の候補：`コミット 9317dab で`、`（9317dab）`、`9317dab、de440cd` から、それぞれの候補を位置とともに取り出す。
- 次は候補としない：`931dab`（6文字）、41文字の並び、`9317DAB`、`v0.8.3`、`a-9317dab`、`9317dab-x`、`src/9317dab`、`9317dab.md`、`#9317dab`、`x@9317dab`、`x9317dab`、`9317dabx`、UUID（`123e4567-e89b-12d3-a456-426614174000`）。
- 次の箇所の候補は取り出さない：フェンスの中、インラインのコード、`[9317dab](x)`、`[x](https://github.com/o/r/commit/9317dab)`、`<https://x/9317dab>`、`https://x/commit/9317dab`、`[1]: https://x/9317dab`。

置きかえ：

- 解決したハッシュを `[<元の文字列>](https://github.com/o/r/commit/<完全なハッシュ>)` に置きかえる。1行に複数あればすべて置きかえる。
- 解決しない候補は残す。
- ADRの参照とコミットハッシュが同じ行にあれば、両方を置きかえる。改行（`\r\n`）を保つ。

リモートのURL：

- 上に挙げた5つの形から `o/r` を求める。`https://gitlab.com/o/r.git`、`git@example.com:o/r.git`、空の文字列からは求めない。

### 結合テスト

コミットを2つ作った一時リポジトリ（`origin` を `git@github.com:o/r.git` にする）で、1つ目のコミットの短いハッシュを書いた文書（README、未コミットのADR、コミット済みのADR）を置いて、次を確かめる。

- `links`（`--commits` なし）：コミットハッシュを報告せず、終了コード0（ADRの参照が無ければ）。
- `links --commits`：コミットハッシュを `<パス>:<行>: コミット <ハッシュ> にリンクがありません` で報告して終了コード1。存在しないハッシュ（`abcdef1` など、解決しないもの）は報告しない。
- `links --fix --commits`：コミット済みのADR以外を書きかえ、リンク先が `https://github.com/o/r/commit/<完全なハッシュ>` である。コミット済みのADRに残れば `--include-committed` を案内して終了コード1。
- `links --fix --include-committed --commits` の後、`links --commits` が終了コード0。書きかえたコミット済みのADRを `pre-commit --allow-links` が許可し、`pre-commit` が拒否する。
- `links --commits --fix` と `links --fix --commits` が同じ結果になる。`links --commits --commits` は終了コード64。
- `origin` が無いリポジトリと、`origin` が `https://gitlab.com/o/r.git` のリポジトリで、`links --commits` が終了コード1で、`origin が GitHub のリポジトリではありません` を表示する。同じリポジトリで `links`（`--commits` なし）は従来どおり動く。
- `--help` の出力に `--commits` が含まれる。

### リリース

この ADR を含むリリースの後、ダウンロードしたバイナリで、このリポジトリの `docs/` に `adr-guard links --commits` をかけ、報告されたハッシュがこのリポジトリのコミットであることを確かめる。

## トレードオフ

- 候補をリポジトリのコミットに解決できたものに限るため、16進数の語や数字の並び（日付の `20261013` など）を誤ってリンクにすることはほぼ無い。ただし、短い候補がたまたまコミットの先頭に一致すれば、意図しないリンクになりうる。7文字以上に限ってこの可能性を小さくし、残りはプルリクエストのレビューで確かめる。
- 解決に `git cat-file` を使うため、`--commits` の検査はリポジトリの履歴に依る。浅いクローン（CIの `fetch-depth: 1` など）では、古いコミットのハッシュが解決できず、リンクの無いハッシュとして報告されない。CIで使う場合は `fetch-depth: 0` でチェックアウトする。
- ほかのリポジトリのハッシュは解決できないため、報告も修正もされない。ほかのリポジトリのコミットへは、手でリンクを書く。
- リンク先を `origin` のGitHubに決めるため、フォークで作業していると、フォークのURLへのリンクになる。上流のURLにしたい場合は、`origin` を上流にして実行する。
- リンクのテキストを短いハッシュのまま残し、リンク先に完全なハッシュを使う。文面は短く保ち、リンク先は短いハッシュが将来曖昧になっても壊れないようにする。
- 既定では検査しないため、`--commits` を付けずに運用するリポジトリでは、リンクの無いハッシュが増えても気づかない。既存のCIを壊さないことを優先する。

## 参考文献

- GitHub Docs, "Autolinked references and URLs": https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/autolinked-references-and-urls
- Git documentation, "git-cat-file": https://git-scm.com/docs/git-cat-file
- Git documentation, "gitrevisions"（`<rev>^{commit}`）: https://git-scm.com/docs/gitrevisions

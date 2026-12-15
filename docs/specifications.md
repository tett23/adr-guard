# 仕様

## adr-guard

コミット済みのADRを変更できないようにするツール（[ADR 0001](adr/0001-standalone-adr-guard.md)、[0002](adr/0002-module-adr-directories.md)）。ステータスの行の変更とADRの参照のリンクだけの変更は、オプションで許可する（[ADR 0009](adr/0009-require-links-for-adr-references.md)、[0010](adr/0010-allow-status-option.md)）。
[tett23/send-to-kindle](https://github.com/tett23/send-to-kindle) の `tools/adr-guard` から、履歴ごと独立させた。

### 規則

- 対象は、リポジトリのルートからの相対パスに次のどちらかを含むファイル（[ADR 0002](adr/0002-module-adr-directories.md)、[0011](adr/0011-nested-adr-directories.md)）。`adr/` より下の深さは問わない。
  - `docs/adr/`
  - `docs/<モジュール>/adr/`。`<モジュール>` は空でない1つのパス要素（`/` を含まない）。モノレポでモジュールごとにADRを分ける場合に使う。
- 上の `adr` の代わりに、`adrs`、`decisions`、`decision` の名前も使える（[ADR 0014](adr/0014-directory-name-variants.md)）。例：`docs/adrs/`、`docs/decisions/`、`docs/server/adrs/`、`packages/server/docs/decisions/`。名前は完全に一致するものだけで、`docs/adr-old/`、`docs/architecture/`、`docs/decided/`、大文字の `docs/Decisions/`、`docs/ADR/` は対象外。
- 上の `docs/adr/` と `docs/<モジュール>/adr/` は、どの深さにあってもよい。`docs` より前の要素（`packages/server/` など）は空でなければ名前を問わない（[ADR 0011](adr/0011-nested-adr-directories.md)）。例：`packages/server/docs/adr/`、`apps/web/docs/api/adr/`、`src/docs/server/adr/`。
- `docs/a/b/adr/` のような2段以上のモジュールと、`packages/server/adr/` のように `docs` を挟まない場所は対象外。
- ステータスの行は、行頭が `ステータス:` か `Status:`（見出しの大文字・小文字は区別し、コロンは半角）の行とする（[ADR 0012](adr/0012-status-line-and-status-adt.md)）。`- Status:`、`* Status:`、`status:`、全角のコロン、行頭の空白は認めない。
- ADRはステータスの行をちょうど1つ持つ。ステータスの行が無いADRは `<パス>: ステータスの行がありません（ステータス: または Status: で始まる行が要ります）`、2つ以上あるADRは2つ目以降の行ごとに `<パス>:<行>: ステータスの行が2つ以上あります（最初は<行>行目）` を違反とする。`pre-commit`（初回を含むステージされた追加・変更のADR）と `check-status` で検査する。`ADR_GUARD_ALLOW` はこの違反を許可しない。
- 新規ADRは `Status: proposed` で一度コミットする。採択して実装を待つ場合は `accepted-pending`、採択または実装完了は `accepted`、却下は `rejected`、取り下げは `discarded`、廃止は `deprecated` を使う。修正時は `Status: superseded [{"part":null,"by":["docs/adr/0002-example.md"]}]` のように部分名と修正先パスを書く。 実装を待つADRが修正を受けたときは `superseded-pending` を使う。変更には、種類 `kind`（`replace`（既定）、`supplement`（補足）、`note`（修正先のない注記））と注記 `note` を付けられる。修正先には、リポジトリのルートからのパスのほか、別のリポジトリなどの `https://` の URL を書ける。URL は存在を確かめず、たどらない（[ADR 0025](adr/0025-extend-canonical-status-amendments.md)）。すべての新形式トークン（8 種類）の後ろには半角空白 1 つを挟んで改行を含まない単一の JSON オブジェクト `{...}` で依存先 ADR を記録できる（[ADR 0038](adr/0038-status-line-dependencies-and-deps-command.md)）。単純状態は `{"depends":[...]}`（`"depends"` 必須、1 件以上のパスまたは `https://` URL）、`superseded` と `superseded-pending` は `{"changes":[...],"depends":[...]}`（`"changes"` 必須、`"depends"` 省略可）の形式とし、空の `{}` や `[]`、余分なキー、重複キー、不正なパスは構文エラーとする。予約接頭辞（`superseded [`、`superseded-pending [` および 8 トークンに半角空白と `{` が続く接頭辞）で構文エラーの行は旧形式に読み替えず `Unknown` とする。`"depends"` は状態遷移と直交し、同一状態の `"depends"` 追加・変更・削除は `Unchanged` として許可される。初回コミットを含め、pre-commit と check-range は状態遷移を検査する。違反は書き換えの許可オプションやトレーラーでも終了コード1になる（[ADR 0022](adr/0022-status-transitions.md)）。
- 旧形式はそのまま読み取れる。ステータス行を書き換える際は新形式を使う。移行するには対象リポジトリのルートで adr-guard のソースにある `scripts/migrate-adr-status --dry-run` を実行して差分を確認し、`scripts/migrate-adr-status --write` で適用する。引数なしは使い方の誤りになる。どちらのモードも全ADRを調べ、移行できないADRを1件ずつ表示し、最後に `移行できる: N件、移行済み: K件、移行できない: M件` を標準エラーに表示する。移行できないADRが1件でもあれば終了コード1で終わり、`--write` でも何も書き込まない（[ADR 0024](adr/0024-migration-dry-run-and-error-count.md)）。スクリプトは `採択（未実装）→…` を `superseded-pending` に、URL のリンク先を URL の修正先に移す。補足と注記は移さないので、手で新形式に書く（[ADR 0025](adr/0025-extend-canonical-status-amendments.md)）。
- 移行スクリプトは、最後でない参照の後ろから次の参照の前までが区切りでなく `、`、`,`、`。`、閉じ括弧のどれでも始まらない行と、参照で区切った部分名のどれかで開き括弧と閉じ括弧の数が合わない行を、`<パス>:<行>: 部分名を決められません: 参照の後ろに部分名の続きがあります` か `…: 括弧が部分名をまたぎます` と報告し、移行できない ADR として数える。pre-commit と `check-range` の旧形式の読み方は変えない（[ADR 0028](adr/0028-fix-legacy-part-names.md)）。
- 旧形式のステータスの値（コロンより後ろの、前後の空白を除いた元の値）は、次の状態として解釈する。日本語は先頭の一致、英語は大文字と小文字を区別せずキーワードの直後が英数字でないときに当たる。どれにも当たらない値は `Unknown` とし、違反にはしない。
  - `提案…`、`Proposed`：Proposed
  - `採択` に0個以上の空白と `→` が続くもの、`Superseded…`：Superseded（後ろの「変わった部分」と変更したADRの番号を解析する。分類には影響しない）
    - `→` の後ろの参照は、`ADR NNNN` の形（リンクの中と外）、リンクの文字に `ADR NNNN` を含まずリンク先のファイル名が `<4桁の数字>-` で始まるリンク（番号はリンク先のもの。リンクの文字の中の、前後が数字でない4桁の数字がリンク先の番号と違えば `ADR <番号> のリンク先 <リンク先> の番号が違います` のエラー）、`→` の直後に区切って並べた裸の番号の3つ。裸の番号は文書のディレクトリと祖先のADRのディレクトリから番号の一致するADRを探す（[ADR 0026](adr/0026-read-more-legacy-references.md)）。
    - 参照を行の中の順に変更へ分ける。部分名は前の参照の後から参照の前までの文字列から、前後の空白、先頭の `、`、`,`、`。`、末尾の `→` と `は` を除いたもの。参照は、リンクの中ならリンクの文字の始まりから、リンクの外なら `ADR` の直前の修飾子（半角の空白1つをはさんだ、英数字で始まる `A-Z`、`a-z`、`0-9`、`.`、`_`、`/`、`-` の続き）の始まりから始まる（[ADR 0028](adr/0028-fix-legacy-part-names.md)）。二つの参照のあいだが `、`、`,`、`と`、`および`（前後の空白を除く）だけなら、同じ変更の修正先に加える。
    - 最後の参照の後ろは、空か閉じ括弧だけなら捨て、前後の括弧を除いて `は` で終われば修正先の抜け（`修正先の番号がありません`）とし、それ以外は注記とする。注記は旧形式と新形式の比較に使わず、移行スクリプトが最後の変更の `note` に入れる。
  - `採択` の直後に開き括弧（`（` か `(`）、`未実装`、閉じ括弧（`）` か `)`）が続くもの、`Accepted (not implemented)`（`Accepted` の後の半角の空白は1つあってもなくてもよく、括弧の揺れも同じ）：AcceptedNotImplemented（[ADR 0016](adr/0016-accepted-not-implemented-status.md)）。Superseded と Accepted より先に判定する。
  - `採択…`、`Accepted`：Accepted
  - `置換…`：Superseded。`置換` の後ろの前後の空白、先頭の `→`、先頭の開き括弧とそれに対応する閉じ括弧を除いてから、`採択→` の後ろと同じ規則で変更を読む（[ADR 0027](adr/0027-read-legacy-replaced-status.md)）
  - `却下…`、`Rejected`：Rejected
  - `破棄…`、`Discarded`：Discarded
  - `廃止…`、`Deprecated`：Deprecated
- コミット済みのADRの変更、削除、リネームを違反とする。新規追加は許可する。
- 変更は、`pre-commit`、`check-range`、`claude-hook`、`codex-hook` のオプションで許可できる。変更の前後の内容に次の処理を施してから比較し、一致すれば許可する。どちらも付けなければ、前後がまったく同じときだけ許可する。
  - `--allow-status`（[ADR 0010](adr/0010-allow-status-option.md)、[0012](adr/0012-status-line-and-status-adt.md)）：ステータスの行（`ステータス:` と `Status:` で始まるすべての行）を取り除く。値と見出しの変更、ステータスの行が無かったADRへの追加、ステータスの行の位置の変更が許可される。`claude-hook` と `codex-hook` も受け付ける。
  - `--allow-links`（[ADR 0009](adr/0009-require-links-for-adr-references.md)、[0015](adr/0015-allow-link-changes.md)）：下記のとおり、リンクに関する違いを取り除く。`claude-hook` と `codex-hook` は受け付けない。
- 違反のメッセージは、`--allow-status` があれば `コミット済みのADRはステータスの行以外を変更できません: <パス>`、なければ `コミット済みのADRは変更できません（ステータスの行の変更は --allow-status で許可できます）: <パス>`。
- 監査や計測の記録も保護する（[ADR 0013](adr/0013-protect-audit-and-benchmark-records.md)）。
  - 記録は、ADRのパスと同じ形で `<名前>` が `audit`、`audits`、`benchmarks`、`benchmark` のいずれかのディレクトリ（どの深さの `docs/<名前>/`、`docs/<モジュール>/<名前>/`）以下の、すべてのファイル（[ADR 0014](adr/0014-directory-name-variants.md)）。大文字の `docs/Benchmarks/` などは対象外。
  - コミット済みの記録の変更、削除、リネームを違反とする。新規追加は許可する。`--allow-status` と `--allow-links` は記録には効かない。
  - 違反のメッセージは `コミット済みの記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/）は変更できません: <パス>` と `コミット済みの記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/）は削除・移動できません: <パス>`。記録の違反があれば、案内に `記録を直す場合は、新しい記録を作成してください。` を加える。
  - `pre-commit`、`check-range`、`claude-hook`、`codex-hook` で検査する。`claude-hook` と `codex-hook` では、コミット済みの記録の内容を変える編集を終了コード2で拒否する。
  - `links --fix` は、コミット済みの記録をコミット済みのADRと同じく既定では書きかえず、`--include-committed` で書きかえたときは `<パス>: コミット済みの記録です。コミットには ADR-Guard-Allow のトレーラーが要ります` を表示する。
- 意図してADRや記録を書きかえる場合は、次の方法で違反を許可する（[ADR 0008](adr/0008-allow-intentional-adr-rewrites.md)、[0013](adr/0013-protect-audit-and-benchmark-records.md)）。
  - `check-range`：コミットメッセージのトレーラー（最後の段落）に `ADR-Guard-Allow: <理由>` があるコミットでは、ADRと記録の変更・削除・リネームを違反としない。キーの大文字と小文字は区別しない。理由（前後の空白を除いた値）が空なら許可しない。許可したときは `check-range: <コミット>: ADR-Guard-Allow により許可しました: <理由>` を標準エラーに表示する。許可はトレーラーを付けたコミットだけに及ぶ。
  - `pre-commit`：環境変数 `ADR_GUARD_ALLOW` の値（前後の空白を除いたもの）が空でなければ、違反があっても成功し、`pre-commit: ADR_GUARD_ALLOW により許可しました: <値>` を標準エラーに表示する。
  - `claude-hook` と `codex-hook` には、環境変数やトレーラーによる許可の手段がない。
  - トレーラーは緊急用であり、リンクを付ける・外す・リンク先を直す変更には `--allow-links` を使う。
- `pre-commit` と `check-range` に `--allow-links` を付けると、コミット済みのADRの変更のうち、リンクだけが異なる変更を許可する（[ADR 0009](adr/0009-require-links-for-adr-references.md)、[0015](adr/0015-allow-link-changes.md)）。変更の前後で、次の処理をしてから比較する（`--allow-status` があれば、さらにステータスの行を取り除く）。
  - インラインのリンク `[テキスト](リンク先)` と参照形式のリンク `[テキスト][ラベル]` を、ADRの参照かどうかによらず、テキストだけに置きかえる。
  - 画像（直前が `!` のもの）は、`![代替テキスト](リンク先)` を `![代替テキスト]()` に、`![代替テキスト][ラベル]` を `![代替テキスト][]` に置きかえる。画像の追加・削除は許可されない。
  - リンクの参照定義の行（行頭から3つまでの空白、`[ラベル]:`、…）を行ごと取り除く。
  - フェンスで囲んだコードブロックとインラインのコードの中は変えない。自動リンク（`<URL>`）と本文のURLは本文として扱う。
- 文書（`.md`）の中のADRの参照にはリンクが要る（[ADR 0009](adr/0009-require-links-for-adr-references.md)）。
  - 参照は `ADR` と半角の空白と4桁の数字（前後が英数字でないもの）。`、` か `,`（後ろに空白があってもよい）で区切って続く4桁の数字も参照とする。
  - フェンスで囲んだコードブロック、インラインのコード（同じ数の `` ` `` の並びで囲んだ部分）、リンク（インラインと参照形式）の中と、ADR自身の番号は対象外。
  - 参照先は、文書のディレクトリから上にたどった各祖先 `<祖先>`（ルートを含み、`docs` の要素を含むものを除く）について、近い順に、文書が `<祖先>/docs/<モジュール>/` 以下（`<モジュール>` はADRのディレクトリの名前以外）なら `<祖先>/docs/<モジュール>/<名前>/`、続けて `<祖先>/docs/<名前>/` から、ファイル名が `<番号>-` で始まる `.md` がちょうど1つあるものを探す（[ADR 0011](adr/0011-nested-adr-directories.md)）。`<名前>` は `adr`、`adrs`、`decisions`、`decision` の順に並べる。同じ祖先の複数のディレクトリに同じ番号のADRがあれば、先に並ぶものを参照先とする（[ADR 0014](adr/0014-directory-name-variants.md)）。見つからない番号は検査しない。
  - リンクは `[ADR <番号>](<文書のディレクトリからの相対パス>)`、続く番号は `[<番号>](<相対パス>)`。
- ADRの参照の前に付けた修飾子（`golem-driver ADR 0015`、`docs/adr ADR 0187`）は、参照先のディレクトリを決める（[ADR 0019](adr/0019-module-qualified-adr-references.md)）。
  - 修飾子は、`ADR` の直前に半角の空白1つをはさんで置かれた語。語は `A-Z`、`a-z`、`0-9`、`.`、`_`、`/`、`-` の最も長い続きで、英数字で始まる。`/` を含めばディレクトリの修飾子、含まずに `-` を含めば名前の修飾子とする。どちらも含まない語は、その名前のモジュールのADRのディレクトリがあるときだけ名前の修飾子とする。リンクのテキストの先頭の `<語> ADR <番号>` も同じ。
  - ADRのディレクトリは、作業ツリーにADR（`<4桁の数字>-` で始まる `.md`）が1つ以上あるディレクトリ。名前の修飾子 `<名前>` は、文書の各祖先（近い順）の `<祖先>/docs/<名前>/<ADRのディレクトリの名前>` のうち最初にあるもの。ディレクトリの修飾子 `<パス>` は、先頭の `./` と末尾の `/` を除いたリポジトリのルートからのパスで、それ自身がADRのディレクトリならそれ、そうでなければ `<パス>/<ADRのディレクトリの名前>` のうち最初にあるもの。
  - そのディレクトリの直下の `<番号>-*.md` がちょうど1つなら参照先とする。文書による候補の順は使わない。参照先が文書自身なら対象外。列挙の続く番号は最初の番号の修飾子で解決する。
  - リンクの無い参照は、`<修飾子> ADR <番号>` 全体をリンクのテキストにする（`[golem-driver ADR 0015](../golem-driver/adr/0015-vertical-dashes.md)`）。報告は `<修飾子> ADR <番号> にリンクがありません`。
  - 参照先が無ければリンクにせず、`<修飾子> ADR <番号>: <修飾子> のADRのディレクトリがありません`、`…: <ディレクトリ> に ADR <番号> がありません`、`…: <ディレクトリ> に ADR <番号> が2つ以上あります` のどれかを誤りとして報告する。`--fix` でも直さない。
  - すでにリンクがあるもの（`[<修飾子> ADR <番号>](…)`、`<修飾子> [ADR <番号>](…)`、それらに区切りで続く `[<番号>](…)`）は、リンク先（URL を除く。`#` 以降を除いて文書のディレクトリから解決する）を参照先と比べる。違えば `<修飾子> ADR <番号> のリンク先 <リンク先> は、<参照先> ではありません`、同じでも修飾子がリンクの外にあれば `<修飾子> ADR <番号> の修飾子がリンクの外にあります` を報告する。`--fix` は `[<修飾子> ADR <番号>](<参照先への相対パス><#以降>)` に書きかえる。修飾子の無いリンクは検査しない。
- シンボリックリンクの `.md`（作業ツリーではパスそのものがシンボリックリンクのもの、インデックスではモードが `120000` のもの）は、`links`（`--fix` を含む）と `fix` と pre-commit hook のADRの参照の検査と、`renumber` のリンクの書きかえと警告の対象にしない。参照先を探すADRの一覧からは除かない（[ADR 0020](adr/0020-skip-symlinked-documents.md)）。

### サブコマンド

- オプションは、サブコマンドの後ろならどの位置に置いてもよい。同じオプションを2回付けた場合や、受け付けないオプションを付けた場合は引数の誤りとする。
- 引数なしで `adr-guard` を起動したときは、1行目にバージョン（`adr-guard <Cargo.toml の version>`）、続けて概要、`使い方:`、登録済み全サブコマンドの一覧（別名がある場合は併記）、および `adr-guard help` 系の案内を標準出力に表示し、標準エラーを空にして終了コード0で終わる（[ADR 0041](adr/0041-no-args-command-overview.md)）。
- 引数が1つ以上あり、かつ次のいずれでもなければ、使い方の1行（`usage: adr-guard <pre-commit [--allow-status] [--allow-links] [--allow-renumber] [--ai]|claude-hook [--allow-status] [--ai]|codex-hook [--allow-status] [--ai]|check-range [--allow-status] [--allow-links] [--allow-renumber] [--ai] <base> <head>|trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>|context [--ai] <path>|deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]|list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|links [--fix [--include-committed]] [--commits] [--ai]|fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]|check-status [--ai]|check-numbers [--ai]|renumber [--dry-run] [--ai]|--version [--ai]|help [<subcommand>] [--human|--ai]>`）を標準エラーに表示して終了コード64で終わる。`--version` に余分な引数が付いた場合、`help` に未知のサブコマンドや2つ以上の位置引数・`--human` と `--ai` の併用が付いた場合、`--help` や `-h` を指定した場合、ほかのサブコマンドに `--human` を付けた場合、同じオプションを2回以上付けた場合、`list`、`proposed`、`unimplemented`、`deps` に受け付けない引数が付いた場合（`--dir`、`--depth` を `--recursive` なしで付けた、`--scope` と `--recursive` を一緒に付けた、`deps` で `<path>` と `--unimplemented`／`--scope` を併用した、`<path>` なしで `--graph`／`--reverse`／`--both`／`--depth` を付けた、値を取るオプションの値が無いか `--` で始まる、`--depth` の値が0以上の整数でない、`--paths` と `--status` を一緒に付けたを含む。[ADR 0033](adr/0033-list-adrs-across-repositories.md)、[ADR 0035](adr/0035-paths-relative-to-current-directory.md)、[ADR 0037](adr/0037-ai-json-output-and-help-format.md)、[ADR 0038](adr/0038-status-line-dependencies-and-deps-command.md)、[ADR 0040](adr/0040-help-subcommand.md)）も同じ。
- `adr-guard --version [--ai]`、`adr-guard -V [--ai]`（[ADR 0003](adr/0003-version-and-help-options.md)、[0037](adr/0037-ai-json-output-and-help-format.md)）
  - `adr-guard <Cargo.toml の version>` の1行を標準出力に表示し、終了コード0で終わる。`--ai` を付けたときは `name` と `version` を持つ JSON を返す。
- `adr-guard help [<subcommand>] [--human|--ai]`（[ADR 0037](adr/0037-ai-json-output-and-help-format.md)、[0040](adr/0040-help-subcommand.md)）
  - `<subcommand>` を省略し、オプション無指定または `--human` を指定したときは全体ヘルプ（1行目に `--version` と同じ行、続けて概要と、各サブコマンドとオプションの説明）を標準出力に表示し、終了コード0で終わる。
  - `<subcommand>` を省略して `--ai` を指定したときは `name`、`version`、`summary`、`concepts`、`exit_codes`、`subcommands`（全17コマンドの `name`、`aliases`、`usage`、`description`、`options`、`positionals`、`exit_codes`）を含む JSON を標準出力に出力し、標準エラーを空にして終了コード0で終わる。
  - `<subcommand>` に登録済みサブコマンド名または別名 `-V` を指定したときは、そのサブコマンドだけの個別ヘルプ（`--human` 時はバージョン行に続けて呼び出し構文・説明・位置引数・オプション・終了コード、`--ai` 時は `name`、`version`、`subcommand` オブジェクトを持つ 1 行 JSON）を出力し、終了コード0で終わる。`-V` を指定した場合は `--version` と同じ内容を返す。
  - 廃止した `--help` と `-h` の指定、未知のサブコマンド名、2つ以上の位置引数、`--human` と `--ai` の併用や重複は引数の誤り（終了コード64）とする。
- `adr-guard pre-commit [--allow-status] [--allow-links]`
  - ステージされたADRの変更のうち、HEADに存在するファイルについて、HEADとインデックスの内容を比較する。HEADがない（初回コミット）なら、追加したADRを空のツリーと比較する。
  - ステージされた追加・変更の `.md` のファイルの、インデックスの内容にリンクの無いADRの参照か、修飾子の付いた参照の誤り（[ADR 0019](adr/0019-module-qualified-adr-references.md)）があれば違反とする。参照先の解決には作業ツリーのADRを使う。`ADR_GUARD_ALLOW` はこの違反を許可しない（[ADR 0009](adr/0009-require-links-for-adr-references.md)）。
  - 違反があれば、`pre-commit: ` で始まるメッセージを表示して終了コード1で終わる。
- `adr-guard claude-hook [--allow-status]`
  - Claude CodeのPreToolUse hookとして、標準入力のJSONを読む。Write・Edit・MultiEditを対象とする。
  - 対象ファイルがADRで、かつHEADに存在する場合、ツール実行後の内容を計算してHEADと比較する。違反があれば終了コード2で終わる。
  - それ以外（JSONを読めない、gitリポジトリでない、対象外のファイルなど）は終了コード0で終わる。
- `adr-guard codex-hook [--allow-status]`（[ADR 0021](adr/0021-codex-hook.md)）
  - CodexのPreToolUse hookとして、標準入力のJSONを読む。`tool_name` が `apply_patch` か `Bash` のものを対象とし、`tool_input.command` の中のパッチを読む。パッチは、前後の空白を除くと `*** Begin Patch` になる最初の行から、`*** End Patch` になる次の行まで（ヒアドキュメントで包まれたものも読む）。
  - パッチのパスは、JSON の `cwd`（無ければ現在のディレクトリ）からの相対パスか絶対パスとして解決する。リポジトリのルートは `cwd` で `git rev-parse --show-toplevel` を実行して求める。
  - パッチのハンクごとに、パスがコミット済みのADRか記録（HEADに存在するもの）なら次のとおり判定する。
    - `*** Add File:`：新しい内容をHEADと比べる。ADRは上の比べ方（`--allow-status` があればステータスの行を除く）、記録はまったく同じときだけ許可する。
    - `*** Delete File:`：拒否する。`*** Move to:` のある `*** Update File:` は、元か移動先がコミット済みなら拒否する。
    - `*** Move to:` の無い `*** Update File:`：消す行（`-`）と足す行（`+`）で判定する。ADRで `--allow-status` があれば、それらがすべてステータスの行のとき許可する。それ以外は、消す行も足す行も無いときだけ許可する。パッチを当てた後の内容は計算しない。
  - 違反があれば、違反ごとのメッセージ（`claude-hook` と `pre-commit` と同じ文）と案内を標準エラーに表示して終了コード2で終わる。それ以外（JSONを読めない、対象外のツール、パッチが無いか `*** End Patch` で終わらない、gitリポジトリでないなど）は終了コード0で終わる。
- `adr-guard check-range [--allow-status] [--allow-links] <base> <head>`
  - `<base>..<head>` のマージ以外の各コミットを、親コミットとの差分で検査する。
  - `<base>` がコミットとして存在しなければ、`<head>` から辿れるすべてのコミットを検査する。
  - 違反したコミットとファイルをすべて表示し、1件でもあれば終了コード1で終わる。
- `adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>`（[ADR 0023](adr/0023-trace-amendments.md)、[0030](adr/0030-trace-amendments-in-reverse.md)、[0036](adr/0036-trace-both-directions-and-depth.md)）
  - 作業ツリー内の起点からステータス行の修正先を記載順に深さ優先でたどる。パス引数は絶対または呼び出し元からの相対パスで指定し、出力のパスはリポジトリルートからの相対パスとする。
  - 既定の `--list` はヘッダーなしの6列TSVで種別、元のパス、修正先のパス、部分名、変更の種類（`replace`、`supplement`、`note`）、注記を出す。起点は `root` で第三列にそのパスを置き、第五列と第六列を空にする。修正先ごとに `edge` を出し、注記の種類の変更は第三列を空にした `edge` を1行出す。合流先の子は一度だけ展開する（[ADR 0025](adr/0025-extend-canonical-status-amendments.md)）。
  - `superseded` と `superseded-pending` のADRの修正先を展開する。URL の修正先は葉とし、展開しない。
  - `--graph` は枝線で親子関係を描き、合流先に `[表示済み]` を付ける。補足には ` (補足)`、置換の注記には ` (<注記>)` を付け、注記の種類は `<部分名>: <注記>` と表示する。両形式でフィールド内のバックスラッシュ、タブ、CR、LF はエスケープする。
  - 正常時は終了コード0とする。到達範囲の循環、参照先の欠落や曖昧さ、読み込みや構文のエラーは標準エラーに出し、標準出力を空にして1で終わる。オプションの併用や重複、引数の過不足、`--depth` の値欠落や `--` 始まりや0以上の整数でない値は64で終わる。
  - `--reverse` は起点を修正先とするADRへさかのぼる（[ADR 0030](adr/0030-trace-amendments-in-reverse.md)）。`--list` と `--graph` のどちらとも併用できる。ローカルの置換・補足を、参照元のルートからの相対パスの昇順で深さ優先にたどる。同じ参照元と修正先の間の辺は、ステータス行に現れる順で出力する。合流先は一度だけ展開する。
  - `--both` は起点から逆方向と順方向をそれぞれ独立にたどり、逆方向を先、順方向を後に出力する（[ADR 0036](adr/0036-trace-both-directions-and-depth.md)）。`--reverse` とは併用できない。`--list` では `root` 行を先頭に1行だけ出し、`--graph` では逆方向の直下の辺と順方向の直下の辺を合わせた並びに対して枝線（`├── `、`└── `）と後続の縦線（`│   `、`    `）を決める。
  - `--depth <N>` は起点からたどる最大段数を0以上の整数で制限する（[ADR 0036](adr/0036-trace-both-directions-and-depth.md)）。順方向、`--reverse`、`--both` のいずれとも併用でき、深さ `N` の節点から先は展開しない。`--depth 0` では起点だけを出すが、起点と（`--reverse` と `--both` では）逆引き索引と構文の検査は行う。
  - 逆引きのTSVでも第2列は元のパス、第3列は修正先とする。`--graph` では逆にたどった辺を `部分名 <- 元のADR` と表示し、補足、注記、合流先の表示は順方向に従う。
  - 逆引きと `--both` は作業ツリー全体のステータス行から索引を作る。読み込み、構文、ローカルの修正先の解決に失敗した場合は標準出力を空にして終了コード1にする。循環を調べる範囲は各方向の到達範囲（`--depth` 指定時は制限内の範囲）に限る。
- `adr-guard context <path>`（[ADR 0031](adr/0031-list-implementation-context.md)）
  - パスは `trace` と同じ規則で解決する。起点から順方向と逆方向を別々にたどり、到達したローカルADRと変更を出す。逆方向で見つけたADRを起点とする順方向の探索は行わない。一覧に載るADRの注記と外部URLへの変更を含める。外部URLは取得しない。
  - ヘッダーなしの7列TSVで、種別、リポジトリ相対パス、正規化したステータス、修正先、部分名、変更の種類、注記を順に出す。フィールドのエスケープとLFのレコード末尾は `trace --list` と同じである。
  - 最初に起点の `root` 行を出し、ほかのローカルADRの `adr` 行をパスの昇順で続ける。いずれも第4列以降は空欄である。ステータスは既存の新形式の小文字の値を使い、旧形式の未知の値は `unknown` とする。
  - その後に `edge` 行を、変更を記録した元のパス、変更の出現順、修正先の出現順で出す。第3列は空欄である。注記だけの変更は修正先を空欄にする。同じローカルADRや同じ位置の辺は到達経路にかかわらず一度だけ出す。
  - 検査に成功すると終了コード0を返す。索引を作れなかった場合、各方向の到達範囲に循環がある場合、起点が対象外の場合は理由を標準エラーに出し、標準出力を空にして終了コード1を返す。引数の誤りは終了コード64とする。
- `adr-guard deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]`（[ADR 0038](adr/0038-status-line-dependencies-and-deps-command.md)）
  - ステータス行の `depends` から依存関係をたどり、依存順（依存先が先、依存元が後）や依存グラフを表示する。
  - `<path>` を指定した場合、起点の解決と `--reverse`・`--both`・`--depth <N>` の規則は `trace` と同じで、既定の表示形式は `--list` とする。`--unimplemented` と `--scope` は併用できない。
  - `<path>` を省略した場合、作業ツリー全体を対象とし（`--unimplemented` で実装待ちのみ、`--scope` でディレクトリ絞り込み）、既定の表示形式は `--order` とする。`--list` も指定できるが、`--graph`、`--reverse`、`--both`、`--depth` は指定できない。
  - `--list` は 3 列 TSV（`種別\t依存元\t依存先`）で出力する。`<path>` 指定時は先頭に `root\t\t<start>` 行を置き、続けて `edge` 行を出す（`--both` 時は逆方向を先、順方向を後に出す）。`<path>` 省略時は対象 ADR を依存元とする `edge` 行のみをパス昇順（同じ依存元内は記載順）に出す。
  - `--graph` は `trace --graph` と同じ枝線を使い、順方向の辺を `-> <依存先>`、逆方向の辺を `<- <依存元>`、合流先に ` [表示済み]` を付けて表示する。外部 URL は葉とする。
  - `--order` は対象となるローカル ADR（外部 URL を除く）を依存先が先、依存元が後になるトポロジカル順（辞書順最小優先の Kahn 法）で 1 行に 1 パスずつ出力する。`--reverse` や `--both` でも「依存元が依存先より後」になる向きで整列する。`<path>` 省略時に外部 ADR への依存がある場合は、外部 ADR の存在と完結性・無循環を確認したうえで対象集合内の ADR だけを出力する。
  - 構文エラー、読込エラー、シンボリックリンク、ローカル依存先の不存在、または到達範囲の循環がある場合は理由を標準エラーに出し（`--ai` 時はエラー JSON を標準出力に出し）、終了コード 1 を返す。引数の誤りは終了コード 64 とする。
- `adr-guard list [--status|--paths]`（[ADR 0005](adr/0005-list-and-proposed-subcommands.md)、[0007](adr/0007-list-status-option.md)、[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）
  - 作業ツリーにあるすべてのADRのパスを、1行に1つずつ標準出力に出力し、終了コード0で終わる。
  - `--status` では、`<ステータス><タブ><パス>` の形で出力する。ステータスは元の値のまま。ステータスの行が無いか2つ以上あるADRはステータスを空にする（行はタブで始まる）。
  - `--paths` では、対象のADRのファイルのパスを、現在のディレクトリからの相対パスで1行に一つずつ出す（[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）。`--status` とは一緒に使えず、二つ以上付けても終了コード64。相対パスは、現在のディレクトリ（シンボリックリンクを解いたもの）から、worktree の根（シンボリックリンクを解いたもの）にリポジトリの根からのパスを足したファイルへの相対パスで、`..` を使い、`./` は付けない。ファイル自体のシンボリックリンクは解かない。
- `adr-guard proposed [--status|--paths]`（[ADR 0005](adr/0005-list-and-proposed-subcommands.md)、[0006](adr/0006-proposed-status-option.md)、[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）
  - 作業ツリーにあるADRのうち、ステータスが提案のもののパスを、1行に1つずつ標準出力に出力し、終了コード0で終わる。
  - `--status` では、`<ステータス><タブ><パス>` の形で出力する。
  - `--paths` では、対象のADRのファイルのパスを、現在のディレクトリからの相対パスで1行に一つずつ出す（[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）。`--status` とは一緒に使えず、二つ以上付けても終了コード64。相対パスは、現在のディレクトリ（シンボリックリンクを解いたもの）から、worktree の根（シンボリックリンクを解いたもの）にリポジトリの根からのパスを足したファイルへの相対パスで、`..` を使い、`./` は付けない。ファイル自体のシンボリックリンクは解かない。
  - ステータスの行がちょうど1つあり、その状態が Proposed のADRを対象とする（[ADR 0012](adr/0012-status-line-and-status-adt.md)）。
- `adr-guard list|proposed|unimplemented --recursive [--dir <ディレクトリ>] [--depth <N>]`（[ADR 0033](adr/0033-list-adrs-across-repositories.md)、[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）
  - 基準のディレクトリ（`--dir`、省けば現在のディレクトリ。シンボリックリンクならその先）から、ディレクトリを深さ優先で辿り、中に `.git`（ディレクトリかファイル）があるディレクトリをリポジトリの根として見つける。根の中と `.git` には入らず、基準のディレクトリより下のシンボリックリンクは辿らない。`--depth <N>` では、深さ（基準のディレクトリが0）が `N` のディレクトリの中は読まない。基準のディレクトリの祖先は調べない。
  - 見つけた根は、`git rev-parse --path-format=absolute --git-common-dir` の実体の絶対パスが同じなら一つのリポジトリとする。各リポジトリの `git worktree list --porcelain` の worktree（bare、ディレクトリの無いもの、`prunable` の行が付くものを除く。[ADR 0034](adr/0034-skip-prunable-worktrees.md)）で、`--recursive` なしと同じ規則で行を作り、まったく同じ行を一つにまとめる。
  - 出力は `<リポジトリの名前><タブ><--recursive なしの行>`。名前は、主な作業ツリー（最初の項目。bare でなく、ディレクトリがあるもの）が基準のディレクトリの下ならその相対パス、そうでなければ見つけた根の相対パスのうちバイト順で最初のもの。基準のディレクトリ自身は `.`。行は名前のバイト順、リポジトリの中ではパス、次にステータスのバイト順に並べる。
  - `--paths` を付けると、行は `<リポジトリの名前><タブ>` を付けず、(リポジトリの名前, リポジトリの根からの ADR のパス) ごとに一行だけ、現在のディレクトリからの相対パスで出す（`--dir` は相対パスの基準を変えない）。出すファイルは、主な作業ツリー（最初の項目。bare でなく、ディレクトリがあり、`prunable` でないもの）にその ADR が対象として現れればそのファイル、そうでなければ、対象として現れる worktree のうち、パス（シンボリックリンクを解いたもの）がバイト順で最初のもののファイル。「対象として現れる」は、その worktree で `--recursive` なしで同じサブコマンドを動かしたときにその ADR の行が出ること。行は名前のバイト順、次にリポジトリの根からのパスのバイト順に並べる。`--scope` との併用は引き続き終了コード64。
  - 基準のディレクトリが無いかディレクトリでなければ、`<サブコマンド>: <--dir の値>: ` と理由を出して終了コード1。根で `git rev-parse` か `git worktree list` が失敗すれば `<サブコマンド>: <根>: リポジトリを読めませんでした`、worktree で ADR を列挙できなければ `<サブコマンド>: <worktree>: ADRを列挙できませんでした` を出してほかを続け、最後に終了コード1。失敗が無ければ、該当が無くても終了コード0。
- `adr-guard links [--fix [--include-committed]] [--commits]`（[ADR 0009](adr/0009-require-links-for-adr-references.md)、[ADR 0017](adr/0017-link-commit-hashes.md)）
  - 作業ツリーの `.md`（`list` と同じ列挙）にある、リンクの無いADRの参照を `<パス>:<行>: ADR <番号> にリンクがありません` の形で、修飾子の付いた参照の誤りを上の文で、標準エラーに表示する。1件でもあれば修正の方法を表示して終了コード1、無ければ終了コード0で終わる。
  - `--fix` では、コミット済みのADR（ADRのパスにあって `HEAD` に存在するもの）を除いて、参照をリンクに置きかえ、修飾子の付いたリンクを直す。直せない誤り（修飾子の参照先が無いもの）は報告し、終了コード1で終わる。コミット済みのADRに参照が残れば終了コード1で終わる。
  - `--include-committed`（`--fix` と一緒にだけ使える）では、コミット済みのADRも書きかえる。
  - `--commits`（[ADR 0017](adr/0017-link-commit-hashes.md)）を付けると、リンクの無いコミットハッシュも検査する。付けなければ検査も修正もしない。オプションの位置は自由で、2回付けると終了コード64。
    - 候補は、7〜40文字の小文字の16進数の並びで、前後が英数字、`_`、`-`、`/`、`.`、`#`、`@` でないもの。フェンスの中、インラインのコード、リンクのテキストとリンク先、自動リンク、`http://` か `https://` で始まる語、リンクの参照定義の行の中は対象外。`git cat-file --batch-check` に `<候補>^{commit}` を与え、`commit` と答えた（一意のコミットに解決した）ものだけをコミットハッシュとする。
    - `<パス>:<行>: コミット <ハッシュ> にリンクがありません` を標準エラーに表示する。`--fix` では `[<元の文字列>](https://github.com/<owner>/<repo>/commit/<完全なハッシュ>)` に置きかえる。コミット済みのADRと記録の扱いはADRの参照と同じ。書きかえたファイルごとの件数は、ADRの参照と合わせる。
    - `<owner>/<repo>` は `git remote get-url origin` から求める（`git@github.com:o/r(.git)`、`ssh://git@github.com/o/r.git`、`https://github.com/o/r(.git)`）。求められなければ `links: origin が GitHub のリポジトリではありません` を表示して終了コード1（`--commits` のときだけ）。
- `adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]`（[ADR 0039](adr/0039-fix-committed-adr-body-and-broken-links.md)）
  - 作業ツリーのすべての ADR（`.md` ファイル、シンボリックリンクを除く）を対象に、コミット済みか未コミットかを問わず本文のリンクを検査し、修正する。`--adr-links`、`--broken-links`、`--commits` のいずれも指定しない場合は、すべての項目を有効にする。
  - `--commits` を明示的に指定し、`origin` が GitHub リポジトリでない場合は `fix: origin が GitHub のリポジトリではありません` を出して終了コード 1 とする。項目オプション無指定で `origin` が GitHub でない場合は、エラーにせずコミットハッシュの検査と修正だけを省く。
  - `--adr-links` は [ADR 0009](adr/0009-require-links-for-adr-references.md) と [ADR 0019](adr/0019-module-qualified-adr-references.md) の規則を使い、リンクのない `ADR NNNN` のリンク化と修飾子付き誤リンクの修正を行い、解決できない修飾子参照を直せない問題として報告する。
  - `--broken-links` はコードブロック、インラインコード、参照定義を除いた本文中のインラインリンク（画像を含む）のうち、`#` 以降を除いた対象が空でなく、`http://`、`https://`、`mailto:` で始まらない相対パスまたはリポジトリ基準パスを検査する。対象が作業ツリーに存在しない場合、非画像の ADR 参照テキスト（`<修飾子> ADR <番号>`、`ADR <番号>`、または連続参照 `<番号>`）による一意解決、またはリンク先末尾のファイル名の一意一致で解決できれば元の `#` 以降を保って書き換え、解決できなければ `<パス>:<行>: リンク切れです: <元のリンク先>` を報告して直せない問題として残す。
  - `--commits` は [ADR 0017](adr/0017-link-commit-hashes.md) の規則で一意に解決するコミットハッシュを GitHub コミット URL へリンク化する。
  - 書き換えを行ったファイルごとに `<パス>: <件数>件を修正しました`（`--dry-run` ではファイルを書き換えずに `<パス>: <件数>件を修正予定です`）を標準エラーに出す。直せない問題が残らず実行失敗がなければ終了コード `0`、実行エラーまたは直せない問題が残った場合は `1`、引数誤りは `64` とする。
- `adr-guard check-status`（[ADR 0012](adr/0012-status-line-and-status-adt.md)、[ADR 0038](adr/0038-status-line-dependencies-and-deps-command.md)）
  - 作業ツリーのすべてのADR（`.md`）のステータス行がちょうど1つあるか、予約接頭辞（`Status: superseded [`、`Status: superseded-pending [` および 8 トークンに半角空白と `{` が続く行）が新形式の `changes` と `depends` の構文に従うかを検査し、違反を `check-status: ` に続けて標準エラーに表示する。違反があれば終了コード1、無ければ終了コード0で終わる。
- `adr-guard unimplemented [--status|--paths] [--scope <ディレクトリ>]`（[ADR 0016](adr/0016-accepted-not-implemented-status.md)、[ADR 0029](adr/0029-scope-unimplemented-adrs.md)、[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）
  - ステータスの行がちょうど1つあり、その状態が AcceptedNotImplemented か SupersededPending（[ADR 0025](adr/0025-extend-canonical-status-amendments.md)）のADRのパスを、1行に1つずつ標準出力に出力し、終了コード0で終わる。
  - `--status` では、`<ステータス><タブ><パス>` の形で出力する。ステータスは元の値のまま。
  - `--paths` では、対象のADRのファイルのパスを、現在のディレクトリからの相対パスで1行に一つずつ出す（[ADR 0035](adr/0035-paths-relative-to-current-directory.md)）。`--status` とは一緒に使えず、二つ以上付けても終了コード64。相対パスは、現在のディレクトリ（シンボリックリンクを解いたもの）から、worktree の根（シンボリックリンクを解いたもの）にリポジトリの根からのパスを足したファイルへの相対パスで、`..` を使い、`./` は付けない。ファイル自体のシンボリックリンクは解かない。
  - `--scope <ディレクトリ>` は呼び出し元からの相対パスか絶対パスで指定する。作業ツリー内の指定ディレクトリ以下にある ADR を、パスの構成要素で絞って従来と同じ順に出力する。`--status` と併用できる。
  - 範囲が存在しない、ディレクトリでない、シンボリックリンクを経由する、または作業ツリーの外にある場合は、対象と理由を標準エラーに出し、標準出力を空にして終了コード 1 とする。`--scope` の値がないか、オプションが重複する場合は終了コード 64 とする。有効な範囲に該当する ADR がない場合は、標準出力を空にして終了コード 0 とする。
- `adr-guard check-numbers`（[ADR 0018](adr/0018-repair-duplicate-adr-numbers.md)）
  - 作業ツリーの各ADRのディレクトリの直下にある、ファイル名が `<4桁の数字>-` で始まる `.md` のADRについて、同じディレクトリで同じ番号のものが2つ以上あれば重複とする。別のディレクトリの同じ番号は重複としない。
  - 重複ごとに `check-numbers: <ディレクトリ>: ADR <番号> が重複しています: <ファイル名>, <ファイル名>` を標準エラーに表示し、`adr-guard renumber で修復できます。` を表示して終了コード1で終わる。重複が無ければ終了コード0。pre-commit hookでは検査しない。
- `adr-guard renumber [--dry-run]`（[ADR 0018](adr/0018-repair-duplicate-adr-numbers.md)）
  - 重複した番号のADRのうち、`git log --diff-filter=A` で最初に追加されたコミットの時刻が最も早いもの（同じか未コミットならファイル名の昇順で先のもの）を残し、残りに、ディレクトリの最大の番号の次から順に番号を割り当てる。
  - ファイル名の番号を変え（`<名前>` の部分は変えない）、1行目が `# ADR <旧番号>:` ならその番号を変える。`git mv` はしない。
  - 作業ツリーの `.md`（記録を除く）のインラインのリンクのうち、リンク先（文書のディレクトリからの相対パス）が振りなおしたADRを指すものについて、リンク先のファイル名を変え、テキストが `ADR <旧番号>` か `<旧番号>` なら番号を変える。URLや絶対パスのリンク先は変えない。
  - 振りなおしの一覧（`<ディレクトリ>: <旧ファイル名> -> <新ファイル名>`）と、直した参照の件数を標準エラーに表示する。リンクの無い参照のうち、振りなおした旧番号で、そのディレクトリが参照先の候補になるものは、`<パス>:<行>: ADR <番号> はどちらのADRを指すか分からないため、直していません` を表示する。
  - `--dry-run` では、ファイルを変えずに一覧だけを表示する。重複が無ければ何もせずに終了コード0。
- `--allow-renumber`（`pre-commit` と `check-range`。[ADR 0018](adr/0018-repair-duplicate-adr-numbers.md)）
  - 削除されたADRと追加されたADRが同じディレクトリにあり、ファイル名の番号の後ろが同じで番号が違い、変更前の状態で削除されたADRの番号がそのディレクトリで重複しており、追加されたADRの内容がタイトルの行の番号を除いて削除されたADRの内容と同じ（`--allow-status`、`--allow-links` の正規化を含む）組を、番号の振りなおしとして違反にしない。
  - 同じ変更のほかのADRの変更では、リンクのテキストの番号のうち、振りなおした新しい番号を古い番号に読みかえてから比較する。
- `list` と `proposed` と `unimplemented` と `links` と `fix` と `check-status` と `check-numbers` と `renumber` で共通
  - 対象は、`git ls-files --cached --others --exclude-standard` で列挙される（追跡されているか、追跡されていないが無視もされていない）ファイルのうち、ADRのディレクトリ以下にあって拡張子が `.md` で、作業ツリーに存在するもの。未コミットのADRも含む。
  - パスはリポジトリのルートからの相対パスで、昇順に並べる。どのディレクトリで実行しても同じ出力になる。
  - 該当が無ければ何も出力せずに終了コード0、gitのリポジトリの外などファイルを列挙できなければ終了コード1で終わる。
- `--ai` オプション（全サブコマンド共通。[ADR 0037](adr/0037-ai-json-output-and-help-format.md)、[ADR 0040](adr/0040-help-subcommand.md)）
  - 全サブコマンド（`--version` と `help` を含む）に `--ai` を付けられる。引数の誤り（終了コード64）を除き、成功（0）、違反または失敗（1）、hook 拒否（2）のいずれでも、標準出力に単一の妥当な JSON オブジェクトを1行（末尾 LF）で出力し、標準エラーを空にする。
  - すべての JSON オブジェクトはトップレベルに `schema_version`（`1`）、`command`、`ok`（真偽値）を持つ。前提エラーや途中の読み書き失敗で結果データを組めない場合は `error` 文字列のみを添えて終了コード1で終わる。
  - `list`、`proposed`、`unimplemented` は `recursive`、`mode`（`"plain"`、`"status"`、`"paths"`）、`items` を持ち、`--recursive` 時は `errors` を加える（`errors` が1件以上あれば `ok` は `false` で終了コード1）。`--status` では `status`（ステータス行がちょうど1つなければ `null`）に加えて `"depends"`（文字列配列）を持つ。
  - `trace` は `direction`、`format`、`depth`、`root` と、`--list` 時は `edges`、`--graph` 時は `tree` を持つ。`context` は `root`（`path`、`status`、`depends`）、`adrs`（`path`、`status`、`depends` の配列）、`edges` を持つ。どちらも文字列値を TSV 用にエスケープせず生の値を入れる。
  - `deps` は `mode`（`"order"`、`"list"`、`"graph"`）、`direction`、`depth`、`root`、`unimplemented`、`scope` を持ち、`mode == "order"` では `items`（`path`、`status`、`depends`、`ready`、`blocked_by`）、`mode == "list"` では `edges`（`direction`、`depth`、`source`、`target`）、`mode == "graph"` では `tree`（`path`、`children`）を持つ。`ready` は到達可能なすべてのローカル依存先が `accepted`、`superseded`、`deprecated` のいずれかであるときに `true` となり、`blocked_by` にはそれ以外のローカル依存先のパスを昇順に重複なく入れる（[ADR 0038](adr/0038-status-line-dependencies-and-deps-command.md)）。
  - `links` は `fix`、`include_committed`、`commits`、`fixed_files`、`findings`、`advice` を持つ。`fix` は `dry_run`、`checks`（実行した項目名の部分列）、`updated_files`（`path`、`count`）、`unfixable`（`path`、`line`、`kind`（`"adr-link"` または `"broken-link"`）、`message`）を持つ（[ADR 0039](adr/0039-fix-committed-adr-body-and-broken-links.md)）。`check-status` は `violations` を持ち、`check-numbers` は `duplicates` と `advice` を持つ。`renumber` は `dry_run`、`renames`、`fixed_links`、`warnings` を持つ。
  - `pre-commit` は `allowed_by_env`、`adr_violations`、`link_findings`、`status_findings`、`advice` を持つ。`check-range` は `range`、`checked_commits`、`commits`、`advice` を持つ。`claude-hook` と `codex-hook` は `decision`（`"allow"` または `"deny"`）、`violations`、`advice` を持つ。

### 配布

- `v` で始まるタグのpushで、GitHubのリリースを作成する（`.github/workflows/release.yml`）。
  - タグが `v<Cargo.toml の version>` と一致しなければ失敗する。一致すれば `cargo test --locked` を実行してからビルドする。
  - ビルドしたバイナリの `--version` の出力が `adr-guard <タグからvを除いたもの>` と一致しなければ失敗する（[ADR 0003](adr/0003-version-and-help-options.md)）。
  - ターゲットは `aarch64-apple-darwin` と `x86_64-unknown-linux-gnu`。
  - 成果物はターゲットごとの `adr-guard-<タグ>-<ターゲット>.tar.gz`（中身はバイナリ、`LICENSE`、`README.md`）と `SHA256SUMS`。アーカイブを作ったあと、中身がそろっていることを確かめる。
  - `-` を含むタグはプレリリースとして作成する。
  - macOS向けのバイナリは、Apple Developer IDによる署名と公証を行わない。
- ソースからは `cargo install --git https://github.com/tett23/adr-guard --tag <タグ>` でインストールできる。

### composite action（`action.yml`）

- 入力は `base`、`head`（必須）と `version`、`allow-status`（既定は `false`）、`allow-links`（既定は `false`）、`links`（既定は `true`）、`check-status`（既定は `true`）、`check-numbers`（既定は `true`）、`allow-renumber`（既定は `false`）（任意）。
- `version` を省略すると、action自身の `Cargo.toml` のバージョン（`v<version>`）を使う。
- リリースから `x86_64-unknown-linux-gnu` のアーカイブと `SHA256SUMS` をダウンロードし、チェックサムを検証してから、ワークスペースで `adr-guard check-range <base> <head>` を実行する。`allow-status`、`allow-links` が `true` なら、それぞれ `--allow-status`、`--allow-links` を付ける。`links` が `true` なら、続けて `adr-guard links` を実行する（[ADR 0009](adr/0009-require-links-for-adr-references.md)）。`check-status` が `true` なら、続けて `adr-guard check-status` を実行する（[ADR 0012](adr/0012-status-line-and-status-adt.md)）。`check-numbers` が `true` なら、続けて `adr-guard check-numbers` を実行する。`allow-renumber` が `true` なら、`check-range` に `--allow-renumber` を付ける（[ADR 0018](adr/0018-repair-duplicate-adr-numbers.md)）。
- Linux（x86_64）以外のランナーではエラーにする。

## 開発プロセス

### ADR

- 実装の前に `docs/adr/` にADRを作成し、人間のレビューを経てからコミットする。
- コミット済みのADRはステータスの行を除いて変更できない（このリポジトリのhookとCIは `--allow-status --allow-links` で検査する）。仕様を変更する場合は新しいADRを作成する。
- このリポジトリでは、開発中の adr-guard 自身（`cargo run`）で、pre-commit hook、Claude Codeのhook（`.claude/settings.json`）、Codexのhook（`.codex/hooks.json`、[ADR 0021](adr/0021-codex-hook.md)）、CIで強制する。

### CI

- `main` へのpushとプルリクエストで、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` と、ADRの検査（`cargo run -- check-range --allow-status --allow-links`）、リンクの検査（`cargo run -- links`）、ステータスの行の検査（`cargo run -- check-status`）を実行する。

## 不明な挙動

利用する側のリポジトリで観察したが、原因を突き止めていない挙動をここに記録する。
再現の手順がわかったら、ADR を作成して直すか、仕様どおりであることをここに書く。

### `core.hooksPath` が絶対パスに書き換わる

- 観察した場所：tett23/golem（2026-10-15 から 2026-10-16）。一つのリポジトリに十を超える git worktree を作り、それぞれで並行してコミットした。
- 観察したこと：共有の `.git/config` の `core.hooksPath` を相対パスの `.githooks` にしておいたが、三回、元のチェックアウトの `.githooks` を指す絶対パスに書き換わっていた。
- 影響：元のチェックアウトは古いブランチにあり、その `.githooks/pre-commit` は `--allow-status` と `--allow-links` を持たない古いものだった。そのため、各 worktree のコミットが古いフックで検査され、ステータスの行の変更が拒否された。
- わかっていないこと：書き換えたのが adr-guard か、git か、worktree を作る道具か、それ以外かはわからない。golem のリポジトリの中のスクリプトと文書は、どれも相対パスの `git config core.hooksPath .githooks` だけを書いている。
- 回避：`git -c core.hooksPath=.githooks commit` で、その worktree のフックを指定してコミットした。

### pre-commit がマージのコミットのステータスの行の変更を拒否する

- 観察した場所：tett23/golem（2026-10-15 から 2026-10-16）、adr-guard 0.8.1、`exec adr-guard pre-commit --allow-status --allow-links`。
- 観察したこと：`origin/main` をブランチにマージし、`origin/main` の側でコミット済みの ADR のステータスの行が変わっているとき、マージのコミットが pre-commit で拒否されることがあった。複数の worktree で、別々に起きた。
- 再現しないこと：同じ状態で `adr-guard pre-commit --allow-status --allow-links` を手で実行すると、終了コードは 0 だった。同じ範囲を `adr-guard check-range` にかけても通った。フックに環境変数を書き出す行を一時的に足すと、同じコミットが通った。
- 推測：フックの中では `GIT_DIR` などが worktree の gitdir に設定される。上の `core.hooksPath` の書き換えで、古いフックが動いていた可能性もある。どちらも確かめていない。
- 回避：フックを飛ばさずに、マージをやり直すか、`git -c core.hooksPath=.githooks` でコミットした。

## 破棄したADR

なし

## 文書変更時の CI

ビルドやテストの入力に当たらない文書だけを変更したときは、CI でビルドとテストを省略する。文書、ADR、記録に必要な検査は実行する。コード、設定、ビルド・テストの入力を含む変更では、既存の検査を実行する。 [workflow](../.github/workflows/ci.yml)

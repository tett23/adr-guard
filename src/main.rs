//! コミット済みのADR（どの深さかの docs/adr/、docs/<モジュール>/adr/。adrs、decisions、decision も可）と
//! 記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/。ADR 0013、0014）を
//! 変更できないようにするガード。ADRのステータスの行とリンクの変更はオプションで許可する（ADR 0010）。
//!
//! - `adr-guard pre-commit [--allow-status] [--allow-links]`: gitのpre-commit hookとして、ステージされた変更を検査する。
//! - `adr-guard claude-hook [--allow-status]`: Claude CodeのPreToolUse hookとして、Write/Edit/MultiEditを検査する。
//! - `adr-guard codex-hook [--allow-status]`: CodexのPreToolUse hookとして、apply_patchのパッチを検査する（ADR 0021）。
//! - `adr-guard check-range [--allow-status] [--allow-links] <base> <head>`: CIで、範囲内の各コミットを検査する。
//! - `adr-guard list [--status|--paths]`、`adr-guard proposed [--status|--paths]`: ADRと、ステータスが提案のADRを一覧する（ADR 0005、0006、0007、0035）。
//!   `--recursive` では、ディレクトリの下のリポジトリの全 worktree をまとめて一覧する（ADR 0033）。
//! - `adr-guard unimplemented [--status|--paths] [--scope <ディレクトリ>]`: 採択して実装を待つADRを一覧する（ADR 0016、0025、0029）。
//! - `adr-guard context <path>`: ADRの前後の修正関係を一覧する（ADR 0031）。
//! - `adr-guard deps [<path>]`: ADRの依存関係をたどり、依存順や依存グラフを表示する（ADR 0038）。
//! - `adr-guard check-numbers`、`adr-guard renumber [--dry-run]`: ADRの番号の重複を検査・修復する（ADR 0018）。
//! - `adr-guard links [--fix [--include-committed]] [--commits]`: リンクの無いADRの参照とコミットハッシュを検査・修正する（ADR 0009、0017）。
//! - `adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits]`: コミット済みADRを含むすべてのADR本文のリンクを検査・修正する（ADR 0039）。
//! - `adr-guard check-status`: ADRのステータスの行（`ステータス:` か `Status:`）がちょうど1つあるか検査する（ADR 0012）。
//! - `adr-guard --version`、`adr-guard help [<subcommand>]`: バージョンとヘルプを表示する（ADR 0003、0040）。

mod ai;
mod commits;
mod deps;
mod lifecycle;
mod links;
mod numbers;
mod patch;
mod recursive;
mod relpath;
mod revisions;
mod status;
mod trace;

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::{Value, json};

/// 意図したADRの書きかえを許可するトレーラーのキー（CI）と環境変数（pre-commit）（ADR 0008）。
const ALLOW_TRAILER: &str = "ADR-Guard-Allow";
const ALLOW_ENV: &str = "ADR_GUARD_ALLOW";
const ADVICE: &str = "仕様を変更する場合は、新しいADRを作成してください。";
const RECORD_ADVICE: &str = "記録を直す場合は、新しい記録を作成してください。";
const LINKS_ADVICE: &str = "adr-guard links --fix で修正できます。コミット済みのADRは --fix --include-committed で修正し、検査に --allow-links を付けてコミットしてください。";
/// `links --commits` の最後の案内（ADR 0017）。
const COMMITS_ADVICE: &str =
    "コミットハッシュは --commits を付けて修正します（adr-guard links --fix --commits）。";
const USAGE: &str = "usage: adr-guard <pre-commit [--allow-status] [--allow-links] [--allow-renumber] [--ai]|claude-hook [--allow-status] [--ai]|codex-hook [--allow-status] [--ai]|check-range [--allow-status] [--allow-links] [--allow-renumber] [--ai] <base> <head>|trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>|context [--ai] <path>|deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]|list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]|links [--fix [--include-committed]] [--commits] [--ai]|fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]|check-status [--ai]|check-numbers [--ai]|renumber [--dry-run] [--ai]|--version [--ai]|help [<subcommand>] [--human|--ai]>";
const HELP: &str = "\
コミット済みのADR（Architecture Decision Record）を変更できないようにするツール。
ステータスの行の変更（--allow-status）と、リンクだけの変更（--allow-links）は、オプションで許可できる。
gitのpre-commit hook、Claude CodeとCodexのPreToolUse hook、CI（GitHub Actions）で検査する。

ADRとステータス:
  ADRは、リポジトリのルートからの相対パスのどこかに docs/adr/ または docs/<モジュール>/adr/ があり、その下にあるファイル。
  adr の代わりに adrs、decisions、decision の名前も使える。
  例: docs/adr/、docs/server/adr/、packages/server/docs/adr/、apps/web/docs/api/adr/、docs/decisions/。
  <モジュール> は1段だけ（docs/a/b/adr/ は対象外）。一覧や参照の検査では、拡張子が .md のものを扱う。
  行頭が「ステータス:」または「Status:」の行をステータスの行とする（見出しの大文字・小文字と半角のコロンは
  この形だけ。「- Status:」「* Status:」「status:」は認めない）。ADRはステータスの行をちょうど1つ持つ。
  ステータスの行が無い、または2つ以上あるADRは、pre-commit と check-status で違反になる。
  初回は Status: proposed でコミットする。変更後の値は proposed, accepted-pending, accepted,
  rejected, discarded, deprecated、または superseded か superseded-pending（実装待ちのまま修正を受けた）と
  変更の JSON 配列。変更は part、by（パスか https:// の URL）と、省略できる kind
  （replace、supplement、note）と note を持つ（ADR 0025）。すべての状態トークンの後ろに半角空白1つを
  挟んで {\"depends\":[...]}（superseded と superseded-pending は {\"changes\":[...],\"depends\":[...]}、
  \"depends\" 省略可）を書ける（ADR 0038）。pre-commit と check-range は
  許可された状態遷移を検査する。従来の値は次の状態として読み取る:
    提案…、Proposed                         Proposed: レビュー待ち
    採択…、Accepted                         Accepted: 採択済み
    採択（未実装）…、
    Accepted (not implemented)              AcceptedNotImplemented: 採択されたが、まだ実装されていない。
                                            括弧は全角（）でも半角()でもよい
    採択→<変わった部分>は[ADR NNNN](...)、
    Superseded by ADR NNNN                  Superseded: 一部または全部が後のADRで変更された
    却下…、Rejected                         Rejected: 採択されなかった
    破棄…、Discarded                        Discarded: 採択されずに取りやめた
    廃止…、Deprecated                       Deprecated: かつて採択され、いまは効力が無い

規則:
  - コミット済みのADRは変更できない。削除・移動（リネーム）もできない。
    ただし、検査に --allow-status を付けるとステータスの行の変更を、--allow-links を付けると
    リンクだけの変更（リンクを付ける・外す・リンク先を変える。画像はリンク先だけ）を許可する。ADRの採択などでステータスを変えるため、通常は両方を付ける。
  - 新しいADRの追加と、未コミットのADRの編集は自由にできる。
  - 仕様を変える場合は、元のADRを書きかえずに、新しいADRを作成する。
  - 監査や計測の記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/ 以下のすべてのファイル。
    ADRと同じく、どの深さの docs/ でも
    docs/<モジュール>/ でもよい）も、コミット済みのものは変更・削除・移動できない。--allow-status と
    --allow-links は記録には効かない。記録を直す場合は、新しい記録を作成する。新しい記録の追加は自由。
  - 文書（.md）の中のADRの参照（ADR 0001 の形）には、ADRのファイルへのリンクを付ける。
    例: [ADR 0001](docs/adr/0001-xxx.md)、続く番号は [ADR 0005](...)、[0006](...)
    インラインのコード、コードブロック、リンクのテキストの中と、ADR自身の番号は対象外。
    参照先は、文書から近い順に、祖先の docs/<モジュール>/adr/（文書がその docs/<モジュール>/ 以下のとき）と
    docs/adr/ から探す。例: packages/server/README.md は packages/server/docs/adr/ を先に、ルートの docs/adr/ を後に探す。
    同じ祖先では adr、adrs、decisions、decision の順に探す。
    参照先のADRが見つからない番号は検査しない。

サブコマンド:
  adr-guard pre-commit [--allow-status] [--allow-links] [--allow-renumber]
    gitのpre-commit hookから呼ぶ。ステージされた変更を検査する。
      - コミット済みのADRの変更（オプションで許可したものを除く）・削除・移動を拒否する。
      - ステージされた .md のファイルの、リンクの無いADRの参照を拒否する。
    初回コミットを含めて、ステータス行の数、新しい行の構文、状態遷移を検査する。
    --allow-status  コミット済みのADRで、ステータスの行の変更（値・見出しの変更と、無かった行の追加）を許可する。
    --allow-links   コミット済みのADRで、リンクだけが異なる変更を許可する。ADRの参照に限らず、
                    リンク（インライン・参照形式）を付ける・外す・リンク先を変える変更と、画像のリンク先・
                    リンクの参照定義の行（[1]: URL）の変更が通る。リンクのテキストの変更、画像の追加・削除、
                    自動リンク（<URL>）と本文のURLの変更は通らない。
    --allow-renumber  adr-guard renumber で行った、重複した番号の振りなおしを許可する。削除と追加の組で、
                    ディレクトリとファイル名の番号の後ろが同じ、変更前に番号が重複していた、内容がタイトルの
                    番号を除いて同じ、のすべてを満たすもの。同じ変更のほかのADRでは、リンクのテキストの
                    新しい番号を古い番号に読みかえてから比較する。
    終了コード: 0 問題なし、1 違反あり

  adr-guard claude-hook [--allow-status]
    Claude CodeのPreToolUse hook（matcher: Write|Edit|MultiEdit）から呼ぶ。標準入力のJSONを読み、
    コミット済みのADRを変える編集を拒否する。
    --allow-status  ステータスの行だけを変える編集を許可する。
    終了コード: 0 許可、2 拒否（理由を標準エラーに表示）

  adr-guard codex-hook [--allow-status]
    CodexのPreToolUse hook（matcher: ^(apply_patch|Bash)$）から呼ぶ。標準入力のJSONを読み、
    apply_patch のパッチと、パッチを含む Bash のコマンドのうち、コミット済みのADRと記録を
    変えるもの・削除するもの・移動するものを拒否する。書きかえは消す行と足す行だけで判定する。
    --allow-status  消す行と足す行がすべてステータスの行である書きかえを許可する。
    終了コード: 0 許可、2 拒否（理由を標準エラーに表示）

  adr-guard check-range <base> <head> [--allow-status] [--allow-links] [--allow-renumber]
    CIから呼ぶ。<base>..<head> のマージ以外の各コミットを、親コミットとの差分で検査する。
    <base> がコミットとして存在しなければ（0000... など）、<head> から辿れるすべてのコミットを検査する。
    --allow-status, --allow-links, --allow-renumber  pre-commit と同じ。
    終了コード: 0 問題なし、1 違反あり

  adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>
    指定したADRから修正先をたどる。既定と --list は種別、元のパス、修正先、部分名、変更の種類、注記の
    6列のTSVを出力する。--graph は変更部分と修正先を枝線で表示する。URL の修正先と注記はたどらない。
    --reverse    指定ADRから、それを修正先とする元のADRへさかのぼる。
    --both       指定ADRから元のADRと修正先のADRの両方向をたどる（--reverse とは併用できない）。
    --depth <N>  起点からたどる最大段数を0以上の整数で指定する。0なら起点だけを出す。
    参照切れや循環は終了コード1で報告する。逆引き用の索引を作れない場合も終了コード1にする。

  context <パス>  指定ADRと、その前後の変更に関係するADRを7列のTSVで表示する。
    列は種別、パス、ステータス、修正先、部分名、変更の種類、注記。状態は正規化した値を出す。
    順方向と逆方向を起点から別々にたどる。関連ADRの注記と外部URLへの変更も出す。
    終了コード: 0 成功、1 起点・索引・到達範囲のエラー、64 引数の誤り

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

  adr-guard list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]]
    作業ツリーにあるADR（未コミットのものも含む）のパスを、1行に1つずつ標準出力に出力する。
    --status  「<ステータス><タブ><パス>」の形で出力する。ステータスの行が無ければステータスは空。
    --paths      対象の ADR のファイルのパスを、現在のディレクトリからの相対パスで1行ずつ出す。
                 --recursive では、同じ ADR は主な作業ツリーのものを優先して1行だけ出す。
                 --status とは一緒に使えない。
    --recursive  基準のディレクトリの下のリポジトリを探し、各リポジトリのすべての worktree の行を
                 重複を除いて「<リポジトリ><タブ><行>」の形で出力する。リポジトリの中には入らない。
                 list、proposed、unimplemented で使える（unimplemented の --scope とは併用できない）。
    --dir <ディレクトリ>  --recursive の基準のディレクトリ。省けば現在のディレクトリ。
    --depth <N>  --recursive で探す深さの上限（基準のディレクトリが0）。省けば葉まで探す。
    終了コード: 0 成功、1 gitのリポジトリの外、--recursive で読めないリポジトリがあるなど、64 引数の誤り

  adr-guard proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]]
    ステータスが Proposed（「提案…」か「Proposed」）のADRのパスを、1行に1つずつ標準出力に出力する。
    レビュー待ちのADRを探すのに使う。
    --status  「<ステータス><タブ><パス>」の形で出力する。
    --paths      対象の ADR のファイルのパスを、現在のディレクトリからの相対パスで1行ずつ出す。
                 --recursive では、同じ ADR は主な作業ツリーのものを優先して1行だけ出す。
                 --status とは一緒に使えない。
    --recursive、--dir、--depth は list と同じ。
    終了コード: 0 成功（該当なしでも0）、1 gitのリポジトリの外など、64 引数の誤り

  adr-guard unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]]
    ステータスが AcceptedNotImplemented（「accepted-pending」「採択（未実装）…」「Accepted (not implemented)」）か
    SupersededPending（「superseded-pending [...]」）のADRのパスを、
    1行に1つずつ標準出力に出力する。採択されたがまだ実装されていないADRを探し、実装するのに使う。
    実装したら、ステータスの行を「採択」に書きかえる（--allow-status で許可される）。
    --status  「<ステータス><タブ><パス>」の形で出力する。
    --paths      対象の ADR のファイルのパスを、現在のディレクトリからの相対パスで1行ずつ出す。
                 --recursive では、同じ ADR は主な作業ツリーのものを優先して1行だけ出す。
                 --status とは一緒に使えない。
    --scope <ディレクトリ>  指定ディレクトリ以下の実装待ちADRだけを一覧する。
    --recursive、--dir、--depth は list と同じ（--scope とは併用できない）。
    終了コード: 0 成功（該当なしでも0）、1 指定した範囲を使えない、gitのリポジトリの外など、64 引数の誤り

  adr-guard links [--fix [--include-committed]] [--commits]
    作業ツリーの .md のファイルにある、リンクの無いADRの参照を「<パス>:<行>: ...」の形で標準エラーに表示する。
    ほかのモジュールやディレクトリのADRは「golem-driver ADR 0015」「docs/adr ADR 0187」のように修飾子を前に付けて書く。
    修飾子が名前なら docs/<名前>/adr など、パスならそのディレクトリのADRへ「[golem-driver ADR 0015](...)」の形でつなぐ。
    - か / を含む修飾子の参照先が無いもの、既存のリンクのリンク先が修飾子と食い違うもの、
    修飾子がリンクの外にあるもの（golem-driver [ADR 0015](...)）も報告する。
    シンボリックリンクの .md は検査も書きかえもしない（実体のファイルを実体のパスで検査する）。
    --fix                リンクの無い参照をリンクに置きかえ、修飾子の付いたリンクを直してファイルを書きかえる。
                         コミット済みのADRは書きかえない。修飾子の参照先が無いものは直せない。
    --include-committed  --fix と一緒に使う。コミット済みのADRも書きかえる。
                         書きかえたADRのコミットには、検査の --allow-links が必要。
    --commits            ADRの参照に加えて、リンクの無いコミットハッシュも検査・修正する（付けなければ検査しない）。
                         コミットハッシュは、7〜40文字の小文字の16進数で、リポジトリのコミットに一意に解決するもの
                         （前後が英数字、_ - / . # @ のものと、コードの中、リンクの中、URLの中は対象外）。
                         リンクは [<元の文字列>](https://github.com/<owner>/<repo>/commit/<完全なハッシュ>) の形にする。
                         <owner>/<repo> は git remote get-url origin から求める。origin が GitHub のURL
                         （git@github.com:o/r.git、ssh://git@github.com/o/r.git、https://github.com/o/r）でなければ、
                         「links: origin が GitHub のリポジトリではありません」を表示して終了コード1。
                         浅いクローンでは古いコミットを解決できない（CIでは fetch-depth: 0）。
    終了コード: 0 リンクの無い参照なし（--fix では、修正後に残っていない）、1 残っている

  adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]
    コミット済みのADRを含むすべてのADR（.md）の本文のリンクを検査し、修正する。
    項目オプションを省くと、adr-links、broken-links、commits（origin が GitHub の場合）をすべて実行する。
    --dry-run       ファイルを書きかえずに、修正予定と直せない問題だけを表示する。
    --adr-links     リンクの無いADRの参照と誤った修飾子リンクを修正する。
    --broken-links  相対パスのリンク切れを検査し、一意に特定できるリンク先へ修正する。
    --commits       リンクの無いコミットハッシュを修正する（origin が GitHub でなければ失敗する）。
    --ai            結果を標準出力に1行のJSONで出し、標準エラーを空にする。
    終了コード: 0 直せない問題なし、1 直せない問題ありまたは失敗、64 引数の誤り

  adr-guard check-status
    作業ツリーのすべてのADR（.md）について、ステータスの行がちょうど1つあるか、新形式の JSON（changes / depends）が正しいかを検査し、違反を標準エラーに表示する。
    CIから呼ぶ。
    終了コード: 0 違反なし、1 違反あり

  adr-guard check-numbers
    作業ツリーの各ADRのディレクトリの直下で、同じ番号（ファイル名の先頭の4桁）のADRが2つ以上ないかを検査する。
    別々のブランチで同じ番号のADRを作ってマージしたときに起きる。CIから呼ぶ。
    終了コード: 0 重複なし、1 重複あり

  adr-guard renumber [--dry-run]
    番号の重複を、番号を振りなおして修復する。履歴で先に追加されたADRの番号を残し、ほかのADRに
    ディレクトリの最大の番号の次の番号を割り当てる。ファイル名とタイトルの行（# ADR NNNN:）の番号を変え、
    すべての .md（記録を除く）のリンクのうち、振りなおしたADRを指すもののリンク先と、テキストの番号を直す。
    リンクの無い ADR NNNN は直さず、警告を表示する。git mv はしない。コミットには --allow-renumber が要る。
    --dry-run  ファイルを変えず、振りなおしの一覧だけを表示する。
    終了コード: 0 成功（重複なしでも0）、1 書きかえの失敗など

  adr-guard --version, -V [--ai]     「adr-guard <バージョン>」を表示する
  adr-guard help [<subcommand>] [--human|--ai]
    ヘルプを表示する。<subcommand> を指定すると、そのサブコマンドだけのヘルプを表示する。
    --human が既定、--ai は JSON で返す。

  全サブコマンドに --ai を付けると、終了コードにかかわらず標準出力に1行の JSON を返し、標準エラーを空にする。
  オプションは、サブコマンドの後ろならどの位置に置いてもよい。

意図してADRや記録を書きかえる場合:
  --allow-status         ステータスの行の変更を許可する。hook、Claude CodeとCodexのhook、CIで常に付けてよい。
  --allow-links          リンクを付ける・外す・リンク先を変えるだけの変更を許可する。hookとCIで常に付けてよい。
  ADR_GUARD_ALLOW=<理由>  環境変数。pre-commit で、ADRと記録のどんな書きかえも許可する。
                         ステータスとリンクの検査は常に行う。
  ADR-Guard-Allow: <理由>  コミットメッセージの最後の段落（トレーラー）。check-range で、そのコミットの
                         ADRと記録のどんな書きかえも許可する。ステータスの検査は常に行う。
  ADR_GUARD_ALLOW とトレーラーは、書きかえをほかの変更と分けた1つのコミットに付ける。

終了コード:
  0   成功
  1   違反あり、または実行の失敗（gitのリポジトリの外など）
  2   claude-hook、codex-hook での拒否
  64  引数の誤り（使い方の1行を標準エラーに表示する）

例:
  # .githooks/pre-commit（git config core.hooksPath .githooks）
  exec adr-guard pre-commit --allow-status --allow-links

  # Claude Codeの .claude/settings.json の PreToolUse hook の command
  adr-guard claude-hook --allow-status

  # Codexの .codex/hooks.json の PreToolUse hook の command
  adr-guard codex-hook --allow-status

  # CI（GitHub Actions）。actionを使う場合は uses: tett23/adr-guard@<タグ> と
  # with: の allow-status: true、allow-links: true
  adr-guard check-range --allow-status --allow-links \"$BASE_SHA\" \"$HEAD_SHA\"
  adr-guard links
  adr-guard check-status
  adr-guard check-numbers

  # 重複したADRの番号を直してコミットする（pre-commit hookに --allow-renumber が要る）
  adr-guard renumber
  git add -A && git commit

  # レビュー待ちのADRを開く
  adr-guard proposed | xargs \"$EDITOR\"

  # リンクの無いADRの参照を修正する
  adr-guard links --fix
  adr-guard links --fix --include-committed

  # リンクの無いコミットハッシュも修正する
  adr-guard links --fix --commits
  git commit  # pre-commit hookに --allow-links が必要";

fn version() -> String {
    format!("adr-guard {}", env!("CARGO_PKG_VERSION"))
}

/// コミット済みのADRで許可する変更（ADR 0009、0010）。
#[derive(Clone, Copy)]
struct Allow {
    /// ステータスの行の変更（`--allow-status`）
    status: bool,
    /// リンクだけの変更（`--allow-links`。ADR 0009、0015）
    links: bool,
    /// 重複した番号の振りなおし（`--allow-renumber`。ADR 0018）
    renumber: bool,
}

enum Subcommand<'a> {
    Overview,
    Trace {
        path: &'a str,
        graph: bool,
        direction: trace::Direction,
        depth: Option<usize>,
    },
    Context {
        path: &'a str,
    },
    Deps {
        options: deps::Options<'a>,
    },
    PreCommit {
        allow: Allow,
    },
    ClaudeHook {
        allow: Allow,
    },
    CodexHook {
        allow: Allow,
    },
    CheckRange {
        base: &'a str,
        head: &'a str,
        allow: Allow,
    },
    List {
        output: Output,
        recursive: Option<recursive::Options<'a>>,
    },
    Proposed {
        output: Output,
        recursive: Option<recursive::Options<'a>>,
    },
    Unimplemented {
        output: Output,
        scope: Option<&'a str>,
        recursive: Option<recursive::Options<'a>>,
    },
    Links {
        fix: bool,
        include_committed: bool,
        commits: bool,
    },
    Fix {
        dry_run: bool,
        adr_links: bool,
        broken_links: bool,
        commits: bool,
    },
    CheckStatus,
    CheckNumbers,
    Renumber {
        dry_run: bool,
    },
    Version,
    Help {
        target: Option<&'a str>,
    },
}

struct Parsed<'a> {
    command: Subcommand<'a>,
    ai: bool,
}

/// 一覧の出力の形（ADR 0007、0035）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// パスだけ（リポジトリの根からの相対パス）
    Plain,
    /// `--status`: ステータスとパス
    Status,
    /// `--paths`: 現在のディレクトリからの相対パス
    Paths,
}

impl Output {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Status => "status",
            Self::Paths => "paths",
        }
    }
}

fn option_value(next: Option<&str>) -> Option<&str> {
    next.filter(|value| !value.starts_with("--"))
}

/// `trace` の引数（ADR 0023、0030、0036、0037）。
fn parse_trace_args<'a>(args: &'a [String]) -> Option<Parsed<'a>> {
    let mut reverse = false;
    let mut both = false;
    let mut list = false;
    let mut graph = false;
    let mut depth = None;
    let mut ai = false;
    let mut path = None;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--reverse" if !reverse => reverse = true,
            "--both" if !both => both = true,
            "--list" if !list => list = true,
            "--graph" if !graph => graph = true,
            "--depth" if depth.is_none() => {
                depth = Some(option_value(args.next())?.parse::<usize>().ok()?);
            }
            "--ai" if !ai => ai = true,
            arg if arg.starts_with("--") || arg == "-h" => return None,
            arg if path.is_none() => path = Some(arg),
            _ => return None,
        }
    }
    if (reverse && both) || (list && graph) {
        return None;
    }
    let direction = match (reverse, both) {
        (true, _) => trace::Direction::Reverse,
        (_, true) => trace::Direction::Both,
        _ => trace::Direction::Forward,
    };
    Some(Parsed {
        command: Subcommand::Trace {
            path: path?,
            graph,
            direction,
            depth,
        },
        ai,
    })
}

/// `list`、`proposed`、`unimplemented` の引数。値を取るオプションは、値が `--` で始まれば値が無いとみなす
/// （ADR 0029、0033、0037）。
fn parse_listing_args<'a>(command: &str, args: &'a [String]) -> Option<Parsed<'a>> {
    let mut status = false;
    let mut paths = false;
    let mut recursive = false;
    let mut scope = None;
    let mut dir = None;
    let mut depth = None;
    let mut ai = false;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--status" if !status => status = true,
            "--paths" if !paths => paths = true,
            "--recursive" if !recursive => recursive = true,
            "--scope" if command == "unimplemented" && scope.is_none() => {
                scope = Some(option_value(args.next())?);
            }
            "--dir" if dir.is_none() => dir = Some(option_value(args.next())?),
            "--depth" if depth.is_none() => {
                depth = Some(option_value(args.next())?.parse::<usize>().ok()?);
            }
            "--ai" if !ai => ai = true,
            _ => return None,
        }
    }
    if status && paths {
        return None;
    }
    let output = match (status, paths) {
        (true, _) => Output::Status,
        (_, true) => Output::Paths,
        _ => Output::Plain,
    };
    if (!recursive && (dir.is_some() || depth.is_some())) || (recursive && scope.is_some()) {
        return None;
    }
    let recursive = recursive.then_some(recursive::Options { dir, depth });
    let command = match command {
        "list" => Subcommand::List { output, recursive },
        "proposed" => Subcommand::Proposed { output, recursive },
        _ => Subcommand::Unimplemented {
            output,
            scope,
            recursive,
        },
    };
    Some(Parsed { command, ai })
}

/// `deps` の引数（ADR 0038）。
fn parse_deps_args<'a>(args: &'a [String]) -> Option<Parsed<'a>> {
    let mut reverse = false;
    let mut both = false;
    let mut list = false;
    let mut graph = false;
    let mut order = false;
    let mut depth = None;
    let mut unimplemented = false;
    let mut scope = None;
    let mut ai = false;
    let mut path = None;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--reverse" if !reverse => reverse = true,
            "--both" if !both => both = true,
            "--list" if !list => list = true,
            "--graph" if !graph => graph = true,
            "--order" if !order => order = true,
            "--depth" if depth.is_none() => {
                depth = Some(option_value(args.next())?.parse::<usize>().ok()?);
            }
            "--unimplemented" if !unimplemented => unimplemented = true,
            "--scope" if scope.is_none() => scope = Some(option_value(args.next())?),
            "--ai" if !ai => ai = true,
            arg if arg.starts_with("--") || arg == "-h" => return None,
            arg if path.is_none() => path = Some(arg),
            _ => return None,
        }
    }
    if (reverse && both) || (u8::from(list) + u8::from(graph) + u8::from(order) > 1) {
        return None;
    }
    if path.is_some() {
        if unimplemented || scope.is_some() {
            return None;
        }
    } else if graph || reverse || both || depth.is_some() {
        return None;
    }
    let direction = match (reverse, both) {
        (true, _) => trace::Direction::Reverse,
        (_, true) => trace::Direction::Both,
        _ => trace::Direction::Forward,
    };
    let format = match (list, graph, order) {
        (true, _, _) => deps::Format::List,
        (_, true, _) => deps::Format::Graph,
        (_, _, true) => deps::Format::Order,
        _ if path.is_some() => deps::Format::List,
        _ => deps::Format::Order,
    };
    Some(Parsed {
        command: Subcommand::Deps {
            options: deps::Options {
                path,
                direction,
                format,
                depth,
                unimplemented,
                scope,
            },
        },
        ai,
    })
}

/// `help` の引数（ADR 0040）。`--version` / `-V` も対象サブコマンド名として受け付ける。
fn parse_help_args(args: &[String]) -> Option<Parsed<'_>> {
    let mut human = false;
    let mut ai = false;
    let mut target = None;
    for arg in args.iter().map(String::as_str) {
        match arg {
            "--human" if !human => human = true,
            "--ai" if !ai => ai = true,
            "--version" | "-V" if target.is_none() => target = Some(arg),
            arg if arg.starts_with('-') => return None,
            arg if target.is_none() => target = Some(arg),
            _ => return None,
        }
    }
    if human && ai {
        return None;
    }
    if let Some(name) = target
        && !ai::has_subcommand(name)
    {
        return None;
    }
    Some(Parsed {
        command: Subcommand::Help { target },
        ai,
    })
}

/// 引数を解釈する。誤りがあればNone。オプション（`--` で始まるもの）はサブコマンドの後ろのどこにあってもよい。
fn parse_args(args: &[String]) -> Option<Parsed<'_>> {
    let Some((command, rest)) = args.split_first() else {
        return Some(Parsed {
            command: Subcommand::Overview,
            ai: false,
        });
    };
    if command == "help" {
        return parse_help_args(rest);
    }
    if command == "trace" {
        return parse_trace_args(rest);
    }
    if command == "deps" {
        return parse_deps_args(rest);
    }
    if matches!(command.as_str(), "list" | "proposed" | "unimplemented") {
        return parse_listing_args(command, rest);
    }
    let (options, positional): (Vec<&str>, Vec<&str>) = rest
        .iter()
        .map(String::as_str)
        .partition(|arg| arg.starts_with("--") || *arg == "-h");
    let accepted: &[&str] = match command.as_str() {
        "pre-commit" | "check-range" => &[
            "--allow-status",
            "--allow-links",
            "--allow-renumber",
            "--ai",
        ],
        "renumber" => &["--dry-run", "--ai"],
        "claude-hook" | "codex-hook" => &["--allow-status", "--ai"],
        "links" => &["--fix", "--include-committed", "--commits", "--ai"],
        "fix" => &[
            "--dry-run",
            "--adr-links",
            "--broken-links",
            "--commits",
            "--ai",
        ],
        "context" | "check-status" | "check-numbers" | "--version" | "-V" => &["--ai"],
        _ => &[],
    };
    let unique: HashSet<&str> = options.iter().copied().collect();
    if unique.len() != options.len() || !options.iter().all(|o| accepted.contains(o)) {
        return None;
    }
    let has = |option: &str| unique.contains(option);
    let allow = Allow {
        status: has("--allow-status"),
        links: has("--allow-links"),
        renumber: has("--allow-renumber"),
    };
    let subcommand = match (command.as_str(), positional.as_slice()) {
        ("context", [path]) => Some(Subcommand::Context { path }),
        ("pre-commit", []) => Some(Subcommand::PreCommit { allow }),
        ("claude-hook", []) => Some(Subcommand::ClaudeHook { allow }),
        ("codex-hook", []) => Some(Subcommand::CodexHook { allow }),
        ("check-range", [base, head]) => Some(Subcommand::CheckRange { base, head, allow }),
        ("links", []) if has("--fix") || !has("--include-committed") => Some(Subcommand::Links {
            fix: has("--fix"),
            include_committed: has("--include-committed"),
            commits: has("--commits"),
        }),
        ("fix", []) => Some(Subcommand::Fix {
            dry_run: has("--dry-run"),
            adr_links: has("--adr-links"),
            broken_links: has("--broken-links"),
            commits: has("--commits"),
        }),
        ("check-status", []) => Some(Subcommand::CheckStatus),
        ("check-numbers", []) => Some(Subcommand::CheckNumbers),
        ("renumber", []) => Some(Subcommand::Renumber {
            dry_run: has("--dry-run"),
        }),
        ("--version" | "-V", []) => Some(Subcommand::Version),
        _ => None,
    }?;
    Some(Parsed {
        command: subcommand,
        ai: has("--ai"),
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args) {
        Some(Parsed { command, ai }) => match command {
            Subcommand::Overview => {
                print!("{}", ai::overview_human(env!("CARGO_PKG_VERSION")));
                ExitCode::SUCCESS
            }
            Subcommand::Trace {
                path,
                graph,
                direction,
                depth,
            } => trace::run(path, graph, direction, depth, ai),
            Subcommand::Context { path } => trace::run_context(path, ai),
            Subcommand::Deps { options } => deps::run(&options, ai),
            Subcommand::PreCommit { allow } => pre_commit(allow, ai),
            Subcommand::ClaudeHook { allow } => claude_hook(allow, ai),
            Subcommand::CodexHook { allow } => codex_hook(allow, ai),
            Subcommand::CheckRange { base, head, allow } => check_range(base, head, allow, ai),
            Subcommand::List { output, recursive } => match recursive {
                Some(options) => recursive::run("list", output, &options, ai, is_any),
                None => list(output, ai),
            },
            Subcommand::Proposed { output, recursive } => match recursive {
                Some(options) => recursive::run("proposed", output, &options, ai, is_proposed),
                None => proposed(output, ai),
            },
            Subcommand::Unimplemented {
                output,
                scope,
                recursive,
            } => match recursive {
                Some(options) => {
                    recursive::run("unimplemented", output, &options, ai, is_unimplemented)
                }
                None => unimplemented(output, scope, ai),
            },
            Subcommand::Links {
                fix,
                include_committed,
                commits,
            } => links(fix, include_committed, commits, ai),
            Subcommand::Fix {
                dry_run,
                adr_links,
                broken_links,
                commits,
            } => fix(dry_run, adr_links, broken_links, commits, ai),
            Subcommand::CheckStatus => check_status(ai),
            Subcommand::CheckNumbers => check_numbers(ai),
            Subcommand::Renumber { dry_run } => renumber(dry_run, ai),
            Subcommand::Version => {
                if ai {
                    ai::ok(
                        "version",
                        json!({
                            "name": "adr-guard",
                            "version": env!("CARGO_PKG_VERSION"),
                        }),
                    )
                } else {
                    println!("{}", version());
                    ExitCode::SUCCESS
                }
            }
            Subcommand::Help { target } => {
                let version_str = env!("CARGO_PKG_VERSION");
                match (target, ai) {
                    (Some(name), true) => ai::respond(
                        ai::subcommand_help_json(version_str, name)
                            .expect("validated by parse_help_args"),
                        ExitCode::SUCCESS,
                    ),
                    (Some(name), false) => {
                        print!(
                            "{}",
                            ai::subcommand_help_human(version_str, name)
                                .expect("validated by parse_help_args")
                        );
                        ExitCode::SUCCESS
                    }
                    (None, true) => ai::respond(ai::help_json(version_str), ExitCode::SUCCESS),
                    (None, false) => {
                        println!("{}\n{HELP}", version());
                        ExitCode::SUCCESS
                    }
                }
            }
        },
        None => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}

/// リポジトリのルートからの相対パスが、どの深さかの `docs/<名前>/` か `docs/<モジュール>/<名前>/` 以下に
/// あるか（`<名前>` は `names` のどれか）。`docs` より前の要素（`packages/server/` など）は空でなければ
/// 名前を問わない（ADR 0002、0011、0013）。
fn is_under_docs(path: &str, names: &[&str]) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    (0..parts.len()).any(|start| {
        parts[..start].iter().all(|part| !part.is_empty())
            && match &parts[start..] {
                ["docs", name, _, ..] if names.contains(name) => true,
                ["docs", module, name, _, ..] => !module.is_empty() && names.contains(name),
                _ => false,
            }
    })
}

/// ADRのパスか（ADR 0002、0011、0014）。
fn is_adr_path(path: &str) -> bool {
    is_under_docs(path, &links::ADR_DIR_NAMES)
}

/// 監査や計測の記録（`docs/audit/`、`docs/audits/`、`docs/benchmarks/`、`docs/benchmark/`）のパスか（ADR 0013、0014）。
fn is_record_path(path: &str) -> bool {
    is_under_docs(path, &links::RECORD_DIR_NAMES)
}

/// ステータスの行（`ステータス:` と `Status:` で始まるすべての行）を取り除く（ADR 0010、0012）。
/// 値の変更、見出しの変更、ステータスの行が無かったADRへの追加が、正規化の後には同じになる。
fn normalize(content: &[u8]) -> Vec<u8> {
    content
        .split_inclusive(|&b| b == b'\n')
        .filter(|line| !status::is_status_line(line))
        .flatten()
        .copied()
        .collect()
}

#[cfg(test)]
fn only_status_changed(before: &[u8], after: &[u8]) -> bool {
    normalize(before) == normalize(after)
}

/// 変更が許可されるか。`allow.status` ならステータスの行の違いを、`allow.links` ならADRの参照の
/// リンクだけの違いを許可する。どちらも無ければ、前後がまったく同じときだけ許可する（ADR 0009、0010）。
fn allowed_change(before: &[u8], after: &[u8], allow: Allow) -> bool {
    let prepare = |content: &[u8]| {
        let content = if allow.links {
            links::strip_links(&String::from_utf8_lossy(content)).into_bytes()
        } else {
            content.to_vec()
        };
        if allow.status {
            normalize(&content)
        } else {
            content
        }
    };
    prepare(before) == prepare(after)
}

/// 保護しているファイルの規則の違反。
struct Violation {
    /// 記録（ADR 0013）の違反か
    record: bool,
    message: String,
}

impl Violation {
    fn to_json(&self) -> Value {
        json!({
            "record": self.record,
            "message": self.message,
        })
    }
}

/// 違反の一覧の後に表示する案内。記録の違反があれば、記録の案内も加える。
fn advice_lines(violations: &[Violation]) -> Vec<&'static str> {
    if violations.iter().any(|violation| violation.record) {
        vec![ADVICE, RECORD_ADVICE]
    } else {
        vec![ADVICE]
    }
}

fn advice(violations: &[Violation]) -> String {
    advice_lines(violations).join("\n")
}

/// hook 用の案内（対象に ADR が含まれるときだけ ADR の案内を、記録が含まれるときだけ記録の案内を返す）。
fn hook_advice_lines(violations: &[Violation]) -> Vec<&'static str> {
    [
        violations.iter().any(|v| !v.record).then_some(ADVICE),
        violations.iter().any(|v| v.record).then_some(RECORD_ADVICE),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// コミット済みのADRを許可されない形で変更したときのメッセージ。
fn change_violation(path: &str, allow: Allow) -> String {
    if allow.status {
        format!("コミット済みのADRはステータスの行以外を変更できません: {path}")
    } else {
        format!(
            "コミット済みのADRは変更できません（ステータスの行の変更は --allow-status で許可できます）: {path}"
        )
    }
}

/// コミット済みのADRか記録を削除・移動したときのメッセージ（ADR 0013）。
fn removal_violation(path: &str, record: bool) -> String {
    if record {
        format!(
            "コミット済みの記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/）は削除・移動できません: {path}"
        )
    } else {
        format!("コミット済みのADRは削除・移動できません: {path}")
    }
}

/// コミット済みの記録を変更したときのメッセージ（ADR 0013）。
fn record_change_violation(path: &str) -> String {
    format!(
        "コミット済みの記録（docs/audit/、docs/audits/、docs/benchmarks/、docs/benchmark/）は変更できません: {path}"
    )
}

fn git(args: &[&str], cwd: &Path) -> Option<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

/// `git diff --name-status --no-renames -z` の出力から、ADRと記録の規則に違反する変更を列挙する。
/// ADRと記録以外のパスは無視する。記録には `allow` の例外を設けない（ADR 0013）。
///
/// * `old_ref` - 変更前の内容を `git show <old_ref>:<path>` で読むための参照（`HEAD` やコミット）
/// * `new_ref` - 変更後の内容を `git show <new_ref>:<path>` で読むための参照（インデックスなら空文字）
fn violations(
    diff: &[u8],
    old_ref: &str,
    new_ref: &str,
    allow: Allow,
    cwd: &Path,
) -> Vec<Violation> {
    let decoded = String::from_utf8_lossy(diff);
    let entries = diff_entries(&decoded);
    let renumbered = if allow.renumber {
        renumber_pairs(&entries, old_ref, new_ref, allow, cwd)
    } else {
        Vec::new()
    };
    let mapping: Vec<(String, String)> = renumbered
        .iter()
        .map(|(_, _, old, new)| (new.clone(), old.clone()))
        .collect();

    let mut violations = Vec::new();
    for &(status, path) in &entries {
        if renumbered.iter().any(|(deleted, ..)| deleted == path) {
            continue;
        }
        let record = is_record_path(path);
        if !is_adr_path(path) && !record {
            continue;
        }
        let message = match (status, record) {
            ("A", _) => None,
            ("M", false) => {
                let old = git(&["show", &format!("{old_ref}:{path}")], cwd).unwrap_or_default();
                let new = git(&["show", &format!("{new_ref}:{path}")], cwd).unwrap_or_default();
                let new = if mapping.is_empty() {
                    new
                } else {
                    numbers::restore_link_texts(&String::from_utf8_lossy(&new), &mapping)
                        .into_bytes()
                };
                (!allowed_change(&old, &new, allow)).then(|| change_violation(path, allow))
            }
            ("M", true) => Some(record_change_violation(path)),
            (_, record) => Some(removal_violation(path, record)),
        };
        if let Some(message) = message {
            violations.push(Violation { record, message });
        }
    }
    violations
}

fn diff_entries(diff: &str) -> Vec<(&str, &str)> {
    let fields: Vec<_> = diff.split_terminator('\0').collect();
    fields
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[kind, path]| (*kind, *path))
        .collect()
}

/// 削除と追加の組のうち、番号の振りなおし（ADR 0018）とみなせるもの。
/// （削除されたパス、追加されたパス、古い番号、新しい番号）の一覧。
fn renumber_pairs(
    entries: &[(&str, &str)],
    old_ref: &str,
    new_ref: &str,
    allow: Allow,
    cwd: &Path,
) -> Vec<(String, String, String, String)> {
    let split = |path: &str| -> Option<(String, String, String)> {
        let (dir, file) = path.rsplit_once('/')?;
        let (number, name) = numbers::split_file_name(file)?;
        is_adr_path(path).then(|| (dir.to_owned(), number.to_owned(), name.to_owned()))
    };
    let added: Vec<(&str, (String, String, String))> = entries
        .iter()
        .filter(|(status, _)| *status == "A")
        .filter_map(|(_, path)| split(path).map(|parts| (*path, parts)))
        .collect();
    entries
        .iter()
        .filter(|(status, _)| *status == "D")
        .filter_map(|(_, deleted)| {
            let (dir, old_number, name) = split(deleted)?;
            let (new_path, (_, new_number, _)) = added
                .iter()
                .find(|(_, (d, n, rest))| *d == dir && *rest == name && *n != old_number)?;
            // 変更前に、同じ番号のADRがほかにもあった（重複していた）
            let listing = git(
                &["ls-tree", "--name-only", old_ref, &format!("{dir}/")],
                cwd,
            )?;
            let same_number = String::from_utf8_lossy(&listing)
                .lines()
                .filter_map(|line| line.rsplit('/').next())
                .filter_map(numbers::split_file_name)
                .filter(|(number, _)| *number == old_number)
                .count();
            if same_number < 2 {
                return None;
            }
            // タイトルの行の番号を除いて、内容が同じ
            let old = git(&["show", &format!("{old_ref}:{deleted}")], cwd)?;
            let new = git(&["show", &format!("{new_ref}:{new_path}")], cwd)?;
            let new =
                numbers::rewrite_title(&String::from_utf8_lossy(&new), new_number, &old_number);
            allowed_change(&old, new.as_bytes(), allow).then(|| {
                (
                    (*deleted).to_owned(),
                    (*new_path).to_owned(),
                    old_number.clone(),
                    new_number.clone(),
                )
            })
        })
        .collect()
}

fn pre_commit(allow: Allow, ai: bool) -> ExitCode {
    let fail_err = |message: &str| -> ExitCode {
        if ai {
            ai::error("pre-commit", message)
        } else {
            eprintln!("pre-commit: {message}");
            ExitCode::FAILURE
        }
    };
    let cwd = Path::new(".");
    let Some(diff) = git(
        &["diff", "--cached", "--name-status", "--no-renames", "-z"],
        cwd,
    ) else {
        return fail_err("ステージされた変更を取得できませんでした");
    };
    let adr_violations = violations(&diff, "HEAD", "", allow, cwd);
    let status_findings = lifecycle::check(&diff, "HEAD", "", allow, cwd);
    let Some(link_findings) = unlinked_in_index() else {
        return fail_err("ステージされた文書を取得できませんでした");
    };

    let allowed = std::env::var(ALLOW_ENV)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let allowed_by_env = (!adr_violations.is_empty())
        .then_some(allowed.clone())
        .flatten();
    let adr_failed = !adr_violations.is_empty() && allowed_by_env.is_none();
    let failed = adr_failed || !link_findings.is_empty() || !status_findings.is_empty();

    if ai {
        let mut advice_list: Vec<&str> = if adr_failed {
            advice_lines(&adr_violations)
        } else {
            Vec::new()
        };
        if !link_findings.is_empty() {
            advice_list.push(LINKS_ADVICE);
        }
        let adr_json: Vec<Value> = if adr_failed {
            adr_violations.iter().map(Violation::to_json).collect()
        } else {
            Vec::new()
        };
        return ai::respond_with(
            "pre-commit",
            !failed,
            json!({
                "allowed_by_env": allowed_by_env,
                "adr_violations": adr_json,
                "link_findings": link_findings,
                "status_findings": status_findings,
                "advice": advice_list,
            }),
            if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            },
        );
    }

    if let Some(reason) = allowed_by_env {
        eprintln!("pre-commit: {ALLOW_ENV} により許可しました: {reason}");
    } else if adr_failed {
        for violation in &adr_violations {
            eprintln!("pre-commit: {}", violation.message);
        }
        eprintln!("{}", advice(&adr_violations));
    }
    for finding in &link_findings {
        eprintln!("pre-commit: {finding}");
    }
    if !link_findings.is_empty() {
        eprintln!("{LINKS_ADVICE}");
    }
    for finding in &status_findings {
        eprintln!("pre-commit: {finding}");
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// ステージされた追加・変更の .md のファイルの、ルートからの相対パスとインデックスの内容。
fn staged_documents(root: &Path) -> Option<Vec<(String, String)>> {
    let staged = git(
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--diff-filter=AM",
            "-z",
        ],
        root,
    )?;
    Some(
        staged
            .split(|&b| b == 0)
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .filter(|path| path.ends_with(".md"))
            .map(|path| {
                let content = git(&["show", &format!(":{path}")], root).unwrap_or_default();
                let content = String::from_utf8_lossy(&content).into_owned();
                (path, content)
            })
            .collect(),
    )
}

/// インデックスでシンボリックリンク（モード 120000）のパス（ADR 0020）。
fn symlinks_in_index(root: &Path) -> Option<HashSet<String>> {
    let entries = git(&["ls-files", "--stage", "-z"], root)?;
    Some(
        entries
            .split(|&b| b == 0)
            .map(|entry| String::from_utf8_lossy(entry).into_owned())
            .filter_map(|entry| {
                let (meta, path) = entry.split_once('\t')?;
                meta.starts_with("120000 ").then(|| path.to_owned())
            })
            .collect(),
    )
}

/// 作業ツリーでパスそのものがシンボリックリンクか（ADR 0020）。
fn is_symlink(root: &Path, path: &str) -> bool {
    root.join(path)
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
}

/// ステージされた追加・変更の .md のファイル（シンボリックリンクを除く）の、
/// インデックスの内容にあるADRの参照の誤り（ADR 0009、0019、0020）。
fn unlinked_in_index() -> Option<Vec<String>> {
    let (root, files) = work_tree_files()?;
    let adrs = adr_paths(&files);
    let symlinks = symlinks_in_index(&root)?;
    let findings = staged_documents(&root)?
        .into_iter()
        .filter(|(path, _)| !symlinks.contains(path))
        .flat_map(|(path, content)| {
            let (_, findings) = scan_document(&path, &content, &adrs);
            findings
                .into_iter()
                .map(move |f| format!("{path}:{}: {}", f.line, f.message()))
                .collect::<Vec<_>>()
        })
        .collect();
    Some(findings)
}

/// コミットメッセージのトレーラー `ADR-Guard-Allow` の、空でない最初の値（ADR 0008）。
fn allow_reason(commit: &str, cwd: &Path) -> Option<String> {
    let format = format!("--format=%(trailers:key={ALLOW_TRAILER},valueonly,separator=%x00)");
    let values = git(&["log", "-1", &format, commit], cwd)?;
    String::from_utf8_lossy(&values)
        .split('\0')
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_owned)
}

/// `<base>..<head>` のマージ以外の各コミットを、親コミットとの差分で検査する。
/// `<base>` がコミットとして存在しなければ（ブランチの新規作成など）、ルートコミットから検査する。
fn check_range(base: &str, head: &str, allow: Allow, ai: bool) -> ExitCode {
    let cwd = Path::new(".");
    let base_exists = git(
        &["rev-parse", "--verify", "-q", &format!("{base}^{{commit}}")],
        cwd,
    )
    .is_some();
    let range = if base_exists {
        format!("{base}..{head}")
    } else {
        head.to_owned()
    };
    let Some(commits) = git(&["rev-list", "--no-merges", "--reverse", &range], cwd) else {
        let msg = format!("コミットの範囲を取得できませんでした: {range}");
        return if ai {
            ai::error("check-range", &msg)
        } else {
            eprintln!("check-range: {msg}");
            ExitCode::FAILURE
        };
    };

    let mut checked_commits = 0usize;
    let mut commit_entries: Vec<Value> = Vec::new();
    let mut failures: Vec<Violation> = Vec::new();
    let mut failed = false;
    for commit in String::from_utf8_lossy(&commits).lines() {
        checked_commits += 1;
        let parent = format!("{commit}^");
        let Some(diff) = git(
            &[
                "diff-tree",
                "--root",
                "--no-commit-id",
                "-r",
                "--name-status",
                "--no-renames",
                "-z",
                commit,
            ],
            cwd,
        ) else {
            if ai {
                commit_entries.push(json!({
                    "commit": commit,
                    "allowed_by_trailer": null,
                    "status_findings": [],
                    "violations": [],
                    "error": "差分を取得できませんでした",
                }));
            } else {
                eprintln!("check-range: {commit}: 差分を取得できませんでした");
            }
            failed = true;
            continue;
        };
        let short = &commit[..commit.len().min(12)];
        let status_findings = lifecycle::check(&diff, &parent, commit, allow, cwd);
        if !status_findings.is_empty() {
            if !ai {
                for message in &status_findings {
                    eprintln!("check-range: {short}: {message}");
                }
            }
            failed = true;
        }
        let violations = violations(&diff, &parent, commit, allow, cwd);
        let (allowed_by_trailer, commit_violations) = if violations.is_empty() {
            (None, Vec::new())
        } else if let Some(reason) = allow_reason(commit, cwd) {
            if !ai {
                eprintln!("check-range: {short}: {ALLOW_TRAILER} により許可しました: {reason}");
            }
            (Some(reason), Vec::new())
        } else {
            if !ai {
                for violation in &violations {
                    eprintln!("check-range: {short}: {}", violation.message);
                }
            }
            let json_list: Vec<Value> = violations.iter().map(Violation::to_json).collect();
            failures.extend(violations);
            (None, json_list)
        };
        if ai
            && (allowed_by_trailer.is_some()
                || !status_findings.is_empty()
                || !commit_violations.is_empty())
        {
            commit_entries.push(json!({
                "commit": commit,
                "allowed_by_trailer": allowed_by_trailer,
                "status_findings": status_findings,
                "violations": commit_violations,
                "error": null,
            }));
        }
    }

    let ok = !(failed || !failures.is_empty());
    let code = if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };
    if ai {
        let advice_list = if failures.is_empty() {
            Vec::new()
        } else {
            advice_lines(&failures)
        };
        return ai::respond_with(
            "check-range",
            ok,
            json!({
                "range": range,
                "checked_commits": checked_commits,
                "commits": commit_entries,
                "advice": advice_list,
            }),
            code,
        );
    }
    if !failures.is_empty() {
        eprintln!("{}", advice(&failures));
    }
    code
}

/// 作業ツリーにあるファイルの、リポジトリのルートとルートからの相対パスの昇順の一覧。
/// 追跡されているファイルと、追跡されていないが無視もされていないファイルを対象にする。
fn work_tree_files() -> Option<(PathBuf, Vec<String>)> {
    work_tree_files_in(Path::new("."))
}

/// `dir` を含む作業ツリーの根と、その中のファイル（ADR 0033）。
fn work_tree_files_in(dir: &Path) -> Option<(PathBuf, Vec<String>)> {
    let top = git(&["rev-parse", "--show-toplevel"], dir)?;
    let root = PathBuf::from(String::from_utf8_lossy(&top).trim());
    let files = git(
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ],
        &root,
    )?;
    let mut paths: Vec<String> = files
        .split(|&b| b == 0)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .filter(|path| !path.is_empty() && root.join(path).is_file())
        .collect();
    paths.sort();
    paths.dedup();
    Some((root, paths))
}

/// ADR（`.md`）のパス。
fn adr_paths(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|path| is_adr_path(path) && path.ends_with(".md"))
        .cloned()
        .collect()
}

/// 作業ツリーにあるADR（`.md`）の、リポジトリのルートとルートからの相対パスの昇順の一覧。
fn adr_files() -> Option<(PathBuf, Vec<String>)> {
    let (root, files) = work_tree_files()?;
    Some((root, adr_paths(&files)))
}

/// ADRのファイル名の先頭の番号（`0001-x.md` なら `0001`）。ADRでなければNone。
fn adr_number(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    let number = name.get(..4)?;
    (is_adr_path(path) && number.bytes().all(|b| b.is_ascii_digit()) && name[4..].starts_with('-'))
        .then_some(number)
}

/// 文書のADRの参照を調べる。`adrs` は参照先を探すADRのパスの一覧（ADR 0009、0019）。
fn scan_document(path: &str, content: &str, adrs: &[String]) -> (String, Vec<links::Finding>) {
    links::check(path, content, adrs, adr_number(path))
}

fn link_commits(root: &Path, repo: Option<&str>, content: String) -> (String, Vec<commits::Hit>) {
    match repo {
        Some(repo) => {
            let texts: Vec<&str> = commits::candidates(&content)
                .into_iter()
                .map(|c| c.text)
                .collect();
            commits::link(&content, repo, &commits::resolve(root, &texts))
        }
        None => (content, Vec::new()),
    }
}

/// `adr-guard links [--fix [--include-committed]] [--commits]`（ADR 0009、0017、0037）。
fn links(fix: bool, include_committed: bool, commits: bool, ai: bool) -> ExitCode {
    let fail_err = |message: &str| -> ExitCode {
        if ai {
            ai::error("links", message)
        } else {
            eprintln!("links: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, files)) = work_tree_files() else {
        return fail_err("文書を列挙できませんでした");
    };
    let repo = if commits {
        let Some(repo) = commits::origin_repo(&root) else {
            return fail_err("origin が GitHub のリポジトリではありません");
        };
        Some(repo)
    } else {
        None
    };
    let adrs = adr_paths(&files);
    let committed: HashSet<String> = git(&["ls-tree", "-r", "--name-only", "-z", "HEAD"], &root)
        .map(|out| {
            out.split(|&b| b == 0)
                .map(|f| String::from_utf8_lossy(f).into_owned())
                .collect()
        })
        .unwrap_or_default();

    let mut remaining = 0usize;
    let mut fixed_files: Vec<Value> = Vec::new();
    let mut finding_entries: Vec<Value> = Vec::new();
    // シンボリックリンクは実体のパスで検査する（ADR 0020）
    for path in files
        .iter()
        .filter(|path| path.ends_with(".md") && !is_symlink(&root, path))
    {
        let Ok(content) = std::fs::read_to_string(root.join(path)) else {
            continue;
        };
        let (fixed, findings) = scan_document(path, &content, &adrs);
        // コミットハッシュ（ADR 0017）。ADRの参照の置きかえは行数を変えないため、行番号は元の文書と同じ
        let (fixed, hits) = link_commits(&root, repo.as_deref(), fixed);
        if findings.is_empty() && hits.is_empty() {
            continue;
        }
        let record = is_record_path(path);
        let protected = (is_adr_path(path) || record) && committed.contains(path);
        let (fixable, unfixable): (Vec<_>, Vec<_>) =
            findings.iter().partition(|finding| finding.fixable());
        // 直せない誤り（ADR 0019）は、--fix でも報告する
        for finding in &unfixable {
            if ai {
                finding_entries.push(json!({
                    "path": path,
                    "line": finding.line,
                    "message": finding.message(),
                    "fixable": false,
                    "protected": protected,
                }));
            } else {
                eprintln!("{path}:{}: {}", finding.line, finding.message());
            }
        }
        remaining += unfixable.len();
        let mut fixable: Vec<(usize, String)> = fixable
            .iter()
            .map(|finding| (finding.line, finding.message()))
            .chain(hits.iter().map(|hit| (hit.line, hit.message())))
            .collect();
        fixable.sort_by_key(|&(line, _)| line);
        if fixable.is_empty() {
            continue;
        }
        if fix && (!protected || include_committed) {
            if std::fs::write(root.join(path), fixed).is_err() {
                return fail_err(&format!("書きかえられませんでした: {path}"));
            }
            if ai {
                fixed_files.push(json!({
                    "path": path,
                    "count": fixable.len(),
                    "committed_record": protected && record,
                }));
            } else {
                eprintln!("{path}: {}件の参照をリンクにしました", fixable.len());
                if protected && record {
                    eprintln!(
                        "{path}: コミット済みの記録です。コミットには {ALLOW_TRAILER} のトレーラーが要ります"
                    );
                }
            }
            continue;
        }
        let note = match (fix, record) {
            (false, _) => "",
            (true, false) => "（コミット済みのADR。--include-committed で修正できます）",
            (true, true) => "（コミット済みの記録。--include-committed で修正できます）",
        };
        for (line, message) in &fixable {
            if ai {
                finding_entries.push(json!({
                    "path": path,
                    "line": line,
                    "message": message,
                    "fixable": true,
                    "protected": protected,
                }));
            } else {
                eprintln!("{path}:{line}: {message}{note}");
            }
        }
        remaining += fixable.len();
    }
    if ai {
        let ok = remaining == 0;
        let mut advice_list: Vec<&str> = Vec::new();
        if !ok {
            advice_list.push(LINKS_ADVICE);
            if commits {
                advice_list.push(COMMITS_ADVICE);
            }
        }
        return ai::respond_with(
            "links",
            ok,
            json!({
                "fix": fix,
                "include_committed": include_committed,
                "commits": commits,
                "fixed_files": fixed_files,
                "findings": finding_entries,
                "advice": advice_list,
            }),
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            },
        );
    }
    if remaining > 0 {
        eprintln!("{LINKS_ADVICE}");
        if commits {
            eprintln!("{COMMITS_ADVICE}");
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// `adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits]`（ADR 0039）。
fn fix(dry_run: bool, adr_links: bool, broken_links: bool, commits: bool, ai: bool) -> ExitCode {
    let fail_err = |message: &str| -> ExitCode {
        if ai {
            ai::error("fix", message)
        } else {
            eprintln!("fix: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, files)) = work_tree_files() else {
        return fail_err("ADRを列挙できませんでした");
    };
    let all = !adr_links && !broken_links && !commits;
    let run_adr_links = all || adr_links;
    let run_broken_links = all || broken_links;
    let want_commits = all || commits;
    let repo = if want_commits {
        match commits::origin_repo(&root) {
            Some(repo) => Some(repo),
            None if commits => {
                return fail_err("origin が GitHub のリポジトリではありません");
            }
            None => None,
        }
    } else {
        None
    };

    let mut checks: Vec<&'static str> = Vec::new();
    if run_adr_links {
        checks.push("adr-links");
    }
    if run_broken_links {
        checks.push("broken-links");
    }
    if repo.is_some() {
        checks.push("commits");
    }

    let adrs = adr_paths(&files);
    let broken_ctx = run_broken_links.then(|| links::BrokenLinkContext::new(&adrs, &files));
    let mut unfixable_count = 0usize;
    let mut updated_files: Vec<Value> = Vec::new();
    let mut unfixable_entries: Vec<Value> = Vec::new();

    // シンボリックリンクは実体のパスで検査する（ADR 0020）
    for path in adrs.iter().filter(|path| !is_symlink(&root, path)) {
        let Ok(mut current) = std::fs::read_to_string(root.join(path)) else {
            return fail_err(&format!("読めませんでした: {path}"));
        };
        let mut fix_count = 0usize;
        let mut file_unfixable: Vec<(usize, &'static str, String)> = Vec::new();

        if run_adr_links {
            let (fixed, findings) = scan_document(path, &current, &adrs);
            for finding in findings {
                if finding.fixable() {
                    fix_count += 1;
                } else {
                    file_unfixable.push((finding.line, "adr-link", finding.message()));
                }
            }
            current = fixed;
        }

        if let Some(ctx) = &broken_ctx {
            let (fixed, count, broken) = ctx.check(path, &current, adr_number(path));
            fix_count += count;
            for b in broken {
                file_unfixable.push((b.line, "broken-link", b.message()));
            }
            current = fixed;
        }

        if repo.is_some() {
            let (fixed, hits) = link_commits(&root, repo.as_deref(), current);
            fix_count += hits.len();
            current = fixed;
        }

        file_unfixable.sort_by_key(|(line, _, _)| *line);
        for (line, kind, message) in file_unfixable {
            if ai {
                unfixable_entries.push(json!({
                    "path": path,
                    "line": line,
                    "kind": kind,
                    "message": message,
                }));
            } else {
                eprintln!("{path}:{line}: {message}");
            }
            unfixable_count += 1;
        }

        if fix_count > 0 {
            if !dry_run && std::fs::write(root.join(path), &current).is_err() {
                return fail_err(&format!("書きかえられませんでした: {path}"));
            }
            if ai {
                updated_files.push(json!({
                    "path": path,
                    "count": fix_count,
                }));
            } else if dry_run {
                eprintln!("{path}: {fix_count}件を修正予定です");
            } else {
                eprintln!("{path}: {fix_count}件を修正しました");
            }
        }
    }

    let ok = unfixable_count == 0;
    let code = if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };
    if ai {
        return ai::respond_with(
            "fix",
            ok,
            json!({
                "dry_run": dry_run,
                "checks": checks,
                "updated_files": updated_files,
                "unfixable": unfixable_entries,
            }),
            code,
        );
    }
    code
}

/// 行を標準出力に書く。パイプの先が閉じていても失敗にしない。
fn print_lines(lines: impl Iterator<Item = String>) -> ExitCode {
    let out: String = lines.map(|line| line + "\n").collect();
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    ExitCode::SUCCESS
}

/// 呼び出し元を基準に、作業ツリー内のシンボリックリンクを経由しない範囲を求める（ADR 0029）。
fn scoped_directory(root: &Path, scope: &str) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(scope)
        .map_err(|error| format!("ディレクトリを解決できませんでした: {error}"))?;
    let mut path = PathBuf::new();
    for component in absolute.components() {
        path.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let metadata = std::fs::symlink_metadata(&path)
            .map_err(|error| format!("ディレクトリを解決できませんでした: {error}"))?;
        if metadata.file_type().is_symlink() {
            return Err("シンボリックリンクをたどれません".into());
        }
        if !metadata.is_dir() {
            return Err("ディレクトリではありません".into());
        }
    }
    let path = absolute
        .canonicalize()
        .map_err(|error| format!("ディレクトリを解決できませんでした: {error}"))?;
    let root = root
        .canonicalize()
        .map_err(|error| format!("作業ツリーを解決できませんでした: {error}"))?;
    path.strip_prefix(&root)
        .map(Path::to_path_buf)
        .map_err(|_| "作業ツリーの外にあります".into())
}

/// `include` を満たすステータスのADRを出力する。`--status` なら `<ステータス><タブ><パス>`、
/// `--paths` なら現在のディレクトリからの相対パス、そうでなければリポジトリの根からのパスだけを出力する
/// （ADR 0035、0037）。ステータスの行が無いか2つ以上あれば、ステータスを空（JSON では `null`）にする（ADR 0007、0012）。
fn print_adrs(
    command: &str,
    output: Output,
    scope: Option<&str>,
    ai: bool,
    include: impl Fn(Option<&status::StatusLine>) -> bool,
) -> ExitCode {
    let fail_err = |message: String| -> ExitCode {
        if ai {
            ai::error(command, &message)
        } else {
            eprintln!("{command}: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, paths)) = adr_files() else {
        return fail_err("ADRを列挙できませんでした".to_owned());
    };
    let base = match output {
        Output::Paths => match (std::env::current_dir(), root.canonicalize()) {
            (Ok(cwd), Ok(root)) => cwd.canonicalize().ok().map(|cwd| (cwd, root)),
            _ => None,
        },
        _ => None,
    };
    if output == Output::Paths && base.is_none() {
        return fail_err("現在のディレクトリを解決できませんでした".to_owned());
    }
    let directory = match scope.map(|path| scoped_directory(&root, path)).transpose() {
        Ok(directory) => directory,
        Err(error) => {
            return fail_err(format!("{}: {error}", scope.unwrap_or_default()));
        }
    };
    let selected = paths
        .into_iter()
        .filter(|path| {
            directory
                .as_ref()
                .is_none_or(|directory| Path::new(path).starts_with(directory))
        })
        .filter_map(|path| {
            let content = std::fs::read(root.join(&path))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default();
            let line = status::status(&content);
            include(line.as_ref()).then(|| {
                let (raw, depends) = match line {
                    Some(l) => (Some(l.raw.to_owned()), l.depends),
                    None => (None, Vec::new()),
                };
                (path, raw, depends)
            })
        });
    if ai {
        let items: Vec<Value> = selected
            .map(|(path, raw, depends)| match (&base, output) {
                (Some((cwd, root)), _) => {
                    json!({ "path": relpath::relative_path(cwd, &root.join(&path)) })
                }
                (None, Output::Status) => {
                    json!({ "path": path, "status": raw, "depends": depends })
                }
                (None, _) => json!({ "path": path }),
            })
            .collect();
        return ai::ok(
            command,
            json!({
                "recursive": false,
                "mode": output.name(),
                "items": items,
            }),
        );
    }
    print_lines(selected.map(|(path, raw, _)| match (&base, output) {
        (Some((cwd, root)), _) => relpath::relative_path(cwd, &root.join(&path)),
        (None, Output::Status) => format!("{}\t{path}", raw.as_deref().unwrap_or("")),
        (None, _) => path,
    }))
}

fn is_any(_: Option<&status::StatusLine>) -> bool {
    true
}

/// 実装待ちのADRか（ADR 0016、0025）。
fn is_unimplemented(line: Option<&status::StatusLine>) -> bool {
    line.is_some_and(|line| {
        matches!(
            line.status,
            status::Status::AcceptedNotImplemented | status::Status::SupersededPending(_)
        )
    })
}

fn is_proposed(line: Option<&status::StatusLine>) -> bool {
    line.is_some_and(|line| line.status == status::Status::Proposed)
}

fn list(output: Output, ai: bool) -> ExitCode {
    print_adrs("list", output, None, ai, is_any)
}

/// 実装待ちのADRを、必要なら指定のディレクトリ以下から一覧する（ADR 0016、0025、0029）。
fn unimplemented(output: Output, scope: Option<&str>, ai: bool) -> ExitCode {
    print_adrs("unimplemented", output, scope, ai, is_unimplemented)
}

fn proposed(output: Output, ai: bool) -> ExitCode {
    print_adrs("proposed", output, None, ai, is_proposed)
}

/// `adr-guard check-numbers`：作業ツリーのADRの番号の重複を検査する（ADR 0018、0037）。
fn check_numbers(ai: bool) -> ExitCode {
    let Some((_, paths)) = adr_files() else {
        return if ai {
            ai::error("check-numbers", "ADRを列挙できませんでした")
        } else {
            eprintln!("check-numbers: ADRを列挙できませんでした");
            ExitCode::FAILURE
        };
    };
    let found = numbers::duplicates(&paths);
    let advice_text = "adr-guard renumber で修復できます。";
    if ai {
        let ok = found.is_empty();
        let duplicates: Vec<Value> = found
            .iter()
            .map(|d| {
                json!({
                    "dir": d.dir,
                    "number": d.number,
                    "files": d.files,
                })
            })
            .collect();
        return ai::respond_with(
            "check-numbers",
            ok,
            json!({
                "duplicates": duplicates,
                "advice": (!ok).then_some(advice_text),
            }),
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            },
        );
    }
    for duplicate in &found {
        eprintln!(
            "check-numbers: {}: ADR {} が重複しています: {}",
            duplicate.dir,
            duplicate.number,
            duplicate.files.join(", ")
        );
    }
    if found.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!("{advice_text}");
    ExitCode::FAILURE
}

/// ADRが最初に追加されたコミットの時刻。未コミットならNone。
fn added_at(root: &Path, path: &str) -> Option<i64> {
    let out = git(
        &[
            "log",
            "--diff-filter=A",
            "--format=%ct",
            "--reverse",
            "--",
            path,
        ],
        root,
    )?;
    String::from_utf8_lossy(&out)
        .lines()
        .next()?
        .trim()
        .parse()
        .ok()
}

/// `adr-guard renumber [--dry-run]`：重複したADRの番号を振りなおす（ADR 0018、0037）。
fn renumber(dry_run: bool, ai: bool) -> ExitCode {
    let fail_err = |message: String| -> ExitCode {
        if ai {
            ai::error("renumber", &message)
        } else {
            eprintln!("renumber: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, files)) = work_tree_files() else {
        return fail_err("ADRを列挙できませんでした".to_owned());
    };
    let adrs = adr_paths(&files);
    let renames = numbers::plan(&adrs, |path| added_at(&root, path));
    let renames_json = || -> Vec<Value> {
        renames
            .iter()
            .map(|r| {
                json!({
                    "dir": r.dir,
                    "old_file": r.old_file,
                    "new_file": r.new_file,
                })
            })
            .collect()
    };
    if !ai {
        for rename in &renames {
            eprintln!("{}: {} -> {}", rename.dir, rename.old_file, rename.new_file);
        }
    }
    if renames.is_empty() || dry_run {
        if ai {
            return ai::ok(
                "renumber",
                json!({
                    "dry_run": dry_run,
                    "renames": renames_json(),
                    "fixed_links": 0,
                    "warnings": [],
                }),
            );
        }
        return ExitCode::SUCCESS;
    }

    for rename in &renames {
        let old = root.join(rename.old_path());
        let Ok(content) = std::fs::read_to_string(&old) else {
            return fail_err(format!("読めませんでした: {}", rename.old_path()));
        };
        let content = numbers::rewrite_title(&content, &rename.old_number, &rename.new_number);
        if std::fs::write(root.join(rename.new_path()), content).is_err()
            || std::fs::remove_file(&old).is_err()
        {
            return fail_err(format!("書きかえられませんでした: {}", rename.old_path()));
        }
    }

    // シンボリックリンクは書きかえない（ADR 0020）
    let docs = files
        .iter()
        .filter(|path| path.ends_with(".md") && !is_record_path(path) && !is_symlink(&root, path));
    let mut fixed = 0;
    let mut warnings: Vec<Value> = Vec::new();
    for path in docs {
        let path = renames
            .iter()
            .find(|rename| rename.old_path() == *path)
            .map_or(path.clone(), numbers::Rename::new_path);
        let Ok(content) = std::fs::read_to_string(root.join(&path)) else {
            continue;
        };
        let (rewritten, count) = numbers::rewrite_links(&path, &content, &renames);
        if count > 0 {
            if std::fs::write(root.join(&path), &rewritten).is_err() {
                return fail_err(format!("書きかえられませんでした: {path}"));
            }
            fixed += count;
        }
        let candidates = links::candidate_dirs(&path);
        // ADR自身の番号（タイトルの行など）は参照ではない（ADR 0009）
        let own = adr_number(&path).map(str::to_owned);
        for (line, number) in links::unlinked_numbers(&rewritten) {
            if own.as_deref() == Some(number.as_str()) {
                continue;
            }
            let ambiguous = renames
                .iter()
                .any(|rename| rename.old_number == number && candidates.contains(&rename.dir));
            if ambiguous {
                let message =
                    format!("ADR {number} はどちらのADRを指すか分からないため、直していません");
                if ai {
                    warnings.push(json!({
                        "path": path,
                        "line": line,
                        "number": number,
                        "message": message,
                    }));
                } else {
                    eprintln!("{path}:{line}: {message}");
                }
            }
        }
    }
    if ai {
        return ai::ok(
            "renumber",
            json!({
                "dry_run": dry_run,
                "renames": renames_json(),
                "fixed_links": fixed,
                "warnings": warnings,
            }),
        );
    }
    eprintln!("{fixed}件の参照を直しました");
    ExitCode::SUCCESS
}

/// `adr-guard check-status`：作業ツリーのすべてのADRのステータスの行の数を検査する（ADR 0012、0037）。
fn check_status(ai: bool) -> ExitCode {
    let Some((root, paths)) = adr_files() else {
        return if ai {
            ai::error("check-status", "ADRを列挙できませんでした")
        } else {
            eprintln!("check-status: ADRを列挙できませんでした");
            ExitCode::FAILURE
        };
    };
    let violations: Vec<(String, String)> = paths
        .iter()
        .flat_map(|path| {
            let content = std::fs::read(root.join(path))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default();
            status::count_violations(path, &content)
                .into_iter()
                .map(|message| (path.clone(), message))
        })
        .collect();
    if ai {
        let ok = violations.is_empty();
        let list: Vec<Value> = violations
            .iter()
            .map(|(path, message)| json!({ "path": path, "message": message }))
            .collect();
        return ai::respond_with(
            "check-status",
            ok,
            json!({ "violations": list }),
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            },
        );
    }
    for (_, violation) in &violations {
        eprintln!("check-status: {violation}");
    }
    if violations.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `..` や `.` を字句的に取り除く。存在しないパスも扱えるようにcanonicalizeは使わない。
fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn resolve(path: &Path) -> PathBuf {
    let path = lexical_normalize(path);
    // シンボリックリンク（macOSの/tmpなど）を解決するため、存在する最も深い祖先をcanonicalizeする
    let mut existing = path.as_path();
    let mut rest = Vec::new();
    loop {
        if let Ok(canonical) = existing.canonicalize() {
            return rest.iter().rev().fold(canonical, |acc, c| acc.join(c));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return path,
        }
    }
}

fn apply_edit(text: &str, edit: &Value) -> String {
    let old = edit["old_string"].as_str().unwrap_or_default();
    let new = edit["new_string"].as_str().unwrap_or_default();
    if edit["replace_all"].as_bool().unwrap_or(false) {
        text.replace(old, new)
    } else {
        text.replacen(old, new, 1)
    }
}

/// ツール実行後のファイル内容を計算する。対象外のツールならNone。
fn simulate(tool: &str, input: &Value, current: &str) -> Option<String> {
    match tool {
        "Write" => Some(input["content"].as_str().unwrap_or_default().to_owned()),
        "Edit" => Some(apply_edit(current, input)),
        "MultiEdit" => Some(
            input["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .fold(current.to_owned(), |acc, edit| apply_edit(&acc, edit)),
        ),
        _ => None,
    }
}

fn hook_respond(command: &str, violations: Vec<Violation>, ai: bool) -> ExitCode {
    if ai {
        if violations.is_empty() {
            return ai::ok(
                command,
                json!({
                    "decision": "allow",
                    "violations": [],
                    "advice": [],
                }),
            );
        }
        let advice = hook_advice_lines(&violations);
        let list: Vec<Value> = violations.iter().map(Violation::to_json).collect();
        return ai::respond_with(
            command,
            false,
            json!({
                "decision": "deny",
                "violations": list,
                "advice": advice,
            }),
            ExitCode::from(2),
        );
    }
    if violations.is_empty() {
        return ExitCode::SUCCESS;
    }
    let advice = hook_advice_lines(&violations);
    let text: Vec<&str> = violations
        .iter()
        .map(|v| v.message.as_str())
        .chain(advice)
        .collect();
    eprintln!("{}", text.join("\n"));
    ExitCode::from(2)
}

fn claude_hook_violations(allow: Allow) -> Vec<Violation> {
    let mut stdin = String::new();
    if std::io::stdin().read_to_string(&mut stdin).is_err() {
        return Vec::new();
    }
    let Ok(payload) = serde_json::from_str::<Value>(&stdin) else {
        return Vec::new();
    };
    let tool = payload["tool_name"].as_str().unwrap_or_default();
    let input = &payload["tool_input"];
    let Some(file_path) = input["file_path"].as_str() else {
        return Vec::new();
    };

    let project_dir = std::env::var_os("CLAUDE_PROJECT_DIR")
        .map(PathBuf::from)
        .or_else(|| payload["cwd"].as_str().map(PathBuf::from))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let Some(top) = git(&["rev-parse", "--show-toplevel"], &project_dir) else {
        return Vec::new();
    };
    let root = resolve(Path::new(String::from_utf8_lossy(&top).trim()));

    let abs_path = resolve(&project_dir.join(file_path));
    let Ok(rel_path) = abs_path.strip_prefix(&root) else {
        return Vec::new();
    };
    let rel_path = rel_path.to_string_lossy();
    let record = is_record_path(&rel_path);
    if !is_adr_path(&rel_path) && !record {
        return Vec::new();
    }

    let Some(committed) = git(&["show", &format!("HEAD:{rel_path}")], &root) else {
        // 未コミットのADRと記録は自由に編集できる
        return Vec::new();
    };

    let current = std::fs::read_to_string(&abs_path).unwrap_or_default();
    let updated = simulate(tool, input, &current);
    // 記録には例外を設けない（ADR 0013）
    let allowed = match (&updated, record) {
        (Some(updated), false) => allowed_change(&committed, updated.as_bytes(), allow),
        (Some(updated), true) => committed == updated.as_bytes(),
        (None, _) => false,
    };
    if allowed {
        return Vec::new();
    }
    let message = if record {
        record_change_violation(&rel_path)
    } else {
        change_violation(&rel_path, allow)
    };
    vec![Violation { record, message }]
}

fn claude_hook(allow: Allow, ai: bool) -> ExitCode {
    hook_respond("claude-hook", claude_hook_violations(allow), ai)
}

/// コミット済みのADRか記録のHEADの内容と、記録かどうか。対象外ならNone（ADR 0021）。
struct Committed {
    rel_path: String,
    content: Vec<u8>,
    record: bool,
}

fn committed(root: &Path, base: &Path, path: &str) -> Option<Committed> {
    let abs_path = resolve(&base.join(path));
    let rel_path = abs_path
        .strip_prefix(root)
        .ok()?
        .to_string_lossy()
        .into_owned();
    let record = is_record_path(&rel_path);
    if !is_adr_path(&rel_path) && !record {
        return None;
    }
    let content = git(&["show", &format!("HEAD:{rel_path}")], root)?;
    Some(Committed {
        rel_path,
        content,
        record,
    })
}

/// パッチの1つのハンクの違反。
fn hunk_violations(hunk: &patch::Hunk, root: &Path, base: &Path, allow: Allow) -> Vec<Violation> {
    let find = |path: &str| committed(root, base, path);
    let removal = |c: Committed| Violation {
        message: removal_violation(&c.rel_path, c.record),
        record: c.record,
    };
    let change = |c: &Committed| Violation {
        message: if c.record {
            record_change_violation(&c.rel_path)
        } else {
            change_violation(&c.rel_path, allow)
        },
        record: c.record,
    };
    match hunk {
        patch::Hunk::Add { path, contents } => find(path)
            .filter(|c| {
                if c.record {
                    c.content != contents.as_bytes()
                } else {
                    !allowed_change(&c.content, contents.as_bytes(), allow)
                }
            })
            .map(|c| change(&c))
            .into_iter()
            .collect(),
        patch::Hunk::Delete { path } => find(path).map(removal).into_iter().collect(),
        patch::Hunk::Update {
            path,
            move_to: Some(to),
            ..
        } => [path, to]
            .into_iter()
            .filter_map(|p| find(p))
            .map(removal)
            .collect(),
        patch::Hunk::Update {
            path,
            move_to: None,
            removed,
            added,
        } => find(path)
            .filter(|c| {
                let status_only = allow.status
                    && !c.record
                    && removed
                        .iter()
                        .chain(added)
                        .all(|line| status::is_status_line(line.as_bytes()));
                let unchanged = removed.is_empty() && added.is_empty();
                !(status_only || unchanged)
            })
            .map(|c| change(&c))
            .into_iter()
            .collect(),
    }
}

fn codex_hook_violations(allow: Allow) -> Vec<Violation> {
    let mut stdin = String::new();
    if std::io::stdin().read_to_string(&mut stdin).is_err() {
        return Vec::new();
    }
    let Ok(payload) = serde_json::from_str::<Value>(&stdin) else {
        return Vec::new();
    };
    if !matches!(payload["tool_name"].as_str(), Some("apply_patch" | "Bash")) {
        return Vec::new();
    }
    let Some(hunks) = payload["tool_input"]["command"]
        .as_str()
        .and_then(patch::parse)
    else {
        return Vec::new();
    };
    let Some(base) = payload["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
    else {
        return Vec::new();
    };
    let Some(top) = git(&["rev-parse", "--show-toplevel"], &base) else {
        return Vec::new();
    };
    let root = resolve(Path::new(String::from_utf8_lossy(&top).trim()));

    hunks
        .iter()
        .flat_map(|hunk| hunk_violations(hunk, &root, &base, allow))
        .collect()
}

/// Codex の PreToolUse hook（ADR 0021、0037）。`apply_patch` と、パッチを含む `Bash` を検査する。
fn codex_hook(allow: Allow, ai: bool) -> ExitCode {
    hook_respond("codex-hook", codex_hook_violations(allow), ai)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adr_paths() {
        let adr = [
            "docs/adr/0001-a.md",
            "docs/adr/adr/a.md",
            "docs/server/adr/0001-a.md",
            "docs/server/adr/images/a.png",
            // ADR 0011
            "packages/server/docs/adr/0001-a.md",
            "apps/web/docs/adr/0001-a.md",
            "packages/server/docs/api/adr/0001-a.md",
            "src/docs/server/adr/a.md",
            // ADR 0014
            "docs/adrs/0001-a.md",
            "docs/decisions/0001-a.md",
            "docs/decision/0001-a.md",
            "docs/server/adrs/0001-a.md",
            "packages/server/docs/adrs/0001-a.md",
            "packages/server/docs/decisions/0001-a.md",
        ];
        for path in adr {
            assert!(is_adr_path(path), "{path}");
        }
    }

    #[test]
    fn non_adr_paths() {
        let non_adr = [
            "docs/adr",
            "docs/adr.md",
            "docs/server/adr",
            "docs/server/adr.md",
            "docs/server/other/a.md",
            "docs/a/b/adr/0001-a.md",
            "docs//adr/0001-a.md",
            "docs/specifications.md",
            "README.md",
            // ADR 0011
            "packages/server/docs/a/b/adr/0001-a.md",
            "packages/server/adr/0001-a.md",
            "packages//docs/adr/0001-a.md",
            // ADR 0014
            "docs/adr-old/a.md",
            "docs/architecture/a.md",
            "docs/decided/a.md",
            "docs/Decisions/a.md",
            "docs/ADR/0001-a.md",
            "docs/audits/a.md",
            "docs/benchmark/v1.json",
        ];
        for path in non_adr {
            assert!(!is_adr_path(path), "{path}");
        }
    }

    const PROPOSED: &str = "提案";

    /// ステータスの行の元の値（ADR 0012 で `status::status` の戻り値が StatusLine になったための読みかえ）。
    fn status(content: &str) -> Option<&str> {
        status::status(content).map(|line| line.raw)
    }

    #[test]
    fn status_values() {
        let cases = [
            ("# t\n\nステータス: 提案\n\n本文\n", Some("提案")),
            ("ステータス:提案\n", Some("提案")),
            (
                "ステータス: 提案（レビュー中） \n",
                Some("提案（レビュー中）"),
            ),
            ("ステータス: 提案\r\n", Some("提案")),
            // ステータスの行が2つ以上あれば None（ADR 0012）
            ("ステータス: 採択\nステータス: 提案\n", None),
            ("本文\n", None),
            ("ステータス：提案\n", None),
            ("前置き ステータス: 提案\n", None),
        ];
        for (content, expected) in cases {
            assert_eq!(status(content), expected, "{content:?}");
        }
    }

    #[test]
    fn non_proposed_statuses() {
        for content in [
            "ステータス: 採択\n",
            "ステータス: 採択→ADRのディレクトリはADR 0002\n",
            "ステータス: 却下\n",
            "ステータス: 破棄\n",
        ] {
            assert!(!status(content).unwrap().starts_with(PROPOSED), "{content}");
        }
    }

    #[test]
    fn status_line_only_change_is_allowed() {
        assert!(only_status_changed(
            "# t\n\nステータス: 提案\n\n本文\n".as_bytes(),
            "# t\n\nステータス: 採択\n\n本文\n".as_bytes(),
        ));
    }

    #[test]
    fn body_change_is_rejected() {
        assert!(!only_status_changed(
            "ステータス: 提案\n本文\n".as_bytes(),
            "ステータス: 提案\n改変\n".as_bytes(),
        ));
    }

    #[test]
    fn trailing_newline_change_is_rejected() {
        assert!(!only_status_changed(b"a\n", b"a"));
    }

    const NONE: Allow = Allow {
        status: false,
        links: false,
        renumber: false,
    };
    const STATUS: Allow = Allow {
        status: true,
        links: false,
        renumber: false,
    };
    const LINKS: Allow = Allow {
        status: false,
        links: true,
        renumber: false,
    };
    const BOTH: Allow = Allow {
        status: true,
        links: true,
        renumber: false,
    };

    #[test]
    fn allowed_changes_by_option() {
        let before = "ステータス: 提案\n\nADR 0001 本文\n";
        let status = "ステータス: 採択\n\nADR 0001 本文\n";
        let link = "ステータス: 提案\n\n[ADR 0001](0001-a.md) 本文\n";
        let both = "ステータス: 採択\n\n[ADR 0001](0001-a.md) 本文\n";
        let body = "ステータス: 採択\n\n[ADR 0001](0001-a.md) 改変\n";
        let cases = [
            (before, [true, true, true, true]),
            (status, [false, true, false, true]),
            (link, [false, false, true, true]),
            (both, [false, false, false, true]),
            (body, [false, false, false, false]),
        ];
        for (after, expected) in cases {
            let actual = [NONE, STATUS, LINKS, BOTH]
                .map(|allow| allowed_change(before.as_bytes(), after.as_bytes(), allow));
            assert_eq!(actual, expected, "{after}");
        }
    }

    #[test]
    fn link_only_changes() {
        let plain = "ステータス: 採択\n\nADR 0001 と ADR 0005、0006\n";
        for after in [
            "ステータス: 採択\n\n[ADR 0001](0001-a.md) と ADR 0005、0006\n",
            "ステータス: 採択\n\n[ADR 0001](0001-a.md) と [ADR 0005](0005-e.md)、[0006](0006-f.md)\n",
            "ステータス: 採択→ADR 0002\n\n[ADR 0001](0001-a.md) と ADR 0005、0006\n",
        ] {
            assert!(
                allowed_change(plain.as_bytes(), after.as_bytes(), BOTH),
                "{after}"
            );
            assert!(
                !allowed_change(plain.as_bytes(), after.as_bytes(), STATUS),
                "{after}"
            );
        }
        // リンクを外す、リンク先を変える
        let linked = "[ADR 0001](0001-a.md)\n";
        for after in ["ADR 0001\n", "[ADR 0001](../adr/0001-a.md)\n"] {
            assert!(
                allowed_change(linked.as_bytes(), after.as_bytes(), BOTH),
                "{after}"
            );
            assert!(
                !allowed_change(linked.as_bytes(), after.as_bytes(), STATUS),
                "{after}"
            );
        }
    }

    #[test]
    fn link_changes_allowed_by_allow_links() {
        // ADR 0015 の表（許可するもの）
        let allowed = [
            (
                "[仕様](../specifications.md)\n",
                "[仕様](../../docs/specifications.md)\n",
            ),
            (
                "[本家](https://github.com/a/b/blob/master/x.md)\n",
                "[本家](https://github.com/a/b/blob/main/x.md)\n",
            ),
            ("![図](images/a.png)\n", "![図](assets/a.png)\n"),
            (
                "本文\n\n[1]: https://example.com/old\n",
                "本文\n\n[1]: https://example.com/new \"タイトル\"\n",
            ),
            ("[ADR 0001](0001-a.md)\n", "ADR 0001\n"),
            ("[仕様](a.md)\n", "仕様\n"),
            ("仕様\n", "[仕様](a.md)\n"),
            ("仕様\n", "[仕様][1]\n[1]: a.md\n"),
            ("[a](x) と [b](y)\n", "[a](z) と b\n"),
        ];
        for (before, after) in allowed {
            assert!(
                allowed_change(before.as_bytes(), after.as_bytes(), LINKS),
                "{before:?} -> {after:?}"
            );
            assert!(
                !allowed_change(before.as_bytes(), after.as_bytes(), NONE),
                "{before:?} -> {after:?}"
            );
        }
    }

    #[test]
    fn link_changes_rejected_by_allow_links() {
        // ADR 0015 の表（許可しないもの）
        let rejected = [
            ("[仕様](a.md)\n", "[仕様書](a.md)\n"),
            ("![図](a.png)\n", "図\n"),
            ("<https://example.com/old>\n", "<https://example.com/new>\n"),
            ("https://example.com/old\n", "https://example.com/new\n"),
            ("`[仕様](a.md)`\n", "`[仕様](b.md)`\n"),
            ("本文\n[1]: a.md\n", "本文\n\n[1]: a.md\n"),
        ];
        for (before, after) in rejected {
            assert!(
                !allowed_change(before.as_bytes(), after.as_bytes(), LINKS),
                "{before:?} -> {after:?}"
            );
        }
        // --allow-status と組み合わせる
        assert!(allowed_change(
            "ステータス: 提案\n[仕様](a.md)\n".as_bytes(),
            "ステータス: 採択\n[仕様](b.md)\n".as_bytes(),
            BOTH
        ));
    }

    #[test]
    fn link_text_and_body_changes_are_rejected_even_with_allow_links() {
        let before = "[ADR 0001](0001-a.md) 本文\n";
        for after in [
            "[ADR 0002](0001-a.md) 本文\n",
            "[参照](0001-a.md) 本文\n",
            "[ADR 0001](0001-a.md) 改変\n",
        ] {
            assert!(
                !allowed_change(before.as_bytes(), after.as_bytes(), BOTH),
                "{after}"
            );
        }
    }

    #[test]
    fn record_paths() {
        for path in [
            "docs/audit/2026-10-07-best-practices.md",
            "docs/benchmarks/v0.1.0.json",
            "docs/benchmarks/graphs/latency.svg",
            "docs/server/audit/2026-10-07.md",
            "packages/server/docs/benchmarks/v1.csv",
            // ADR 0014
            "docs/audits/a.md",
            "docs/benchmark/v1.json",
            "docs/server/benchmark/v1.json",
            "packages/server/docs/audits/a.md",
        ] {
            assert!(is_record_path(path), "{path}");
            assert!(!is_adr_path(path), "{path}");
        }
        for path in [
            "docs/a/b/audit/a.md",
            "benchmarks/a.json",
            "packages/server/audit/a.md",
            "docs/audit",
            "docs/adr/0001-a.md",
            // ADR 0014
            "docs/adrs/0001-a.md",
            "docs/decisions/0001-a.md",
            "docs/Benchmarks/a.json",
            "docs/audit-old/a.md",
        ] {
            assert!(!is_record_path(path), "{path}");
        }
    }

    #[test]
    fn record_messages_differ_from_adr_messages() {
        let record = record_change_violation("docs/audit/a.md");
        let adr = change_violation(
            "docs/adr/0001-a.md",
            Allow {
                status: true,
                links: false,
                renumber: false,
            },
        );
        assert!(record.contains("記録"), "{record}");
        assert!(!adr.contains("記録"), "{adr}");
        let violations = [Violation {
            record: true,
            message: record,
        }];
        assert!(advice(&violations).contains(RECORD_ADVICE));
        assert!(!advice(&[]).contains(RECORD_ADVICE));
    }

    #[test]
    fn adr_numbers() {
        let cases = [
            ("docs/adr/0001-a.md", Some("0001")),
            ("docs/server/adr/0012-b.md", Some("0012")),
            ("packages/server/docs/adr/0003-c.md", Some("0003")),
            // ADR 0014
            ("docs/adrs/0003-c.md", Some("0003")),
            ("docs/decisions/0004-d.md", Some("0004")),
            ("docs/decision/0005-e.md", Some("0005")),
            ("docs/adr/notes.md", None),
            ("docs/adr/0001.md", None),
            ("docs/0001-a.md", None),
        ];
        for (path, expected) in cases {
            assert_eq!(adr_number(path), expected, "{path}");
        }
    }

    #[test]
    fn simulate_edit_replaces_first_occurrence() {
        let input = json!({"old_string": "a", "new_string": "b"});
        assert_eq!(simulate("Edit", &input, "aa").as_deref(), Some("ba"));
    }

    #[test]
    fn simulate_edit_replace_all() {
        let input = json!({"old_string": "a", "new_string": "b", "replace_all": true});
        assert_eq!(simulate("Edit", &input, "aa").as_deref(), Some("bb"));
    }

    #[test]
    fn simulate_multi_edit_applies_sequentially() {
        let input = json!({"edits": [
            {"old_string": "a", "new_string": "b"},
            {"old_string": "b", "new_string": "c"},
        ]});
        assert_eq!(simulate("MultiEdit", &input, "a").as_deref(), Some("c"));
    }

    #[test]
    fn lexical_normalize_removes_dot_components() {
        assert_eq!(
            lexical_normalize(Path::new("/r/./x/../docs/adr/a.md")),
            PathBuf::from("/r/docs/adr/a.md"),
        );
    }
}

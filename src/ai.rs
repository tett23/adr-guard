//! `--ai` 指定時の単一行 JSON 出力と、`help` / `help --ai` のメタデータ（ADR 0037、0040）。

use std::fmt::Write as _;
use std::io::Write;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::{ALLOW_ENV, ALLOW_TRAILER, links};

/// `--ai` 出力の 1 行 JSON を標準出力に書き出し、指定した終了コードを返す。
pub fn respond(value: Value, code: ExitCode) -> ExitCode {
    let mut line = serde_json::to_string(&value).expect("JSON serialization cannot fail");
    line.push('\n');
    let _ = std::io::stdout().lock().write_all(line.as_bytes());
    code
}

/// `schema_version: 1` と `command` と `ok: true` に追加フィールドを付けて終了コード 0 で返す。
pub fn ok(command: &str, fields: Value) -> ExitCode {
    respond_with(command, true, fields, ExitCode::SUCCESS)
}

/// 共通ヘッダー (`schema_version`, `command`, `ok`) に `fields` のキーを結合して返す。
pub fn respond_with(command: &str, ok: bool, fields: Value, code: ExitCode) -> ExitCode {
    let mut root = json!({
        "schema_version": 1,
        "command": command,
        "ok": ok,
    });
    if let (Some(dst), Value::Object(src)) = (root.as_object_mut(), fields) {
        for (k, v) in src {
            dst.insert(k, v);
        }
    }
    respond(root, code)
}

/// 前提エラーや読み書き失敗時の `{"schema_version":1,"command":...,"ok":false,"error":...}` を返す。
pub fn error(command: &str, message: &str) -> ExitCode {
    respond_with(
        command,
        false,
        json!({ "error": message }),
        ExitCode::FAILURE,
    )
}

#[derive(Clone)]
struct OptionSpec {
    name: &'static str,
    value_name: Option<&'static str>,
    description: &'static str,
}

impl OptionSpec {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "takes_value": self.value_name.is_some(),
            "value_name": self.value_name,
            "description": self.description,
        })
    }

    fn label(&self) -> String {
        match self.value_name {
            Some(value) => format!("{} {value}", self.name),
            None => self.name.to_owned(),
        }
    }
}

#[derive(Clone)]
struct PositionalSpec {
    name: &'static str,
    required: bool,
    description: &'static str,
}

impl PositionalSpec {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "required": self.required,
            "description": self.description,
        })
    }

    fn label(&self) -> String {
        if self.required {
            format!("<{}>", self.name)
        } else {
            format!("[<{}>]", self.name)
        }
    }
}

struct SubcommandSpec {
    name: &'static str,
    aliases: &'static [&'static str],
    usage: &'static str,
    description: &'static str,
    options: Vec<OptionSpec>,
    positionals: Vec<PositionalSpec>,
    exit_codes: &'static [i32],
}

impl SubcommandSpec {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "aliases": self.aliases,
            "usage": self.usage,
            "description": self.description,
            "options": self.options.iter().map(OptionSpec::to_json).collect::<Vec<_>>(),
            "positionals": self.positionals.iter().map(PositionalSpec::to_json).collect::<Vec<_>>(),
            "exit_codes": self.exit_codes,
        })
    }
}

fn flag(name: &'static str, description: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        value_name: None,
        description,
    }
}

fn value_opt(
    name: &'static str,
    value_name: &'static str,
    description: &'static str,
) -> OptionSpec {
    OptionSpec {
        name,
        value_name: Some(value_name),
        description,
    }
}

fn ai_flag() -> OptionSpec {
    flag(
        "--ai",
        "単一行の JSON を標準出力に出し、標準エラーを空にする。",
    )
}

fn pos(name: &'static str, required: bool, description: &'static str) -> PositionalSpec {
    PositionalSpec {
        name,
        required,
        description,
    }
}

fn subcommand(
    name: &'static str,
    aliases: &'static [&'static str],
    usage: &'static str,
    description: &'static str,
    options: Vec<OptionSpec>,
    positionals: Vec<PositionalSpec>,
    exit_codes: &'static [i32],
) -> SubcommandSpec {
    SubcommandSpec {
        name,
        aliases,
        usage,
        description,
        options,
        positionals,
        exit_codes,
    }
}

fn listing_options(with_scope: bool) -> Vec<OptionSpec> {
    let mut opts = vec![
        flag(
            "--status",
            "ステータスとパスを一覧する（--paths とは併用できない）。",
        ),
        flag(
            "--paths",
            "現在のディレクトリからの相対パスを一覧する（--status とは併用できない）。",
        ),
    ];
    if with_scope {
        opts.push(value_opt(
            "--scope",
            "<ディレクトリ>",
            "指定ディレクトリ以下の対象 ADR だけを一覧する（--recursive とは併用できない）。",
        ));
    }
    opts.extend([
        flag(
            "--recursive",
            "基準のディレクトリの下のリポジトリと全 worktree をまとめて一覧する。",
        ),
        value_opt(
            "--dir",
            "<ディレクトリ>",
            "--recursive の基準のディレクトリ（省略時は現在のディレクトリ）。",
        ),
        value_opt(
            "--depth",
            "<N>",
            "--recursive で探す深さの上限（0 以上の整数）。",
        ),
        ai_flag(),
    ]);
    opts
}

fn subcommand_specs() -> Vec<SubcommandSpec> {
    let allow_status = flag(
        "--allow-status",
        "コミット済みの ADR で、ステータスの行の変更を許可する。",
    );
    let allow_links = flag(
        "--allow-links",
        "コミット済みの ADR で、リンクだけの変更を許可する。",
    );
    let allow_renumber = flag(
        "--allow-renumber",
        "adr-guard renumber で行った、重複した番号の振りなおしを許可する。",
    );
    vec![
        subcommand(
            "pre-commit",
            &[],
            "adr-guard pre-commit [--allow-status] [--allow-links] [--allow-renumber] [--ai]",
            "git の pre-commit hook として、ステージされた変更と ADR 参照リンク・ステータス遷移を検査する。",
            vec![
                allow_status.clone(),
                allow_links.clone(),
                allow_renumber.clone(),
                ai_flag(),
            ],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "claude-hook",
            &[],
            "adr-guard claude-hook [--allow-status] [--ai]",
            "Claude Code の PreToolUse hook（Write/Edit/MultiEdit）として、コミット済み ADR や記録を変える編集を検査する。",
            vec![allow_status.clone(), ai_flag()],
            vec![],
            &[0, 2, 64],
        ),
        subcommand(
            "codex-hook",
            &[],
            "adr-guard codex-hook [--allow-status] [--ai]",
            "Codex の PreToolUse hook（apply_patch/Bash）として、パッチによるコミット済み ADR や記録の変更・削除・移動を検査する。",
            vec![allow_status.clone(), ai_flag()],
            vec![],
            &[0, 2, 64],
        ),
        subcommand(
            "check-range",
            &[],
            "adr-guard check-range [--allow-status] [--allow-links] [--allow-renumber] [--ai] <base> <head>",
            "<base>..<head> のマージ以外の各コミットを親コミットとの差分で検査する。",
            vec![allow_status, allow_links, allow_renumber, ai_flag()],
            vec![
                pos(
                    "base",
                    true,
                    "比較の起点コミット（存在しない参照ならルートから検査する）。",
                ),
                pos("head", true, "比較の終点コミット。"),
            ],
            &[0, 1, 64],
        ),
        subcommand(
            "trace",
            &[],
            "adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>",
            "指定した ADR からステータス行の修正関係をたどる。",
            vec![
                flag(
                    "--reverse",
                    "指定 ADR を修正先とする元の ADR へさかのぼる（--both とは併用できない）。",
                ),
                flag(
                    "--both",
                    "指定 ADR から元の ADR と修正先の ADR の両方向をたどる（--reverse とは併用できない）。",
                ),
                flag("--list", "一覧形式で出力する（--graph とは併用できない）。"),
                flag(
                    "--graph",
                    "ツリー形式で出力する（--list とは併用できない）。",
                ),
                value_opt(
                    "--depth",
                    "<N>",
                    "起点からたどる最大段数を 0 以上の整数で指定する。",
                ),
                ai_flag(),
            ],
            vec![pos("path", true, "起点とする ADR ファイルのパス。")],
            &[0, 1, 64],
        ),
        subcommand(
            "context",
            &[],
            "adr-guard context [--ai] <path>",
            "指定した ADR とその前後の修正に関係する ADR・変更を出力する。",
            vec![ai_flag()],
            vec![pos("path", true, "起点とする ADR ファイルのパス。")],
            &[0, 1, 64],
        ),
        subcommand(
            "deps",
            &[],
            "adr-guard deps [<path>] [--reverse|--both] [--list|--graph|--order] [--depth <N>] [--unimplemented] [--scope <ディレクトリ>] [--ai]",
            "ステータス行の depends から依存関係をたどり、依存順（依存先が先、依存元が後）や依存グラフを表示する。",
            vec![
                flag(
                    "--reverse",
                    "指定 ADR に依存している ADR をたどる（<path> 指定時のみ）。",
                ),
                flag(
                    "--both",
                    "依存先と被依存元の両方向をたどる（<path> 指定時のみ）。",
                ),
                flag("--list", "種別、依存元、依存先の 3 列 TSV で出力する。"),
                flag(
                    "--graph",
                    "依存関係を枝線ツリーで表示する（<path> 指定時のみ）。",
                ),
                flag(
                    "--order",
                    "ローカル依存先が先になるトポロジカル順で 1 行に 1 パスずつ出力する。",
                ),
                value_opt(
                    "--depth",
                    "<N>",
                    "起点からたどる最大段数を 0 以上の整数で指定する（<path> 指定時のみ）。",
                ),
                flag(
                    "--unimplemented",
                    "実装待ちの ADR だけを対象にする（<path> 省略時のみ）。",
                ),
                value_opt(
                    "--scope",
                    "<ディレクトリ>",
                    "指定ディレクトリ以下の ADR だけを対象にする（<path> 省略時のみ）。",
                ),
                ai_flag(),
            ],
            vec![pos(
                "path",
                false,
                "起点とする ADR ファイルのパス（省略時は作業ツリー全体を対象にする）。",
            )],
            &[0, 1, 64],
        ),
        subcommand(
            "list",
            &[],
            "adr-guard list [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]",
            "作業ツリーにあるすべての ADR を一覧する。",
            listing_options(false),
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "proposed",
            &[],
            "adr-guard proposed [--status|--paths] [--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]",
            "ステータスが提案（Proposed）の ADR を一覧する。",
            listing_options(false),
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "unimplemented",
            &[],
            "adr-guard unimplemented [--status|--paths] [--scope <ディレクトリ>|--recursive [--dir <ディレクトリ>] [--depth <N>]] [--ai]",
            "採択されたがまだ実装されていない ADR（accepted-pending / superseded-pending）を一覧する。",
            listing_options(true),
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "links",
            &[],
            "adr-guard links [--fix [--include-committed]] [--commits] [--ai]",
            "作業ツリーの .md ファイルにあるリンクの無い ADR 参照や修飾子の誤りを検査・修正する。",
            vec![
                flag(
                    "--fix",
                    "リンクの無い参照をリンクに置きかえ、修飾子の付いたリンクを直す。",
                ),
                flag(
                    "--include-committed",
                    "--fix と併用し、コミット済みの ADR も書きかえる。",
                ),
                flag(
                    "--commits",
                    "リンクの無いコミットハッシュも検査・修正する。",
                ),
                ai_flag(),
            ],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "fix",
            &[],
            "adr-guard fix [--dry-run] [--adr-links] [--broken-links] [--commits] [--ai]",
            "コミット済みのADRを含むすべてのADR（.md）の本文のリンクを検査し、修正する。項目オプションを省くと、adr-links、broken-links、commits（origin が GitHub の場合）をすべて実行する。",
            vec![
                flag(
                    "--dry-run",
                    "ファイルを書きかえずに、修正予定と直せない問題だけを表示する。",
                ),
                flag(
                    "--adr-links",
                    "リンクの無いADRの参照と誤った修飾子リンクを修正する。",
                ),
                flag(
                    "--broken-links",
                    "相対パスのリンク切れを検査し、一意に特定できるリンク先へ修正する。",
                ),
                flag(
                    "--commits",
                    "リンクの無いコミットハッシュを修正する（origin が GitHub でなければ失敗する）。",
                ),
                ai_flag(),
            ],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "check-status",
            &[],
            "adr-guard check-status [--ai]",
            "作業ツリーのすべての ADR のステータス行の数と新形式の構文（changes / depends）を検査する。",
            vec![ai_flag()],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "check-numbers",
            &[],
            "adr-guard check-numbers [--ai]",
            "作業ツリーの各 ADR ディレクトリ直下で、同じ 4 桁番号の ADR が重複していないか検査する。",
            vec![ai_flag()],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "renumber",
            &[],
            "adr-guard renumber [--dry-run] [--ai]",
            "重複した ADR の番号を振りなおし、ファイル名・タイトル・リンクを修正する。",
            vec![
                flag(
                    "--dry-run",
                    "ファイルを変更せず、振りなおし計画だけを出力する。",
                ),
                ai_flag(),
            ],
            vec![],
            &[0, 1, 64],
        ),
        subcommand(
            "--version",
            &["-V"],
            "adr-guard --version [--ai]",
            "ツールのバージョンを表示する。",
            vec![ai_flag()],
            vec![],
            &[0, 64],
        ),
        subcommand(
            "help",
            &[],
            "adr-guard help [<subcommand>] [--human|--ai]",
            "ヘルプを表示する。<subcommand> を指定すると、そのサブコマンドだけのヘルプを表示する。--human が既定、--ai は JSON で返す。",
            vec![
                flag(
                    "--human",
                    "人間向けのヘルプを出力する（既定、--ai とは併用できない）。",
                ),
                ai_flag(),
            ],
            vec![pos(
                "subcommand",
                false,
                "詳細を表示するサブコマンド名（省略時は全体のヘルプを表示する）。",
            )],
            &[0, 64],
        ),
    ]
}

fn find_spec(name: &str) -> Option<SubcommandSpec> {
    subcommand_specs()
        .into_iter()
        .find(|spec| spec.name == name || spec.aliases.contains(&name))
}

/// 登録済みサブコマンド名（または別名）として認識できるか（ADR 0040）。
pub fn has_subcommand(name: &str) -> bool {
    find_spec(name).is_some()
}

const SUMMARY: &str = "コミット済みの ADR と監査・計測の記録を変更できないように保護し、ステータス遷移やリンクを検査するツール。";

/// `adr-guard help --ai` が出力する JSON オブジェクトを組み立てる。
pub fn help_json(version: &str) -> Value {
    let subcommands: Vec<Value> = subcommand_specs()
        .iter()
        .map(SubcommandSpec::to_json)
        .collect();
    json!({
        "schema_version": 1,
        "command": "help",
        "ok": true,
        "name": "adr-guard",
        "version": version,
        "summary": SUMMARY,
        "concepts": {
            "adr_directories": links::ADR_DIR_NAMES,
            "record_directories": ["audit", "audits", "benchmark", "benchmarks"],
            "status_headers": ["Status:", "ステータス:"],
            "canonical_statuses": [
                "proposed",
                "accepted-pending",
                "accepted",
                "rejected",
                "discarded",
                "deprecated",
                "superseded",
                "superseded-pending",
            ],
            "status_object_keys": ["changes", "depends"],
            "change_kinds": ["replace", "supplement", "note"],
            "allow_env": ALLOW_ENV,
            "allow_trailer": ALLOW_TRAILER,
        },
        "exit_codes": {
            "0": "成功（hook では許可）",
            "1": "違反あり、または実行の失敗（git のリポジトリの外など）",
            "2": "claude-hook、codex-hook での拒否",
            "64": "引数の誤り（使い方の 1 行を標準エラーに表示する）",
        },
        "subcommands": subcommands,
    })
}

/// `adr-guard help <subcommand> --ai` が出力する JSON オブジェクトを組み立てる（ADR 0040）。
pub fn subcommand_help_json(version: &str, name: &str) -> Option<Value> {
    let spec = find_spec(name)?;
    Some(json!({
        "schema_version": 1,
        "command": "help",
        "ok": true,
        "name": "adr-guard",
        "version": version,
        "subcommand": spec.to_json(),
    }))
}

fn display_width(text: &str) -> usize {
    text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

fn append_labeled_section(out: &mut String, title: &str, rows: &[(String, &str)]) {
    if rows.is_empty() {
        return;
    }
    let width = rows
        .iter()
        .map(|(label, _)| display_width(label))
        .max()
        .unwrap_or(0);
    let _ = writeln!(out, "\n{title}:");
    for (label, description) in rows {
        let pad = width.saturating_sub(display_width(label)) + 2;
        let _ = writeln!(out, "  {label}{}{description}", " ".repeat(pad));
    }
}

/// `adr-guard help <subcommand>` の人間向けヘルプ文字列を組み立てる（ADR 0040）。
pub fn subcommand_help_human(version: &str, name: &str) -> Option<String> {
    let spec = find_spec(name)?;
    let mut out = String::new();
    let _ = writeln!(out, "adr-guard {version}\n");
    let _ = writeln!(out, "{}", spec.usage);
    let _ = writeln!(out, "  {}", spec.description);
    if !spec.aliases.is_empty() {
        let _ = writeln!(out, "  別名: {}", spec.aliases.join(", "));
    }

    let positional_rows: Vec<(String, &str)> = spec
        .positionals
        .iter()
        .map(|p| (p.label(), p.description))
        .collect();
    append_labeled_section(&mut out, "位置引数", &positional_rows);

    let option_rows: Vec<(String, &str)> = spec
        .options
        .iter()
        .map(|o| (o.label(), o.description))
        .collect();
    append_labeled_section(&mut out, "オプション", &option_rows);

    let codes: Vec<String> = spec.exit_codes.iter().map(ToString::to_string).collect();
    let _ = writeln!(out, "\n終了コード: {}", codes.join(", "));
    Some(out)
}

/// 引数なしで起動したときの概要とサブコマンド一覧を組み立てる（ADR 0041）。
pub fn overview_human(version: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "adr-guard {version}");
    let _ = writeln!(out, "{SUMMARY}");
    let _ = writeln!(out, "\n使い方: adr-guard <サブコマンド> [オプション]");
    let specs = subcommand_specs();
    let rows: Vec<(String, &str)> = specs
        .iter()
        .map(|spec| {
            let label = if spec.aliases.is_empty() {
                spec.name.to_string()
            } else {
                format!("{} ({})", spec.name, spec.aliases.join(", "))
            };
            (label, spec.description)
        })
        .collect();
    append_labeled_section(&mut out, "サブコマンド", &rows);
    let _ = writeln!(out, "\n詳しいヘルプ:");
    let _ = writeln!(out, "  adr-guard help");
    let _ = writeln!(out, "  adr-guard help --ai");
    let _ = writeln!(out, "  adr-guard help <subcommand>");
    let _ = writeln!(out, "  adr-guard help <subcommand> --ai");
    out
}

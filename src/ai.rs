//! `--ai` 指定時の単一行 JSON 出力と、`--help --ai` のメタデータ（ADR 0037）。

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

fn flag(name: &str, description: &str) -> Value {
    json!({
        "name": name,
        "takes_value": false,
        "value_name": null,
        "description": description,
    })
}

fn value_opt(name: &str, value_name: &str, description: &str) -> Value {
    json!({
        "name": name,
        "takes_value": true,
        "value_name": value_name,
        "description": description,
    })
}

fn ai_flag() -> Value {
    flag(
        "--ai",
        "単一行の JSON を標準出力に出し、標準エラーを空にする。",
    )
}

fn pos(name: &str, required: bool, description: &str) -> Value {
    json!({
        "name": name,
        "required": required,
        "description": description,
    })
}

fn subcommand(
    name: &str,
    aliases: &[&str],
    usage: &str,
    description: &str,
    options: Vec<Value>,
    positionals: Vec<Value>,
    exit_codes: &[i32],
) -> Value {
    json!({
        "name": name,
        "aliases": aliases,
        "usage": usage,
        "description": description,
        "options": options,
        "positionals": positionals,
        "exit_codes": exit_codes,
    })
}

fn listing_options(with_scope: bool) -> Vec<Value> {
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

/// `adr-guard --help --ai` が出力する JSON オブジェクトを組み立てる。
pub fn help_json(version: &str) -> Value {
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
    json!({
        "schema_version": 1,
        "command": "help",
        "ok": true,
        "name": "adr-guard",
        "version": version,
        "summary": "コミット済みの ADR と監査・計測の記録を変更できないように保護し、ステータス遷移やリンクを検査するツール。",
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
        "subcommands": [
            subcommand(
                "pre-commit",
                &[],
                "adr-guard pre-commit [--allow-status] [--allow-links] [--allow-renumber] [--ai]",
                "git の pre-commit hook として、ステージされた変更と ADR 参照リンク・ステータス遷移を検査する。",
                vec![allow_status.clone(), allow_links.clone(), allow_renumber.clone(), ai_flag()],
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
                    pos("base", true, "比較の起点コミット（存在しない参照ならルートから検査する）。"),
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
                    flag("--reverse", "指定 ADR を修正先とする元の ADR へさかのぼる（--both とは併用できない）。"),
                    flag("--both", "指定 ADR から元の ADR と修正先の ADR の両方向をたどる（--reverse とは併用できない）。"),
                    flag("--list", "一覧形式で出力する（--graph とは併用できない）。"),
                    flag("--graph", "ツリー形式で出力する（--list とは併用できない）。"),
                    value_opt("--depth", "<N>", "起点からたどる最大段数を 0 以上の整数で指定する。"),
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
                    flag("--reverse", "指定 ADR に依存している ADR をたどる（<path> 指定時のみ）。"),
                    flag("--both", "依存先と被依存元の両方向をたどる（<path> 指定時のみ）。"),
                    flag("--list", "種別、依存元、依存先の 3 列 TSV で出力する。"),
                    flag("--graph", "依存関係を枝線ツリーで表示する（<path> 指定時のみ）。"),
                    flag("--order", "ローカル依存先が先になるトポロジカル順で 1 行に 1 パスずつ出力する。"),
                    value_opt("--depth", "<N>", "起点からたどる最大段数を 0 以上の整数で指定する（<path> 指定時のみ）。"),
                    flag("--unimplemented", "実装待ちの ADR だけを対象にする（<path> 省略時のみ）。"),
                    value_opt("--scope", "<ディレクトリ>", "指定ディレクトリ以下の ADR だけを対象にする（<path> 省略時のみ）。"),
                    ai_flag(),
                ],
                vec![pos("path", false, "起点とする ADR ファイルのパス（省略時は作業ツリー全体を対象にする）。")],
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
                    flag("--fix", "リンクの無い参照をリンクに置きかえ、修飾子の付いたリンクを直す。"),
                    flag("--include-committed", "--fix と併用し、コミット済みの ADR も書きかえる。"),
                    flag("--commits", "リンクの無いコミットハッシュも検査・修正する。"),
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
                    flag("--dry-run", "ファイルを書きかえずに、修正予定と直せない問題だけを表示する。"),
                    flag("--adr-links", "リンクの無いADRの参照と誤った修飾子リンクを修正する。"),
                    flag("--broken-links", "相対パスのリンク切れを検査し、一意に特定できるリンク先へ修正する。"),
                    flag("--commits", "リンクの無いコミットハッシュを修正する（origin が GitHub でなければ失敗する）。"),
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
                    flag("--dry-run", "ファイルを変更せず、振りなおし計画だけを出力する。"),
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
                "--help",
                &["-h"],
                "adr-guard --help [--human|--ai]",
                "ヘルプを表示する。--human が既定、--ai は JSON で返す。",
                vec![
                    flag("--human", "人間向けのヘルプを出力する（既定、--ai とは併用できない）。"),
                    ai_flag(),
                ],
                vec![],
                &[0, 64],
            ),
        ],
    })
}

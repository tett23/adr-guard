//! ADR 0037: 全サブコマンドに `--ai` の JSON 出力とヘルプの `--human` を追加する。

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_adr-guard");

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "test"]);
    git(p, &["config", "user.email", "test@example.com"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    dir
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .env_remove("ADR_GUARD_ALLOW")
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn run_with_stdin(cwd: &Path, args: &[&str], stdin_text: &str) -> Output {
    let mut child = Command::new(BIN)
        .args(args)
        .env_remove("ADR_GUARD_ALLOW")
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn assert_ai_json(output: &Output, code: i32, command: &str, ok: bool) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "unexpected exit code: stdout={}, stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "stderr must be empty in --ai mode, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    assert!(
        stdout.ends_with('\n'),
        "stdout must end with LF: {stdout:?}"
    );
    let line = stdout.strip_suffix('\n').unwrap();
    assert!(
        !line.contains('\n') && !line.contains('\r'),
        "stdout must be single-line JSON: {line:?}"
    );
    let value: Value = serde_json::from_str(line).expect("stdout must be valid JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["command"], command);
    assert_eq!(value["ok"], ok);
    value
}

fn assert_usage_error(output: &Output, context: &str) {
    assert_eq!(output.status.code(), Some(64), "{context}");
    assert!(
        output.stdout.is_empty(),
        "{context}: stdout should be empty, got {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("usage:"), "{context}: {stderr}");
}

#[test]
fn adr0037_i1_i2_help_human_and_ai() {
    let dir = TempDir::new().unwrap();
    let help = run(dir.path(), &["help"]);
    let help_human = run(dir.path(), &["help", "--human"]);

    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    assert_eq!(help.stdout, help_human.stdout);
    assert_eq!(help.stderr, help_human.stderr);

    let help_text = String::from_utf8(help.stdout).unwrap();
    assert!(help_text.contains("help [<subcommand>] [--human|--ai]"));
    assert!(help_text.contains("--version, -V [--ai]"));

    let help_ai = run(dir.path(), &["help", "--ai"]);

    let json = assert_ai_json(&help_ai, 0, "help", true);
    assert_eq!(json["name"], "adr-guard");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    assert!(json["summary"].as_str().is_some_and(|s| !s.is_empty()));

    let concepts = &json["concepts"];
    assert_eq!(
        concepts["adr_directories"],
        json!(["adr", "adrs", "decisions", "decision"])
    );
    assert_eq!(
        concepts["record_directories"],
        json!(["audit", "audits", "benchmark", "benchmarks"])
    );
    assert_eq!(
        concepts["status_headers"],
        json!(["Status:", "ステータス:"])
    );
    assert_eq!(
        concepts["canonical_statuses"],
        json!([
            "proposed",
            "accepted-pending",
            "accepted",
            "rejected",
            "discarded",
            "deprecated",
            "superseded",
            "superseded-pending"
        ])
    );
    assert_eq!(
        concepts["change_kinds"],
        json!(["replace", "supplement", "note"])
    );
    assert_eq!(concepts["allow_env"], "ADR_GUARD_ALLOW");
    assert_eq!(concepts["allow_trailer"], "ADR-Guard-Allow");

    for code in ["0", "1", "2", "64"] {
        assert!(
            json["exit_codes"][code]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "missing exit_codes.{code}"
        );
    }

    let subcommands = json["subcommands"].as_array().unwrap();
    assert_eq!(subcommands.len(), 17);
    let expected_names: BTreeSet<&str> = [
        "pre-commit",
        "claude-hook",
        "codex-hook",
        "check-range",
        "trace",
        "context",
        "deps",
        "list",
        "proposed",
        "unimplemented",
        "links",
        "fix",
        "check-status",
        "check-numbers",
        "renumber",
        "--version",
        "help",
    ]
    .into_iter()
    .collect();
    let actual_names: BTreeSet<&str> = subcommands
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(actual_names, expected_names);

    let find = |name: &str| -> &Value {
        subcommands
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap()
    };
    for entry in subcommands {
        assert!(entry["aliases"].is_array());
        assert!(entry["usage"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(entry["description"].as_str().is_some_and(|s| !s.is_empty()));
        let options = entry["options"].as_array().unwrap();
        assert!(
            options.iter().any(|o| o["name"] == "--ai"),
            "{} must document --ai",
            entry["name"]
        );
        for opt in options {
            assert!(opt["name"].as_str().is_some());
            assert!(opt["takes_value"].is_boolean());
            if opt["takes_value"] == true {
                assert!(opt["value_name"].as_str().is_some());
            } else {
                assert!(opt["value_name"].is_null());
            }
            assert!(opt["description"].as_str().is_some_and(|s| !s.is_empty()));
        }
        for pos in entry["positionals"].as_array().unwrap() {
            assert!(pos["name"].as_str().is_some());
            assert!(pos["required"].is_boolean());
            assert!(pos["description"].as_str().is_some_and(|s| !s.is_empty()));
        }
        assert!(
            entry["exit_codes"]
                .as_array()
                .is_some_and(|codes| !codes.is_empty())
        );
    }

    let opt_names = |cmd: &str| -> BTreeSet<&str> {
        find(cmd)["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["name"].as_str().unwrap())
            .collect()
    };
    assert_eq!(find("help")["aliases"], json!([]));
    assert_eq!(find("--version")["aliases"], json!(["-V"]));
    assert_eq!(opt_names("help"), BTreeSet::from(["--human", "--ai"]));
    assert_eq!(
        opt_names("trace"),
        BTreeSet::from([
            "--reverse",
            "--both",
            "--list",
            "--graph",
            "--depth",
            "--ai"
        ])
    );
    assert_eq!(
        opt_names("unimplemented"),
        BTreeSet::from([
            "--status",
            "--paths",
            "--scope",
            "--recursive",
            "--dir",
            "--depth",
            "--ai"
        ])
    );
    assert_eq!(
        opt_names("pre-commit"),
        BTreeSet::from([
            "--allow-status",
            "--allow-links",
            "--allow-renumber",
            "--ai"
        ])
    );
    assert_eq!(
        opt_names("links"),
        BTreeSet::from(["--fix", "--include-committed", "--commits", "--ai"])
    );
    assert_eq!(
        opt_names("fix"),
        BTreeSet::from([
            "--dry-run",
            "--adr-links",
            "--broken-links",
            "--commits",
            "--ai"
        ])
    );
    assert_eq!(opt_names("renumber"), BTreeSet::from(["--dry-run", "--ai"]));
}

#[test]
fn adr0037_i1_i3_version_and_listings_ai() {
    let outside = TempDir::new().unwrap();
    for flag in ["--version", "-V"] {
        let out = run(outside.path(), &[flag, "--ai"]);
        let json = assert_ai_json(&out, 0, "version", true);
        assert_eq!(json["name"], "adr-guard");
        assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    }

    // git リポジトリ外では error オブジェクトを返す
    let err_out = run(outside.path(), &["list", "--ai"]);
    let err_json = assert_ai_json(&err_out, 1, "list", false);
    assert!(err_json["error"].as_str().is_some_and(|s| !s.is_empty()));

    let dir = repo();
    let p = dir.path();
    write(p, "docs/adr/0001-prop.md", "# ADR\n\nStatus: proposed\n");
    write(
        p,
        "docs/adr/0002-pend.md",
        "# ADR\n\nStatus: accepted-pending\n",
    );
    write(p, "docs/adr/0003-acc.md", "# ADR\n\nStatus: accepted\n");
    write(p, "docs/adr/0004-nostat.md", "# ADR\n\n本文のみ\n");
    write(
        p,
        "docs/sub/adr/0001-sub.md",
        "# ADR\n\nStatus: accepted-pending\n",
    );

    let list_plain = assert_ai_json(&run(p, &["list", "--ai"]), 0, "list", true);
    assert_eq!(list_plain["recursive"], false);
    assert_eq!(list_plain["mode"], "plain");
    assert!(list_plain.get("errors").is_none());
    assert_eq!(
        list_plain["items"],
        json!([
            {"path": "docs/adr/0001-prop.md"},
            {"path": "docs/adr/0002-pend.md"},
            {"path": "docs/adr/0003-acc.md"},
            {"path": "docs/adr/0004-nostat.md"},
            {"path": "docs/sub/adr/0001-sub.md"}
        ])
    );

    let list_status = assert_ai_json(&run(p, &["list", "--status", "--ai"]), 0, "list", true);
    assert_eq!(list_status["mode"], "status");
    assert_eq!(
        list_status["items"],
        json!([
            {"path": "docs/adr/0001-prop.md", "status": "proposed", "depends": []},
            {"path": "docs/adr/0002-pend.md", "status": "accepted-pending", "depends": []},
            {"path": "docs/adr/0003-acc.md", "status": "accepted", "depends": []},
            {"path": "docs/adr/0004-nostat.md", "status": null, "depends": []},
            {"path": "docs/sub/adr/0001-sub.md", "status": "accepted-pending", "depends": []}
        ])
    );

    let sub_cwd = p.join("docs/adr");
    let proposed_paths = assert_ai_json(
        &run(&sub_cwd, &["proposed", "--paths", "--ai"]),
        0,
        "proposed",
        true,
    );
    assert_eq!(proposed_paths["recursive"], false);
    assert_eq!(proposed_paths["mode"], "paths");
    assert_eq!(proposed_paths["items"], json!([{"path": "0001-prop.md"}]));

    let unimpl_scoped = assert_ai_json(
        &run(p, &["unimplemented", "--scope", "docs/sub", "--ai"]),
        0,
        "unimplemented",
        true,
    );
    assert_eq!(
        unimpl_scoped["items"],
        json!([{"path": "docs/sub/adr/0001-sub.md"}])
    );

    let bad_scope = assert_ai_json(
        &run(p, &["unimplemented", "--scope", "no-such-dir", "--ai"]),
        1,
        "unimplemented",
        false,
    );
    assert!(bad_scope["error"].as_str().is_some_and(|s| !s.is_empty()));

    // --recursive（worktree と読めないリポジトリ混在を含む）
    let ws = TempDir::new().unwrap();
    let wp = ws.path();
    let repo_a = wp.join("a");
    std::fs::create_dir_all(&repo_a).unwrap();
    git(&repo_a, &["init", "-q", "-b", "main"]);
    git(&repo_a, &["config", "user.name", "test"]);
    git(&repo_a, &["config", "user.email", "test@example.com"]);
    git(&repo_a, &["config", "commit.gpgsign", "false"]);
    write(&repo_a, "docs/adr/0001-a.md", "# ADR\n\nStatus: proposed\n");
    git(&repo_a, &["add", "."]);
    git(&repo_a, &["commit", "-qm", "init"]);
    git(&repo_a, &["worktree", "add", "-q", "../a-wt", "-b", "wt"]);
    write(
        &wp.join("a-wt"),
        "docs/adr/0002-wt.md",
        "# ADR\n\nStatus: accepted-pending\n",
    );

    let rec_status = assert_ai_json(
        &run(wp, &["list", "--recursive", "--status", "--ai"]),
        0,
        "list",
        true,
    );
    assert_eq!(rec_status["recursive"], true);
    assert_eq!(rec_status["mode"], "status");
    assert_eq!(rec_status["errors"], json!([]));
    assert_eq!(
        rec_status["items"],
        json!([
            {"repository": "a", "path": "docs/adr/0001-a.md", "status": "proposed", "depends": []},
            {"repository": "a", "path": "docs/adr/0002-wt.md", "status": "accepted-pending", "depends": []}
        ])
    );

    let rec_paths = assert_ai_json(
        &run(wp, &["unimplemented", "--recursive", "--paths", "--ai"]),
        0,
        "unimplemented",
        true,
    );
    assert_eq!(rec_paths["recursive"], true);
    assert_eq!(rec_paths["mode"], "paths");
    assert_eq!(
        rec_paths["items"],
        json!([{"repository": "a", "path": "a-wt/docs/adr/0002-wt.md"}])
    );

    let broken = wp.join("broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join(".git"), "gitdir: /no/such/gitdir\n").unwrap();
    let rec_broken = assert_ai_json(
        &run(wp, &["proposed", "--recursive", "--ai"]),
        1,
        "proposed",
        false,
    );
    assert_eq!(rec_broken["recursive"], true);
    assert_eq!(
        rec_broken["items"],
        json!([{"repository": "a", "path": "docs/adr/0001-a.md"}])
    );
    let errors = rec_broken["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1);
    assert!(errors[0]["path"].as_str().unwrap().contains("broken"));
    assert!(errors[0]["message"].as_str().is_some_and(|s| !s.is_empty()));
}

#[test]
fn adr0037_i1_i3_i4_trace_and_context_ai() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0000-old.md",
        r#"# ADR 0000
Status: superseded [{"part":"前段","by":["docs/adr/0001-root.md"]}]
"#,
    );
    write(
        root,
        "docs/adr/0001-root.md",
        r#"# ADR 0001
Status: superseded [{"part":"表\t列\n改行\\斜線","by":["docs/adr/0002-a.md","docs/adr/0003-b.md"],"kind":"supplement","note":"注\t記\\値"},{"part":null,"by":[],"kind":"note","note":"単体\t注記"},{"part":"外部","by":["https://example.com/1"]}]
"#,
    );
    write(
        root,
        "docs/adr/0002-a.md",
        r#"# ADR 0002
Status: superseded [{"part":"合流","by":["docs/adr/0004-join.md"]}]
"#,
    );
    write(
        root,
        "docs/adr/0003-b.md",
        r#"# ADR 0003
Status: superseded [{"part":"合流2","by":["docs/adr/0004-join.md"]}]
"#,
    );
    write(
        root,
        "docs/adr/0004-join.md",
        "# ADR 0004\nStatus: accepted\n",
    );

    // 順方向 list + エスケープ対象文字が生値になること (I4)
    let trace_list = assert_ai_json(
        &run(root, &["trace", "--ai", "docs/adr/0001-root.md"]),
        0,
        "trace",
        true,
    );
    assert_eq!(trace_list["direction"], "forward");
    assert_eq!(trace_list["format"], "list");
    assert!(trace_list["depth"].is_null());
    assert_eq!(trace_list["root"], "docs/adr/0001-root.md");
    let edges = trace_list["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 6);
    assert_eq!(
        edges[0],
        json!({
            "direction": "forward",
            "depth": 1,
            "source": "docs/adr/0001-root.md",
            "target": "docs/adr/0002-a.md",
            "part": "表\t列\n改行\\斜線",
            "kind": "supplement",
            "note": "注\t記\\値"
        })
    );
    assert_eq!(edges[1]["depth"], 2);
    assert_eq!(edges[1]["target"], "docs/adr/0004-join.md");
    assert_eq!(
        edges[4],
        json!({
            "direction": "forward",
            "depth": 1,
            "source": "docs/adr/0001-root.md",
            "target": null,
            "part": null,
            "kind": "note",
            "note": "単体\t注記"
        })
    );

    // --reverse --list
    let trace_rev = assert_ai_json(
        &run(
            root,
            &[
                "trace",
                "--reverse",
                "--list",
                "--ai",
                "docs/adr/0001-root.md",
            ],
        ),
        0,
        "trace",
        true,
    );
    assert_eq!(trace_rev["direction"], "reverse");
    assert_eq!(trace_rev["format"], "list");
    assert_eq!(
        trace_rev["edges"],
        json!([{
            "direction": "reverse",
            "depth": 1,
            "source": "docs/adr/0000-old.md",
            "target": "docs/adr/0001-root.md",
            "part": "前段",
            "kind": "replace",
            "note": null
        }])
    );

    // --both --graph --depth 2
    let trace_both_graph = assert_ai_json(
        &run(
            root,
            &[
                "trace",
                "--both",
                "--graph",
                "--depth",
                "2",
                "--ai",
                "docs/adr/0001-root.md",
            ],
        ),
        0,
        "trace",
        true,
    );
    assert_eq!(trace_both_graph["direction"], "both");
    assert_eq!(trace_both_graph["format"], "graph");
    assert_eq!(trace_both_graph["depth"], 2);
    let tree = &trace_both_graph["tree"];
    assert_eq!(tree["path"], "docs/adr/0001-root.md");
    let children = tree["children"].as_array().unwrap();
    assert_eq!(children.len(), 5);
    assert_eq!(children[0]["direction"], "reverse");
    assert_eq!(children[0]["path"], "docs/adr/0000-old.md");
    assert_eq!(children[1]["direction"], "forward");
    assert_eq!(children[1]["part"], "表\t列\n改行\\斜線");
    assert_eq!(children[1]["already_seen"], false);
    assert_eq!(children[1]["children"][0]["already_seen"], false);
    // 合流先 (0004-join) が 2 度目では already_seen: true
    assert_eq!(children[2]["children"][0]["already_seen"], true);
    assert_eq!(children[2]["children"][0]["children"], json!([]));
    // note のみと URL の辺は path: null かつ children: []
    assert!(children[3]["path"].is_null());
    assert_eq!(children[3]["children"], json!([]));
    assert_eq!(children[4]["target"], "https://example.com/1");
    assert!(children[4]["path"].is_null());
    assert_eq!(children[4]["children"], json!([]));

    // --depth 0
    let trace_d0 = assert_ai_json(
        &run(
            root,
            &["trace", "--depth", "0", "--ai", "docs/adr/0001-root.md"],
        ),
        0,
        "trace",
        true,
    );
    assert_eq!(trace_d0["depth"], 0);
    assert_eq!(trace_d0["edges"], json!([]));

    // context --ai
    let ctx = assert_ai_json(
        &run(root, &["context", "--ai", "docs/adr/0001-root.md"]),
        0,
        "context",
        true,
    );
    assert_eq!(
        ctx["root"],
        json!({"path": "docs/adr/0001-root.md", "status": "superseded", "depends": []})
    );
    assert_eq!(
        ctx["adrs"],
        json!([
            {"path": "docs/adr/0000-old.md", "status": "superseded", "depends": []},
            {"path": "docs/adr/0002-a.md", "status": "superseded", "depends": []},
            {"path": "docs/adr/0003-b.md", "status": "superseded", "depends": []},
            {"path": "docs/adr/0004-join.md", "status": "accepted", "depends": []}
        ])
    );
    let ctx_edges = ctx["edges"].as_array().unwrap();
    assert_eq!(ctx_edges[1]["part"], "表\t列\n改行\\斜線");
    assert_eq!(ctx_edges[1]["note"], "注\t記\\値");

    // 循環エラー
    write(
        root,
        "docs/adr/0005-cyc.md",
        r#"# ADR 0005
Status: superseded [{"part":"循環","by":["docs/adr/0005-cyc.md"]}]
"#,
    );
    let cyc_trace = assert_ai_json(
        &run(root, &["trace", "--ai", "docs/adr/0005-cyc.md"]),
        1,
        "trace",
        false,
    );
    assert!(cyc_trace["error"].as_str().unwrap().contains("循環"));
    let cyc_ctx = assert_ai_json(
        &run(root, &["context", "--ai", "docs/adr/0005-cyc.md"]),
        1,
        "context",
        false,
    );
    assert!(cyc_ctx["error"].as_str().unwrap().contains("循環"));
}

#[test]
fn adr0037_i1_i3_checks_and_renumber_ai() {
    let dir = repo();
    let root = dir.path();

    // 正常系の check-status, check-numbers, links
    write(
        root,
        "docs/adr/0001-a.md",
        "# ADR 0001\n\nStatus: accepted\n",
    );
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "init"]);

    let cs_ok = assert_ai_json(
        &run(root, &["check-status", "--ai"]),
        0,
        "check-status",
        true,
    );
    assert_eq!(cs_ok["violations"], json!([]));

    let cn_ok = assert_ai_json(
        &run(root, &["check-numbers", "--ai"]),
        0,
        "check-numbers",
        true,
    );
    assert_eq!(cn_ok["duplicates"], json!([]));
    assert!(cn_ok["advice"].is_null());

    // links 違反（未コミット文書とコミット済み ADR）
    write(
        root,
        "docs/adr/0001-a.md",
        "# ADR 0001\n\nStatus: accepted\n",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        "# ADR 0002\n\nStatus: proposed\n",
    );
    write(
        root,
        "README.md",
        "参照: ADR 0001 と missing/dir ADR 0001\n",
    );
    let links_bad = assert_ai_json(&run(root, &["links", "--ai"]), 1, "links", false);
    assert_eq!(links_bad["fix"], false);
    assert_eq!(links_bad["include_committed"], false);
    assert_eq!(links_bad["commits"], false);
    assert_eq!(links_bad["fixed_files"], json!([]));
    let findings = links_bad["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert_eq!(findings[0]["path"], "README.md");
    assert_eq!(findings[0]["line"], 1);
    assert_eq!(findings[0]["fixable"], false);
    assert_eq!(findings[0]["protected"], false);
    assert_eq!(findings[1]["fixable"], true);
    assert_eq!(findings[1]["protected"], false);
    assert!(
        links_bad["advice"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );

    // links --fix (README.md の fixable だけ直し、unfixable があるので終了コード 1)
    let links_partial = assert_ai_json(&run(root, &["links", "--fix", "--ai"]), 1, "links", false);
    assert_eq!(links_partial["fix"], true);
    assert_eq!(
        links_partial["fixed_files"],
        json!([{"path": "README.md", "count": 1, "committed_record": false}])
    );
    assert_eq!(links_partial["findings"].as_array().unwrap().len(), 1);

    // 修正できる状態にして links --fix で成功
    write(root, "README.md", "参照: ADR 0001\n");
    let links_fixed = assert_ai_json(&run(root, &["links", "--fix", "--ai"]), 0, "links", true);
    assert_eq!(
        links_fixed["fixed_files"],
        json!([{"path": "README.md", "count": 1, "committed_record": false}])
    );
    assert_eq!(links_fixed["findings"], json!([]));
    assert_eq!(links_fixed["advice"], json!([]));

    // links --commits（origin 非 GitHub エラーと正常系）
    let links_err = assert_ai_json(
        &run(root, &["links", "--commits", "--ai"]),
        1,
        "links",
        false,
    );
    assert!(links_err["error"].as_str().unwrap().contains("origin"));

    git(
        root,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/repo.git",
        ],
    );
    let head = git_stdout(root, &["rev-parse", "HEAD"]);
    let short_head = &head[..7];
    write(root, "README.md", &format!("コミット: {short_head}\n"));
    let links_commits_bad = assert_ai_json(
        &run(root, &["links", "--commits", "--ai"]),
        1,
        "links",
        false,
    );
    assert_eq!(links_commits_bad["commits"], true);
    assert_eq!(links_commits_bad["findings"].as_array().unwrap().len(), 1);
    assert_eq!(links_commits_bad["advice"].as_array().unwrap().len(), 2);

    let links_commits_fixed = assert_ai_json(
        &run(root, &["links", "--fix", "--commits", "--ai"]),
        0,
        "links",
        true,
    );
    assert_eq!(links_commits_fixed["commits"], true);
    assert_eq!(
        links_commits_fixed["fixed_files"],
        json!([{"path": "README.md", "count": 1, "committed_record": false}])
    );
    write(root, "README.md", "クリーン\n");

    // check-status 違反
    write(
        root,
        "docs/adr/0003-bad.md",
        "# ADR 0003\n\nステータス無し\n",
    );
    let cs_bad = assert_ai_json(
        &run(root, &["check-status", "--ai"]),
        1,
        "check-status",
        false,
    );
    let cs_violations = cs_bad["violations"].as_array().unwrap();
    assert_eq!(cs_violations.len(), 1);
    assert_eq!(cs_violations[0]["path"], "docs/adr/0003-bad.md");
    assert!(
        cs_violations[0]["message"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );

    // check-numbers 重複 & renumber --dry-run & renumber
    write(
        root,
        "docs/adr/0001-dup.md",
        "# ADR 0001: dup\n\nStatus: proposed\n",
    );
    write(root, "docs/notes.md", "重複の未リンク: ADR 0001\n");
    let cn_bad = assert_ai_json(
        &run(root, &["check-numbers", "--ai"]),
        1,
        "check-numbers",
        false,
    );
    assert_eq!(
        cn_bad["duplicates"],
        json!([{"dir": "docs/adr", "number": "0001", "files": ["0001-a.md", "0001-dup.md"]}])
    );
    assert!(cn_bad["advice"].as_str().is_some_and(|s| !s.is_empty()));

    let ren_dry = assert_ai_json(
        &run(root, &["renumber", "--dry-run", "--ai"]),
        0,
        "renumber",
        true,
    );
    assert_eq!(ren_dry["dry_run"], true);
    assert_eq!(
        ren_dry["renames"],
        json!([{"dir": "docs/adr", "old_file": "0001-dup.md", "new_file": "0004-dup.md"}])
    );
    assert_eq!(ren_dry["fixed_links"], 0);
    assert_eq!(ren_dry["warnings"], json!([]));

    let ren_exec = assert_ai_json(&run(root, &["renumber", "--ai"]), 0, "renumber", true);
    assert_eq!(ren_exec["dry_run"], false);
    assert_eq!(
        ren_exec["renames"],
        json!([{"dir": "docs/adr", "old_file": "0001-dup.md", "new_file": "0004-dup.md"}])
    );
    let warnings = ren_exec["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["path"], "docs/notes.md");
    assert_eq!(warnings[0]["line"], 1);
    assert_eq!(warnings[0]["number"], "0001");
    assert!(
        warnings[0]["message"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
}

#[test]
fn adr0037_i1_i3_hooks_and_range_ai() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "# ADR 0001\n\nStatus: proposed\n\n本文\n",
    );
    write(root, "docs/audits/2026-01-01.md", "監査記録\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "init"]);
    let base = git_stdout(root, &["rev-parse", "HEAD"]);

    // pre-commit 成功
    let pc_ok = assert_ai_json(&run(root, &["pre-commit", "--ai"]), 0, "pre-commit", true);
    assert!(pc_ok["allowed_by_env"].is_null());
    assert_eq!(pc_ok["adr_violations"], json!([]));
    assert_eq!(pc_ok["link_findings"], json!([]));
    assert_eq!(pc_ok["status_findings"], json!([]));
    assert_eq!(pc_ok["advice"], json!([]));

    // コミット済み ADR 改変で pre-commit 違反
    write(
        root,
        "docs/adr/0001-a.md",
        "# ADR 0001\n\nStatus: proposed\n\n改変\n",
    );
    git(root, &["add", "docs/adr/0001-a.md"]);
    let pc_bad = assert_ai_json(&run(root, &["pre-commit", "--ai"]), 1, "pre-commit", false);
    assert!(pc_bad["allowed_by_env"].is_null());
    assert_eq!(pc_bad["adr_violations"].as_array().unwrap().len(), 1);
    assert_eq!(pc_bad["adr_violations"][0]["record"], false);
    assert!(!pc_bad["advice"].as_array().unwrap().is_empty());

    // ADR_GUARD_ALLOW で許可
    let pc_allowed = Command::new(BIN)
        .args(["pre-commit", "--ai"])
        .env("ADR_GUARD_ALLOW", "誤記修正")
        .current_dir(root)
        .output()
        .unwrap();
    let pc_allowed_json = assert_ai_json(&pc_allowed, 0, "pre-commit", true);
    assert_eq!(pc_allowed_json["allowed_by_env"], "誤記修正");
    assert_eq!(pc_allowed_json["adr_violations"], json!([]));

    // 2コミット作成: 1つ目はトレーラーで許可、2つ目は違反
    git(
        root,
        &["commit", "-qm", "fix typo\n\nADR-Guard-Allow: 誤記修正"],
    );
    let c1 = git_stdout(root, &["rev-parse", "HEAD"]);

    write(root, "docs/audits/2026-01-01.md", "監査記録を改変\n");
    git(root, &["add", "docs/audits/2026-01-01.md"]);
    git(root, &["commit", "-qm", "tamper audit"]);
    let c2 = git_stdout(root, &["rev-parse", "HEAD"]);

    // c1 のみの範囲なら許可されて成功
    let cr_ok = assert_ai_json(
        &run(root, &["check-range", "--ai", &base, &c1]),
        0,
        "check-range",
        true,
    );
    assert_eq!(cr_ok["range"], format!("{base}..{c1}"));
    assert_eq!(cr_ok["checked_commits"], 1);
    assert_eq!(cr_ok["commits"].as_array().unwrap().len(), 1);
    assert_eq!(cr_ok["commits"][0]["commit"], c1);
    assert_eq!(cr_ok["commits"][0]["allowed_by_trailer"], "誤記修正");
    assert_eq!(cr_ok["commits"][0]["violations"], json!([]));
    assert!(cr_ok["commits"][0]["error"].is_null());

    // base..c2 は記録違反で失敗
    let cr_bad = assert_ai_json(
        &run(root, &["check-range", "--ai", &base, &c2]),
        1,
        "check-range",
        false,
    );
    assert_eq!(cr_bad["checked_commits"], 2);
    let commits = cr_bad["commits"].as_array().unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[1]["commit"], c2);
    assert!(commits[1]["allowed_by_trailer"].is_null());
    assert_eq!(commits[1]["violations"].as_array().unwrap().len(), 1);
    assert_eq!(commits[1]["violations"][0]["record"], true);
    assert!(!cr_bad["advice"].as_array().unwrap().is_empty());

    // claude-hook: 対象外 -> allow (0), ADR 改変 -> deny (2)
    let claude_allow_payload = json!({
        "tool_name": "Write",
        "tool_input": {"file_path": "README.md", "content": "hi"},
        "cwd": root
    })
    .to_string();
    let ch_allow = assert_ai_json(
        &run_with_stdin(root, &["claude-hook", "--ai"], &claude_allow_payload),
        0,
        "claude-hook",
        true,
    );
    assert_eq!(ch_allow["decision"], "allow");
    assert_eq!(ch_allow["violations"], json!([]));
    assert_eq!(ch_allow["advice"], json!([]));

    let claude_deny_payload = json!({
        "tool_name": "Write",
        "tool_input": {"file_path": "docs/adr/0001-a.md", "content": "x"},
        "cwd": root
    })
    .to_string();
    let ch_deny = assert_ai_json(
        &run_with_stdin(
            root,
            &["claude-hook", "--allow-status", "--ai"],
            &claude_deny_payload,
        ),
        2,
        "claude-hook",
        false,
    );
    assert_eq!(ch_deny["decision"], "deny");
    assert_eq!(ch_deny["violations"].as_array().unwrap().len(), 1);
    assert_eq!(ch_deny["violations"][0]["record"], false);
    assert!(!ch_deny["advice"].as_array().unwrap().is_empty());

    // codex-hook: 対象外 -> allow (0), 記録削除 -> deny (2)
    let codex_allow_payload = json!({
        "tool_name": "Bash",
        "tool_input": {"command": "echo ok"},
        "cwd": root
    })
    .to_string();
    let xh_allow = assert_ai_json(
        &run_with_stdin(root, &["codex-hook", "--ai"], &codex_allow_payload),
        0,
        "codex-hook",
        true,
    );
    assert_eq!(xh_allow["decision"], "allow");
    assert_eq!(xh_allow["violations"], json!([]));

    let codex_deny_payload = json!({
        "tool_name": "apply_patch",
        "tool_input": {
            "command": "*** Begin Patch\n*** Delete File: docs/audits/2026-01-01.md\n*** End Patch\n"
        },
        "cwd": root
    })
    .to_string();
    let xh_deny = assert_ai_json(
        &run_with_stdin(root, &["codex-hook", "--ai"], &codex_deny_payload),
        2,
        "codex-hook",
        false,
    );
    assert_eq!(xh_deny["decision"], "deny");
    assert_eq!(xh_deny["violations"].as_array().unwrap().len(), 1);
    assert_eq!(xh_deny["violations"][0]["record"], true);
    assert!(!xh_deny["advice"].as_array().unwrap().is_empty());
}

#[test]
fn adr0037_i5_invalid_ai_flags() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();

    let invalid_cases: &[&[&str]] = &[
        &["--help", "--human", "--ai"],
        &["--help", "--ai", "--human"],
        &["-h", "--human", "--ai"],
        &["--help", "--human", "--human"],
        &["--help", "--ai", "--ai"],
        &["--help", "extra"],
        &["-h", "--unknown"],
        &["--version", "--human"],
        &["-V", "--human"],
        &["--version", "--ai", "--ai"],
        &["list", "--human"],
        &["proposed", "--human"],
        &["unimplemented", "--human"],
        &["trace", "--human", "docs/adr/0001-a.md"],
        &["context", "--human", "docs/adr/0001-a.md"],
        &["links", "--human"],
        &["check-status", "--human"],
        &["check-numbers", "--human"],
        &["renumber", "--human"],
        &["pre-commit", "--human"],
        &["claude-hook", "--human"],
        &["codex-hook", "--human"],
        &["check-range", "--human", "a", "b"],
        &["list", "--ai", "--ai"],
        &["proposed", "--ai", "--ai"],
        &["unimplemented", "--ai", "--ai"],
        &["trace", "--ai", "--ai", "docs/adr/0001-a.md"],
        &["context", "--ai", "--ai", "docs/adr/0001-a.md"],
        &["links", "--ai", "--ai"],
        &["check-status", "--ai", "--ai"],
        &["check-numbers", "--ai", "--ai"],
        &["renumber", "--ai", "--ai"],
        &["pre-commit", "--ai", "--ai"],
        &["claude-hook", "--ai", "--ai"],
        &["codex-hook", "--ai", "--ai"],
        &["check-range", "--ai", "--ai", "a", "b"],
        &["list", "--ai", "--unknown"],
        &["trace", "--ai", "--unknown", "docs/adr/0001-a.md"],
    ];

    for args in invalid_cases {
        let out = run(p, args);
        assert_usage_error(&out, &format!("{args:?}"));
    }
}

#[test]
fn adr0038_i3_i4_ai_outputs_and_ready_status() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-done.md",
        "# ADR 0001\n\nStatus: accepted\n",
    );
    write(
        root,
        "docs/adr/0002-dep.md",
        "# ADR 0002\n\nStatus: deprecated\n",
    );
    write(
        root,
        "docs/adr/0003-b.md",
        "# ADR 0003\n\nStatus: accepted-pending {\"depends\":[\"docs/adr/0001-done.md\",\"docs/adr/0002-dep.md\",\"https://example.com/ref.md\"]}\n",
    );
    write(
        root,
        "docs/adr/0004-a.md",
        "# ADR 0004\n\nStatus: accepted-pending {\"depends\":[\"docs/adr/0003-b.md\"]}\n",
    );
    write(
        root,
        "docs/adr/0005-mid.md",
        "# ADR 0005\n\nStatus: superseded {\"changes\":[{\"part\":null,\"by\":[\"docs/adr/0001-done.md\"]}],\"depends\":[\"docs/adr/0003-b.md\"]}\n",
    );
    write(
        root,
        "docs/adr/0006-top.md",
        "# ADR 0006\n\nStatus: proposed {\"depends\":[\"docs/adr/0005-mid.md\"]}\n",
    );

    // deps --unimplemented --ai: 0003-b is ready (only accepted/deprecated/URL deps), 0004-a is blocked by 0003-b
    let deps_unimpl = assert_ai_json(
        &run(root, &["deps", "--unimplemented", "--ai"]),
        0,
        "deps",
        true,
    );
    assert_eq!(deps_unimpl["mode"], "order");
    assert_eq!(deps_unimpl["direction"], "forward");
    assert!(deps_unimpl["depth"].is_null());
    assert!(deps_unimpl["root"].is_null());
    assert_eq!(deps_unimpl["unimplemented"], true);
    assert!(deps_unimpl["scope"].is_null());
    assert_eq!(
        deps_unimpl["items"],
        json!([
            {
                "path": "docs/adr/0003-b.md",
                "status": "accepted-pending",
                "depends": ["docs/adr/0001-done.md", "docs/adr/0002-dep.md", "https://example.com/ref.md"],
                "ready": true,
                "blocked_by": []
            },
            {
                "path": "docs/adr/0004-a.md",
                "status": "accepted-pending",
                "depends": ["docs/adr/0003-b.md"],
                "ready": false,
                "blocked_by": ["docs/adr/0003-b.md"]
            }
        ])
    );

    // 0006-top -> 0005-mid (superseded) -> 0003-b (accepted-pending): 0006-top is blocked by 0003-b (indirect)
    let deps_top = assert_ai_json(
        &run(root, &["deps", "--order", "--ai", "docs/adr/0006-top.md"]),
        0,
        "deps",
        true,
    );
    assert_eq!(deps_top["root"], "docs/adr/0006-top.md");
    let top_items = deps_top["items"].as_array().unwrap();
    let top = top_items
        .iter()
        .find(|item| item["path"] == "docs/adr/0006-top.md")
        .unwrap();
    assert_eq!(top["ready"], false);
    assert_eq!(top["blocked_by"], json!(["docs/adr/0003-b.md"]));

    // deps <path> --ai (list) & --graph --both --ai
    let deps_list = assert_ai_json(
        &run(root, &["deps", "--ai", "docs/adr/0004-a.md"]),
        0,
        "deps",
        true,
    );
    assert_eq!(deps_list["mode"], "list");
    assert_eq!(deps_list["direction"], "forward");
    assert_eq!(deps_list["root"], "docs/adr/0004-a.md");
    assert_eq!(deps_list["edges"].as_array().unwrap().len(), 4);

    let deps_graph = assert_ai_json(
        &run(
            root,
            &["deps", "--graph", "--both", "--ai", "docs/adr/0003-b.md"],
        ),
        0,
        "deps",
        true,
    );
    assert_eq!(deps_graph["mode"], "graph");
    assert_eq!(deps_graph["direction"], "both");
    let children = deps_graph["tree"]["children"].as_array().unwrap();
    assert_eq!(children[0]["direction"], "reverse");
    assert_eq!(children[0]["source"], "docs/adr/0004-a.md");
    assert_eq!(children[0]["path"], "docs/adr/0004-a.md");
    let url_node = children
        .iter()
        .find(|n| n["target"] == "https://example.com/ref.md")
        .unwrap();
    assert!(url_node["path"].is_null());
    assert_eq!(url_node["children"], json!([]));

    // list / proposed / unimplemented --status --ai & context --ai
    let list_status = assert_ai_json(&run(root, &["list", "--status", "--ai"]), 0, "list", true);
    let b_item = list_status["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["path"] == "docs/adr/0003-b.md")
        .unwrap();
    assert_eq!(
        b_item["depends"],
        json!([
            "docs/adr/0001-done.md",
            "docs/adr/0002-dep.md",
            "https://example.com/ref.md"
        ])
    );

    let proposed_status = assert_ai_json(
        &run(root, &["proposed", "--status", "--ai"]),
        0,
        "proposed",
        true,
    );
    assert_eq!(
        proposed_status["items"][0]["depends"],
        json!(["docs/adr/0005-mid.md"])
    );

    let unimpl_status = assert_ai_json(
        &run(root, &["unimplemented", "--status", "--ai"]),
        0,
        "unimplemented",
        true,
    );
    assert_eq!(
        unimpl_status["items"][1]["depends"],
        json!(["docs/adr/0003-b.md"])
    );

    let ctx = assert_ai_json(
        &run(root, &["context", "--ai", "docs/adr/0005-mid.md"]),
        0,
        "context",
        true,
    );
    assert_eq!(ctx["root"]["depends"], json!(["docs/adr/0003-b.md"]));
    assert_eq!(ctx["adrs"][0]["depends"], json!([]));

    // help --ai
    let help_ai = assert_ai_json(&run(root, &["help", "--ai"]), 0, "help", true);
    let deps_help = help_ai["subcommands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "deps")
        .expect("deps must be in help --ai subcommands");
    assert_eq!(deps_help["positionals"][0]["required"], false);

    // 循環エラー時の deps --ai
    write(
        root,
        "docs/adr/0007-cyc.md",
        "# ADR 0007\n\nStatus: proposed {\"depends\":[\"docs/adr/0007-cyc.md\"]}\n",
    );
    let cyc = assert_ai_json(&run(root, &["deps", "--ai"]), 1, "deps", false);
    assert!(cyc["error"].as_str().is_some_and(|s| !s.is_empty()));
}

#[test]
fn adr0040_i1_removed_help_flags_fail() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();

    let cases: &[&[&str]] = &[
        &["--help"],
        &["-h"],
        &["--help", "--human"],
        &["--help", "--ai"],
        &["-h", "--human"],
        &["-h", "--ai"],
        &["--version", "--help"],
        &["--version", "-h"],
        &["-V", "--help"],
        &["-V", "-h"],
        &["list", "--help"],
        &["list", "-h"],
        &["proposed", "--help"],
        &["unimplemented", "-h"],
        &["trace", "--help"],
        &["trace", "-h"],
        &["trace", "-h", "docs/adr/0001-a.md"],
        &["trace", "docs/adr/0001-a.md", "--help"],
        &["context", "--help"],
        &["context", "-h"],
        &["deps", "--help"],
        &["deps", "-h"],
        &["links", "--help"],
        &["fix", "-h"],
        &["check-status", "--help"],
        &["check-numbers", "-h"],
        &["renumber", "--help"],
        &["pre-commit", "--help"],
        &["claude-hook", "-h"],
        &["codex-hook", "--help"],
        &["check-range", "--help", "a", "b"],
        &["check-range", "-h", "a", "b"],
        &["help", "--help"],
        &["help", "-h"],
    ];

    for args in cases {
        assert_usage_error(&run(p, args), &format!("{args:?}"));
    }
}

#[test]
fn adr0040_i2_help_subcommand_human_and_ai() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();

    let help = run(p, &["help"]);
    let help_human = run(p, &["help", "--human"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    assert_eq!(help.stdout, help_human.stdout);
    assert_eq!(help.stderr, help_human.stderr);

    let help_text = String::from_utf8(help.stdout).unwrap();
    assert!(help_text.contains("adr-guard help [<subcommand>] [--human|--ai]"));
    assert!(!help_text.contains("adr-guard --help"));

    let help_ai = run(p, &["help", "--ai"]);
    let json = assert_ai_json(&help_ai, 0, "help", true);
    assert_eq!(json["name"], "adr-guard");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));

    let subcommands = json["subcommands"].as_array().unwrap();
    let names: BTreeSet<&str> = subcommands
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert!(names.contains("help"));
    assert!(!names.contains("--help"));
    assert_eq!(
        names,
        BTreeSet::from([
            "pre-commit",
            "claude-hook",
            "codex-hook",
            "check-range",
            "trace",
            "context",
            "deps",
            "list",
            "proposed",
            "unimplemented",
            "links",
            "fix",
            "check-status",
            "check-numbers",
            "renumber",
            "--version",
            "help",
        ])
    );

    let help_entry = subcommands.iter().find(|e| e["name"] == "help").unwrap();
    assert_eq!(help_entry["aliases"], json!([]));
    assert_eq!(
        help_entry["usage"],
        "adr-guard help [<subcommand>] [--human|--ai]"
    );
    assert_eq!(help_entry["positionals"][0]["name"], "subcommand");
    assert_eq!(help_entry["positionals"][0]["required"], false);
    assert_eq!(help_entry["exit_codes"], json!([0, 64]));
}

#[test]
fn adr0040_i3_help_for_each_subcommand() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();

    let all_json = assert_ai_json(&run(p, &["help", "--ai"]), 0, "help", true);
    let subcommands = all_json["subcommands"].as_array().unwrap();

    for entry in subcommands {
        let name = entry["name"].as_str().unwrap();
        let usage = entry["usage"].as_str().unwrap();
        let description = entry["description"].as_str().unwrap();

        let h_default = run(p, &["help", name]);
        let h_human_after = run(p, &["help", name, "--human"]);
        let h_human_before = run(p, &["help", "--human", name]);
        assert_eq!(h_default.status.code(), Some(0), "{name}");
        assert!(h_default.stderr.is_empty(), "{name}");
        assert_eq!(h_default.stdout, h_human_after.stdout, "{name}");
        assert_eq!(h_default.stdout, h_human_before.stdout, "{name}");

        let text = String::from_utf8(h_default.stdout.clone()).unwrap();
        let first_line = format!("adr-guard {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(text.lines().next(), Some(first_line.as_str()), "{name}");
        assert!(text.contains(usage), "{name}: {text}");
        assert!(text.contains(description), "{name}: {text}");
        assert!(text.contains("終了コード:"), "{name}: {text}");

        let ai_after = assert_ai_json(&run(p, &["help", name, "--ai"]), 0, "help", true);
        let ai_before = assert_ai_json(&run(p, &["help", "--ai", name]), 0, "help", true);
        assert_eq!(ai_after, ai_before, "{name}");
        assert_eq!(ai_after["name"], "adr-guard");
        assert_eq!(ai_after["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(ai_after["subcommand"], *entry, "{name}");
    }

    // 別名 -V は --version と同じ内容を返す
    let v_human = run(p, &["help", "--version"]);
    let alias_human = run(p, &["help", "-V"]);
    assert_eq!(alias_human.status.code(), Some(0));
    assert!(alias_human.stderr.is_empty());
    assert_eq!(alias_human.stdout, v_human.stdout);

    let v_ai = assert_ai_json(&run(p, &["help", "--version", "--ai"]), 0, "help", true);
    let alias_ai = assert_ai_json(&run(p, &["help", "-V", "--ai"]), 0, "help", true);
    let alias_ai_before = assert_ai_json(&run(p, &["help", "--ai", "-V"]), 0, "help", true);
    assert_eq!(alias_ai, v_ai);
    assert_eq!(alias_ai_before, v_ai);
    assert_eq!(alias_ai["subcommand"]["name"], "--version");

    // ADR 0040 の trace 個別ヘルプ例との一致を確かめる
    let trace_help = String::from_utf8(run(p, &["help", "trace"]).stdout).unwrap();
    let expected_trace = format!(
        "adr-guard {}\n\n\
         adr-guard trace [--reverse|--both] [--list|--graph] [--depth <N>] [--ai] <path>\n  \
         指定した ADR からステータス行の修正関係をたどる。\n\n\
         位置引数:\n  \
         <path>  起点とする ADR ファイルのパス。\n\n\
         オプション:\n  \
         --reverse    指定 ADR を修正先とする元の ADR へさかのぼる（--both とは併用できない）。\n  \
         --both       指定 ADR から元の ADR と修正先の ADR の両方向をたどる（--reverse とは併用できない）。\n  \
         --list       一覧形式で出力する（--graph とは併用できない）。\n  \
         --graph      ツリー形式で出力する（--list とは併用できない）。\n  \
         --depth <N>  起点からたどる最大段数を 0 以上の整数で指定する。\n  \
         --ai         単一行の JSON を標準出力に出し、標準エラーを空にする。\n\n\
         終了コード: 0, 1, 64\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(trace_help, expected_trace);
}

#[test]
fn adr0040_i4_invalid_help_arguments() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();

    let invalid_cases: &[&[&str]] = &[
        &["help", "unknown"],
        &["help", "unknown", "--ai"],
        &["help", "trace", "list"],
        &["help", "--version", "-V"],
        &["help", "--human", "--ai"],
        &["help", "--ai", "--human"],
        &["help", "trace", "--human", "--ai"],
        &["help", "--human", "--human"],
        &["help", "--ai", "--ai"],
        &["help", "trace", "--ai", "--ai"],
        &["help", "--unknown"],
        &["help", "trace", "--unknown"],
    ];

    for args in invalid_cases {
        assert_usage_error(&run(p, args), &format!("{args:?}"));
    }
}

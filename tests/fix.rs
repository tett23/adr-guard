//! ADR 0039: コミット済み ADR の本文を修正する `fix` サブコマンドの結合テスト。

use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_adr-guard");

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .stderr(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(dir)
        .env_remove("ADR_GUARD_ALLOW")
        .output()
        .unwrap()
}

fn run_status(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = run(dir, args);
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn repo(remote: Option<&str>) -> TempDir {
    let dir = TempDir::new().unwrap();
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "test"]);
    git(p, &["config", "user.email", "test@example.com"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    if let Some(remote) = remote {
        git(p, &["remote", "add", "origin", remote]);
    }
    dir
}

fn assert_ai_json(output: &Output, code: i32, ok: bool) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout={}, stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "stderr must be empty: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    assert!(stdout.ends_with('\n'), "{stdout:?}");
    let line = stdout.strip_suffix('\n').unwrap();
    assert!(!line.contains('\n') && !line.contains('\r'), "{line:?}");
    let value: Value = serde_json::from_str(line).unwrap();
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["command"], "fix");
    assert_eq!(value["ok"], ok);
    value
}

#[test]
fn adr0039_i1_fix_committed_adr_links_and_commits() {
    let dir = repo(Some("git@github.com:o/r.git"));
    let p = dir.path();

    write(
        p,
        "docs/adr/0001-base.md",
        "# ADR 0001: base\n\nStatus: accepted\n\n基盤の決定。\n",
    );
    write(
        p,
        "docs/sub/adr/0001-sub.md",
        "# ADR 0001: sub\n\nStatus: accepted\n\nサブの決定。\n",
    );
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "base"]);
    let base_sha = git(p, &["rev-parse", "HEAD"]);
    let short_sha = &base_sha[..7];

    let committed_adr = "docs/adr/0002-target.md";
    let original_adr = format!(
        "# ADR 0002: target\n\nStatus: accepted\n\n\
         参照: ADR 0001 と sub [ADR 0001](0001-base.md)\n\
         コミット: {short_sha}\n\
         `ADR 0001 {short_sha}`\n\
         ```\nADR 0001\n{short_sha}\n```\n\
         URL https://example.com/{short_sha} の本文\n"
    );
    write(p, committed_adr, &original_adr);
    write(p, "README.md", &format!("ADR 0001 と {short_sha}\n"));
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "add target"]);

    let (code, stdout, stderr) = run_status(p, &["fix"]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.contains("docs/adr/0002-target.md: 3件を修正しました"),
        "{stderr}"
    );

    let updated = read(p, committed_adr);
    assert!(
        updated
            .contains("参照: [ADR 0001](0001-base.md) と [sub ADR 0001](../sub/adr/0001-sub.md)")
    );
    assert!(updated.contains(&format!(
        "コミット: [{short_sha}](https://github.com/o/r/commit/{base_sha})"
    )));
    assert!(updated.contains(&format!("`ADR 0001 {short_sha}`")));
    assert!(updated.contains(&format!("```\nADR 0001\n{short_sha}\n```")));
    assert!(updated.contains(&format!("URL https://example.com/{short_sha} の本文")));

    // README.md（ADR 以外）は fix の対象外
    assert_eq!(read(p, "README.md"), format!("ADR 0001 と {short_sha}\n"));

    // pre-commit --allow-links が通り、--allow-links なしでは拒否される
    git(p, &["add", committed_adr]);
    let prev_head = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(run_status(p, &["pre-commit"]).0, 1);
    let (pc_code, _, pc_err) = run_status(p, &["pre-commit", "--allow-links"]);
    assert_eq!(pc_code, 0, "{pc_err}");

    git(p, &["commit", "-qm", "fix links"]);
    let new_head = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(
        run_status(p, &["check-range", "--allow-links", &prev_head, &new_head]).0,
        0
    );

    // README.md を除けば links --commits でも ADR に問題が残らない
    std::fs::remove_file(p.join("README.md")).unwrap();
    let (links_code, _, links_err) = run_status(p, &["links", "--commits"]);
    assert_eq!(links_code, 0, "{links_err}");
}

#[test]
fn adr0039_i2_broken_links_repair_and_ambiguity() {
    let dir = repo(None);
    let p = dir.path();

    write(
        p,
        "docs/adr/0001-new.md",
        "# ADR 0001: new\n\nStatus: accepted\n",
    );
    write(
        p,
        "docs/adr/0002-second.md",
        "# ADR 0002: second\n\nStatus: accepted\n",
    );
    write(
        p,
        "docs/sub/adr/0003-sub.md",
        "# ADR 0003: sub\n\nStatus: accepted\n",
    );
    write(p, "docs/assets/diagram.png", "png");
    write(p, "a/dup.png", "png1");
    write(p, "b/dup.png", "png2");

    let doc_path = "docs/adr/0004-links.md";
    let before = "\
# ADR 0004: links

Status: accepted

存在する: [ADR 0001](0001-new.md#ok) と ![既存図](../assets/diagram.png) と [図](https://example.com/x.png) と [連絡](mailto:a@example.com) と [節](#sec)
修復可能ADR: [ADR 0001](0001-old.md#sec) と [sub ADR 0003](0003-old.md#s)
連続修復: [ADR 0001](0001-new.md)、[0002](0002-old.md#h)
非ADR画像: ![図](old/diagram.png#v1)
画像ADRテキスト: ![ADR 0001](no-such.png)
候補0件: [図](missing.png)
候補2件: [図](dup.png)
コード内: `[x](missing.md)`

```
[x](missing.md)
```

[1]: missing.md
";
    write(p, doc_path, before);
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);

    let (code, stdout, stderr) = run_status(p, &["fix"]);
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(stdout.is_empty(), "{stdout}");

    let after = read(p, doc_path);
    assert!(
        after.contains("存在する: [ADR 0001](0001-new.md#ok) と ![既存図](../assets/diagram.png)")
    );
    assert!(after.contains(
        "修復可能ADR: [ADR 0001](0001-new.md#sec) と [sub ADR 0003](../sub/adr/0003-sub.md#s)"
    ));
    assert!(after.contains("連続修復: [ADR 0001](0001-new.md)、[0002](0002-second.md#h)"));
    assert!(after.contains("非ADR画像: ![図](../assets/diagram.png#v1)"));
    // 画像リンクは ADR 参照として解決されず、候補0件として残る
    assert!(after.contains("画像ADRテキスト: ![ADR 0001](no-such.png)"));
    assert!(after.contains("候補0件: [図](missing.png)"));
    assert!(after.contains("候補2件: [図](dup.png)"));
    assert!(after.contains("コード内: `[x](missing.md)`"));

    assert!(
        stderr.contains("docs/adr/0004-links.md:9: リンク切れです: no-such.png"),
        "{stderr}"
    );
    assert!(
        stderr.contains("docs/adr/0004-links.md:10: リンク切れです: missing.png"),
        "{stderr}"
    );
    assert!(
        stderr.contains("docs/adr/0004-links.md:11: リンク切れです: dup.png"),
        "{stderr}"
    );
    assert!(
        stderr.contains("docs/adr/0004-links.md: 4件を修正しました"),
        "{stderr}"
    );
    assert!(!stderr.contains("missing.md"), "{stderr}");
}

#[test]
fn adr0039_i3_dry_run_preserves_files() {
    let dir = repo(None);
    let p = dir.path();
    write(
        p,
        "docs/adr/0001-a.md",
        "# ADR 0001: a\n\nStatus: accepted\n",
    );

    let doc_fixable = "docs/adr/0002-b.md";
    let content_fixable = "# ADR 0002: b\n\nStatus: accepted\n\nADR 0001\n";
    write(p, doc_fixable, content_fixable);
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);

    // 修正可能のみ -> 終了コード 0、バイト列無変更
    let (code, _, stderr) = run_status(p, &["fix", "--dry-run"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(read(p, doc_fixable), content_fixable);
    assert!(
        stderr.contains("docs/adr/0002-b.md: 1件を修正予定です"),
        "{stderr}"
    );

    // 直せない問題あり -> 終了コード 1、バイト列無変更
    let doc_mixed = "docs/adr/0003-c.md";
    let content_mixed = "# ADR 0003: c\n\nStatus: accepted\n\nADR 0001 と [x](missing.png)\n";
    write(p, doc_mixed, content_mixed);
    let (code2, _, stderr2) = run_status(p, &["fix", "--dry-run"]);
    assert_eq!(code2, 1, "{stderr2}");
    assert_eq!(read(p, doc_fixable), content_fixable);
    assert_eq!(read(p, doc_mixed), content_mixed);
    assert!(stderr2.contains("修正予定です"), "{stderr2}");
    assert!(
        stderr2.contains("docs/adr/0003-c.md:5: リンク切れです: missing.png"),
        "{stderr2}"
    );
}

#[test]
fn adr0039_i4_commits_flag_and_origin_handling() {
    // 非 GitHub リモート（GitLab と origin なし）
    for remote in [None, Some("https://gitlab.com/o/r.git")] {
        let dir = repo(remote);
        let p = dir.path();
        write(
            p,
            "docs/adr/0001-a.md",
            "# ADR 0001: a\n\nStatus: accepted\n",
        );
        git(p, &["add", "."]);
        git(p, &["commit", "-qm", "init"]);
        let head = git(p, &["rev-parse", "HEAD"]);
        let short = &head[..7];

        write(
            p,
            "docs/adr/0002-b.md",
            &format!("# ADR 0002: b\n\nStatus: accepted\n\nADR 0001 と {short}\n"),
        );

        // --commits 明示時はエラー 1
        let (c_err, _, err_msg) = run_status(p, &["fix", "--commits"]);
        assert_eq!(c_err, 1, "{remote:?}: {err_msg}");
        assert!(
            err_msg.contains("fix: origin が GitHub のリポジトリではありません"),
            "{err_msg}"
        );

        // 無指定時はエラーにせず commits を省いて完了（終了コード 0）
        let ai_out = run(p, &["fix", "--dry-run", "--ai"]);
        let ai_json = assert_ai_json(&ai_out, 0, true);
        assert_eq!(ai_json["checks"], json!(["adr-links", "broken-links"]));

        let (c_ok, _, ok_msg) = run_status(p, &["fix"]);
        assert_eq!(c_ok, 0, "{ok_msg}");
        let body = read(p, "docs/adr/0002-b.md");
        assert!(body.contains("[ADR 0001](0001-a.md)"));
        assert!(body.contains(&format!("と {short}\n")));
    }

    // 項目オプションの単独指定
    let dir = repo(Some("https://github.com/o/r.git"));
    let p = dir.path();
    write(
        p,
        "docs/adr/0001-a.md",
        "# ADR 0001: a\n\nStatus: accepted\n",
    );
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);
    let head = git(p, &["rev-parse", "HEAD"]);
    let short = &head[..7];

    let target = "docs/adr/0002-b.md";
    let init_body = format!(
        "# ADR 0002: b\n\nStatus: accepted\n\nADR 0001 と [ADR 0001](0001-old.md) と {short}\n"
    );

    // --adr-links 単独
    write(p, target, &init_body);
    assert_eq!(run_status(p, &["fix", "--adr-links"]).0, 0);
    let after_adr = read(p, target);
    assert!(after_adr.contains("[ADR 0001](0001-a.md) と [ADR 0001](0001-old.md)"));
    assert!(after_adr.contains(&format!("と {short}\n")));

    // --broken-links 単独
    write(p, target, &init_body);
    assert_eq!(run_status(p, &["fix", "--broken-links"]).0, 0);
    let after_broken = read(p, target);
    assert!(after_broken.starts_with(&format!(
        "# ADR 0002: b\n\nStatus: accepted\n\nADR 0001 と [ADR 0001](0001-a.md) と {short}\n"
    )));

    // --commits 単独
    write(p, target, &init_body);
    assert_eq!(run_status(p, &["fix", "--commits"]).0, 0);
    let after_commits = read(p, target);
    assert!(after_commits.contains("ADR 0001 と [ADR 0001](0001-old.md)"));
    assert!(after_commits.contains(&format!("[{short}](https://github.com/o/r/commit/{head})")));
}

#[test]
fn adr0039_i5_ai_json_and_invalid_options() {
    let dir = repo(Some("https://github.com/o/r.git"));
    let p = dir.path();
    write(
        p,
        "docs/adr/0001-a.md",
        "# ADR 0001: a\n\nStatus: accepted\n",
    );
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "init"]);

    write(
        p,
        "docs/adr/0002-b.md",
        "# ADR 0002: b\n\nStatus: accepted\n\nADR 0001\n[図](missing.png)\nmissing-mod ADR 0001\n",
    );

    // --dry-run --ai で unfixable あり (exit 1, ok: false)
    let dry_ai = assert_ai_json(&run(p, &["fix", "--dry-run", "--ai"]), 1, false);
    assert_eq!(dry_ai["dry_run"], true);
    assert_eq!(
        dry_ai["checks"],
        json!(["adr-links", "broken-links", "commits"])
    );
    assert_eq!(
        dry_ai["updated_files"],
        json!([{"path": "docs/adr/0002-b.md", "count": 1}])
    );
    assert_eq!(
        dry_ai["unfixable"],
        json!([
            {
                "path": "docs/adr/0002-b.md",
                "line": 6,
                "kind": "broken-link",
                "message": "リンク切れです: missing.png"
            },
            {
                "path": "docs/adr/0002-b.md",
                "line": 7,
                "kind": "adr-link",
                "message": "missing-mod ADR 0001: missing-mod のADRのディレクトリがありません"
            }
        ])
    );

    // --broken-links --ai のみ（実行項目を絞る）
    let broken_ai = assert_ai_json(&run(p, &["fix", "--broken-links", "--ai"]), 1, false);
    assert_eq!(broken_ai["dry_run"], false);
    assert_eq!(broken_ai["checks"], json!(["broken-links"]));
    assert_eq!(broken_ai["updated_files"], json!([]));
    assert_eq!(broken_ai["unfixable"].as_array().unwrap().len(), 1);
    assert_eq!(broken_ai["unfixable"][0]["kind"], "broken-link");

    // すべて直せる状態にして fix --ai (exit 0, ok: true)
    write(
        p,
        "docs/adr/0002-b.md",
        "# ADR 0002: b\n\nStatus: accepted\n\nADR 0001\n",
    );
    let ok_ai = assert_ai_json(&run(p, &["fix", "--ai"]), 0, true);
    assert_eq!(ok_ai["dry_run"], false);
    assert_eq!(
        ok_ai["updated_files"],
        json!([{"path": "docs/adr/0002-b.md", "count": 1}])
    );
    assert_eq!(ok_ai["unfixable"], json!([]));

    // --help --ai と --help に fix が含まれる
    let help_ai = run(p, &["--help", "--ai"]);
    let help_json: Value = serde_json::from_slice(&help_ai.stdout).unwrap();
    let fix_cmd = help_json["subcommands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "fix")
        .expect("fix must be in help --ai");
    assert_eq!(fix_cmd["exit_codes"], json!([0, 1, 64]));

    let (_, help_stdout, _) = run_status(p, &["--help"]);
    assert!(help_stdout.contains("adr-guard fix"));

    // git リポジトリ外での fix --ai と非 GitHub origin での fix --commits --ai は error JSON
    let outside = TempDir::new().unwrap();
    let out_err = assert_ai_json(&run(outside.path(), &["fix", "--ai"]), 1, false);
    assert!(out_err["error"].as_str().is_some_and(|s| !s.is_empty()));

    let non_gh = repo(None);
    let ng_err = assert_ai_json(&run(non_gh.path(), &["fix", "--commits", "--ai"]), 1, false);
    assert!(
        ng_err["error"]
            .as_str()
            .is_some_and(|s| s.contains("origin"))
    );

    // シンボリックリンクの ADR は変更しない
    #[cfg(unix)]
    {
        write(p, "docs/shared.md", "# shared\n\nADR 0001\n");
        std::os::unix::fs::symlink("../../docs/shared.md", p.join("docs/adr/0003-sym.md")).unwrap();
        let sym_ai = assert_ai_json(&run(p, &["fix", "--ai"]), 0, true);
        assert_eq!(sym_ai["updated_files"], json!([]));
        assert_eq!(read(p, "docs/shared.md"), "# shared\n\nADR 0001\n");
    }

    // 重複・未知・余分な位置引数は終了コード 64
    for args in [
        &["fix", "--dry-run", "--dry-run"][..],
        &["fix", "--adr-links", "--adr-links"][..],
        &["fix", "--broken-links", "--broken-links"][..],
        &["fix", "--commits", "--commits"][..],
        &["fix", "--ai", "--ai"][..],
        &["fix", "--unknown"][..],
        &["fix", "--human"][..],
        &["fix", "extra"][..],
    ] {
        let (code, stdout, stderr) = run_status(p, args);
        assert_eq!(code, 64, "{args:?}");
        assert!(stdout.is_empty(), "{args:?}: {stdout}");
        assert!(stderr.starts_with("usage:"), "{args:?}: {stderr}");
    }
}

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_adr-guard");

fn repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    dir
}

fn write_adr(root: &Path, path: &str, status: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("# ADR\n\n{status}\n\n対象外の本文\n")).unwrap();
}

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn assert_output(output: Output, expected: &str) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    assert!(expected.lines().all(|line| line.split('\t').count() == 7));
}

#[test]
fn adr0031_i1_root_alone_uses_relative_repository_path_and_normalizes_status() {
    let dir = repo();
    write_adr(
        dir.path(),
        "docs/adr/0001-a.md",
        "Status: Accepted (not implemented)",
    );
    write_adr(dir.path(), "docs/adr/0002-b.md", "ステータス: 承認待ち");
    let cwd = dir.path().join("docs/adr");
    assert_output(
        run(&cwd, &["context", "0001-a.md"]),
        "root\tdocs/adr/0001-a.md\taccepted-pending\t\t\t\t\n",
    );
    let absolute = cwd.join("0002-b.md");
    assert_output(
        run(&cwd, &["context", absolute.to_str().unwrap()]),
        "root\tdocs/adr/0002-b.md\tunknown\t\t\t\t\n",
    );
}

#[test]
fn adr0031_i1_i2_ancestors_descendants_and_edges_in_tsv() {
    let dir = repo();
    let root = dir.path();
    write_adr(
        root,
        "docs/adr/0000-old.md",
        r#"Status: superseded [{"part":"全体","by":["docs/adr/0001-parent.md"]}]"#,
    );
    write_adr(
        root,
        "docs/adr/0001-parent.md",
        r#"Status: superseded [{"part":"入力\t行\n\\","by":["docs/adr/0002-sibling.md","docs/adr/0003-start.md"],"kind":"supplement","note":"追加\t\\ "},{"part":null,"by":[],"kind":"note","note":"注記"},{"part":"外部","by":["https://example.org/external.md"]}]"#,
    );
    write_adr(root, "docs/adr/0002-sibling.md", "Status: accepted");
    write_adr(
        root,
        "docs/adr/0003-start.md",
        r#"Status: superseded-pending [{"part":"範囲","by":["docs/adr/0005-right.md","docs/adr/0004-left.md","docs/adr/0004-left.md"]}]"#,
    );
    write_adr(
        root,
        "docs/adr/0004-left.md",
        "ステータス: 採択→旧形式は[ADR 0006](0006-end.md)",
    );
    write_adr(
        root,
        "docs/adr/0005-right.md",
        r#"Status: superseded [{"part":"別","by":["docs/adr/0006-end.md"]}]"#,
    );
    write_adr(root, "docs/adr/0006-end.md", "Status: accepted");
    assert_output(
        run(root, &["context", "docs/adr/0003-start.md"]),
        concat!(
            "root\tdocs/adr/0003-start.md\tsuperseded-pending\t\t\t\t\n",
            "adr\tdocs/adr/0000-old.md\tsuperseded\t\t\t\t\n",
            "adr\tdocs/adr/0001-parent.md\tsuperseded\t\t\t\t\n",
            "adr\tdocs/adr/0004-left.md\tsuperseded\t\t\t\t\n",
            "adr\tdocs/adr/0005-right.md\tsuperseded\t\t\t\t\n",
            "adr\tdocs/adr/0006-end.md\taccepted\t\t\t\t\n",
            "edge\tdocs/adr/0000-old.md\t\tdocs/adr/0001-parent.md\t全体\treplace\t\n",
            "edge\tdocs/adr/0001-parent.md\t\tdocs/adr/0003-start.md\t入力\\t行\\n\\\\\tsupplement\t追加\\t\\\\ \n",
            "edge\tdocs/adr/0001-parent.md\t\t\t\tnote\t注記\n",
            "edge\tdocs/adr/0001-parent.md\t\thttps://example.org/external.md\t外部\treplace\t\n",
            "edge\tdocs/adr/0003-start.md\t\tdocs/adr/0005-right.md\t範囲\treplace\t\n",
            "edge\tdocs/adr/0003-start.md\t\tdocs/adr/0004-left.md\t範囲\treplace\t\n",
            "edge\tdocs/adr/0003-start.md\t\tdocs/adr/0004-left.md\t範囲\treplace\t\n",
            "edge\tdocs/adr/0004-left.md\t\tdocs/adr/0006-end.md\t旧形式\treplace\t\n",
            "edge\tdocs/adr/0005-right.md\t\tdocs/adr/0006-end.md\t別\treplace\t\n",
        ),
    );
}

#[test]
fn adr0031_i3_cycle_and_unresolved_target_produce_no_stdout() {
    let dir = repo();
    let root = dir.path();
    let start = "docs/adr/0001-a.md";
    let child = "docs/adr/0002-b.md";
    write_adr(
        root,
        start,
        r#"Status: superseded [{"part":null,"by":["docs/adr/0002-b.md"]}]"#,
    );
    write_adr(
        root,
        child,
        r#"Status: superseded [{"part":null,"by":["docs/adr/0001-a.md"]}]"#,
    );
    let output = run(root, &["context", start]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    assert!(String::from_utf8(output.stderr).unwrap().contains("循環"));

    write_adr(root, child, "Status: accepted");
    write_adr(
        root,
        "docs/adr/0003-broken.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/9999-missing.md"]}]"#,
    );
    let output = run(root, &["context", start]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("docs/adr/0003-broken.md"), "{error}");
    assert!(error.contains("docs/adr/9999-missing.md"), "{error}");
}

#[test]
fn adr0031_i3_only_cycles_reachable_in_either_direction_fail() {
    let dir = repo();
    let root = dir.path();
    let start = "docs/adr/0001-a.md";
    write_adr(root, start, "Status: accepted");
    write_adr(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/0002-b.md"]}]"#,
    );
    assert_output(
        run(root, &["context", start]),
        "root\tdocs/adr/0001-a.md\taccepted\t\t\t\t\n",
    );

    write_adr(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/0002-b.md","docs/adr/0001-a.md"]}]"#,
    );
    let output = run(root, &["context", start]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    assert!(String::from_utf8(output.stderr).unwrap().contains("循環"));
}

#[test]
fn adr0031_i3_outside_adr_and_bad_arguments() {
    let dir = repo();
    let root = dir.path();
    write_adr(root, "docs/adr/0001-a.md", "Status: accepted");
    write_adr(root, "docs/not-an-adr.md", "Status: accepted");
    let output = run(root, &["context", "docs/not-an-adr.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("docs/not-an-adr.md")
    );

    for args in [
        &["context"][..],
        &["context", "docs/adr/0001-a.md", "docs/adr/0001-a.md"],
        &["context", "--list", "docs/adr/0001-a.md"],
    ] {
        let output = run(root, args);
        assert_eq!(output.status.code(), Some(64));
        assert_eq!(output.stdout, b"");
        assert!(String::from_utf8(output.stderr).unwrap().contains("usage:"));
    }
}

#[test]
fn adr0031_a3_help_describes_context() {
    let dir = repo();
    let output = run(dir.path(), &["--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("context <パス>"));
    assert!(help.contains("7列のTSV"));
}

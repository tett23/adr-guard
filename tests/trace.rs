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

fn write(root: &Path, path: &str, status: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("# ADR\n\n{status}\n")).unwrap();
}

fn trace(root: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .arg("trace")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

#[test]
fn inv1_trace_order() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→入力は[ADR 0002](0002-b.md)、出力は[ADR 0003](0003-c.md)",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        "ステータス: 採択→字句は[ADR 0004](0004-d.md)",
    );
    write(root, "docs/adr/0003-c.md", "Status: accepted");
    write(root, "docs/adr/0004-d.md", "Status: accepted");
    let expected = "docs/adr/0001-a.md\n├── 入力 -> docs/adr/0002-b.md\n│   └── 字句 -> docs/adr/0004-d.md\n└── 出力 -> docs/adr/0003-c.md\n";
    let output = trace(root, &["--graph", "docs/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected.as_bytes());
    let expected = "root\t\tdocs/adr/0001-a.md\t\t\t\nedge\tdocs/adr/0001-a.md\tdocs/adr/0002-b.md\t入力\treplace\t\nedge\tdocs/adr/0002-b.md\tdocs/adr/0004-d.md\t字句\treplace\t\nedge\tdocs/adr/0001-a.md\tdocs/adr/0003-c.md\t出力\treplace\t\n";
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected.as_bytes());
}

#[test]
fn inv2_trace_target() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/server/adr/0001-a.md",
        "ステータス: 採択→[server ADR 0002](0002-b.md)",
    );
    write(root, "docs/server/adr/0002-b.md", "Status: accepted");
    write(root, "docs/adr/0002-other.md", "Status: accepted");
    let output = trace(root, &["docs/server/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("docs/server/adr/0002-b.md")
    );
}

#[test]
fn inv3_trace_failure() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](0002-missing.md)",
    );
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn inv1_join_is_rendered_twice_without_expansion() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→入力は[ADR 0002](0002-b.md)、出力は[ADR 0003](0003-c.md)",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        "ステータス: 採択→字句は[ADR 0004](0004-d.md)",
    );
    write(
        root,
        "docs/adr/0003-c.md",
        "ステータス: 採択→字句は[ADR 0004](0004-d.md)",
    );
    write(root, "docs/adr/0004-d.md", "Status: accepted");
    let output = trace(root, &["--graph", "docs/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("└── 字句 -> docs/adr/0004-d.md [表示済み]"));
    let output = trace(root, &["--list", "docs/adr/0001-a.md"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .matches("docs/adr/0004-d.md")
            .count(),
        2
    );
}

#[test]
fn inv3_cycle_is_atomic() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](0002-b.md)",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        "ステータス: 採択→[ADR 0001](0001-a.md)",
    );
    for format in ["--list", "--graph"] {
        let output = trace(root, &[format, "docs/adr/0001-a.md"]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("循環"));
    }
}

#[test]
fn inv1_list_fields_escape_parts() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":"入力\t\\\"\n","by":["docs/adr/0002-b.md"]}]"#,
    );
    write(root, "docs/adr/0002-b.md", "Status: accepted");
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.lines().all(|line| line.split('\t').count() == 6));
    assert!(text.contains("入力\\t"), "{text:?}");
    assert!(text.contains("\\n"), "{text:?}");
}

#[test]
fn inv3_invalid_json_has_no_output() {
    let dir = repo();
    write(
        dir.path(),
        "docs/adr/0001-a.md",
        "Status: superseded [{bad}]",
    );
    let output = trace(dir.path(), &["docs/adr/0001-a.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}

#[test]
fn inv2_explicit_link_crosses_module_without_qualifier() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/server/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](../../client/adr/0002-b.md)",
    );
    write(root, "docs/server/adr/0002-local.md", "Status: accepted");
    write(root, "docs/client/adr/0002-b.md", "Status: accepted");
    let output = trace(root, &["docs/server/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("docs/client/adr/0002-b.md")
    );
}

#[test]
fn inv2_qualified_unlinked_reference() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/server/adr/0001-a.md",
        "ステータス: 採択→server ADR 0002",
    );
    write(root, "docs/server/adr/0002-b.md", "Status: accepted");
    write(root, "docs/adr/0002-other.md", "Status: accepted");
    let output = trace(root, &["docs/server/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("docs/server/adr/0002-b.md")
    );
}

#[test]
fn inv3_link_number_mismatch_is_atomic() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](0003-b.md)",
    );
    write(root, "docs/adr/0003-b.md", "Status: accepted");
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("番号が違います")
    );
}

#[cfg(unix)]
#[test]
fn inv3_symlinked_target_is_rejected() {
    use std::os::unix::fs::symlink;

    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "Status: superseded [{\"part\":null,\"by\":[\"docs/adr/0002-b.md\"]}]",
    );
    let outside = TempDir::new().unwrap();
    write(outside.path(), "0002-b.md", "Status: accepted");
    symlink(
        outside.path().join("0002-b.md"),
        root.join("docs/adr/0002-b.md"),
    )
    .unwrap();
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("シンボリックリンク")
    );
}

#[test]
fn inv1_deep_trace_uses_bounded_stack() {
    let dir = repo();
    let root = dir.path();
    const DEPTH: usize = 1300;
    for number in 1..=DEPTH {
        let path = format!("docs/adr/{number:04}-n.md");
        let status = if number == DEPTH {
            "Status: accepted".to_owned()
        } else {
            format!(
                "Status: superseded [{{\"part\":null,\"by\":[\"docs/adr/{:04}-n.md\"]}}]",
                number + 1
            )
        };
        write(root, &path, &status);
    }
    let output = trace(root, &["docs/adr/0001-n.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.stdout.iter().filter(|&&byte| byte == b'\n').count(),
        DEPTH
    );
}

#[test]
fn inv2_bare_numbers_and_linked_sequence() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](0002-b.md)、[0003](0003-c.md)",
    );
    write(root, "docs/adr/0002-b.md", "Status: accepted");
    write(root, "docs/adr/0003-c.md", "Status: accepted");
    let output = trace(root, &["docs/adr/0001-a.md"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("docs/adr/0002-b.md"));
    assert!(text.contains("docs/adr/0003-c.md"));
}

#[test]
fn adr0030_i1_i2_reverse_order_and_edge_fields() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→入力は[ADR 0002](0002-b.md)、出力は[ADR 0003](0003-c.md)",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded-pending [{"part":"字句","by":["docs/adr/0004-d.md"],"kind":"supplement","note":"追記"},{"part":"入力","by":["docs/adr/0004-d.md"]},{"part":"外部","by":["https://example.com/adr.md"]},{"part":"参考","by":[],"kind":"note","note":"補足資料"}]"#,
    );
    write(
        root,
        "docs/adr/0003-c.md",
        "ステータス: 採択→字句は[ADR 0004](0004-d.md)",
    );
    write(root, "docs/adr/0004-d.md", "Status: accepted");

    for args in [
        &["--reverse", "docs/adr/0004-d.md"][..],
        &["--list", "docs/adr/0004-d.md", "--reverse"],
    ] {
        let output = trace(root, args);
        assert!(output.status.success(), "{:?}", output);
        assert!(output.stderr.is_empty());
        assert_eq!(
            output.stdout,
            concat!(
                "root\t\tdocs/adr/0004-d.md\t\t\t\n",
                "edge\tdocs/adr/0002-b.md\tdocs/adr/0004-d.md\t字句\tsupplement\t追記\n",
                "edge\tdocs/adr/0001-a.md\tdocs/adr/0002-b.md\t入力\treplace\t\n",
                "edge\tdocs/adr/0002-b.md\tdocs/adr/0004-d.md\t入力\treplace\t\n",
                "edge\tdocs/adr/0003-c.md\tdocs/adr/0004-d.md\t字句\treplace\t\n",
                "edge\tdocs/adr/0001-a.md\tdocs/adr/0003-c.md\t出力\treplace\t\n",
            )
            .as_bytes()
        );
    }

    let output = trace(root, &["--reverse", "--graph", "docs/adr/0004-d.md"]);
    assert!(output.status.success(), "{:?}", output);
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        concat!(
            "docs/adr/0004-d.md\n",
            "├── 字句 <- docs/adr/0002-b.md (補足) (追記)\n",
            "│   └── 入力 <- docs/adr/0001-a.md\n",
            "├── 入力 <- docs/adr/0002-b.md [表示済み]\n",
            "└── 字句 <- docs/adr/0003-c.md\n",
            "    └── 出力 <- docs/adr/0001-a.md [表示済み]\n",
        )
        .as_bytes()
    );
}

#[test]
fn adr0030_i1_reverse_resolves_module_paths() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/server/adr/0001-a.md",
        "ステータス: 採択→[client ADR 0002](../../client/adr/0002-b.md)",
    );
    write(root, "docs/server/adr/0002-other.md", "Status: accepted");
    write(root, "docs/client/adr/0002-b.md", "Status: accepted");

    let output = trace(root, &["--reverse", "docs/client/adr/0002-b.md"]);
    assert!(output.status.success(), "{:?}", output);
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        concat!(
            "root\t\tdocs/client/adr/0002-b.md\t\t\t\n",
            "edge\tdocs/server/adr/0001-a.md\tdocs/client/adr/0002-b.md\t\treplace\t\n",
        )
        .as_bytes()
    );
    let output = trace(root, &["--reverse", "docs/server/adr/0002-other.md"]);
    assert!(output.status.success(), "{:?}", output);
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        b"root\t\tdocs/server/adr/0002-other.md\t\t\t\n"
    );
}

#[test]
fn adr0030_i2_disjoint_cycle_does_not_prevent_reverse_trace() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        "ステータス: 採択→[ADR 0002](0002-b.md)",
    );
    write(
        root,
        "docs/adr/0002-b.md",
        "ステータス: 採択→[ADR 0001](0001-a.md)",
    );
    write(root, "docs/adr/0003-c.md", "Status: accepted");
    for format in ["--list", "--graph"] {
        let success = trace(root, &["--reverse", format, "docs/adr/0003-c.md"]);
        assert!(success.status.success(), "{:?}", success);
        assert!(success.stderr.is_empty());
        let failure = trace(root, &["--reverse", format, "docs/adr/0001-a.md"]);
        assert_eq!(failure.status.code(), Some(1));
        assert!(failure.stdout.is_empty());
        assert!(String::from_utf8_lossy(&failure.stderr).contains("循環"));
    }
}

#[test]
fn adr0030_i2_broken_reverse_index_is_atomic() {
    for (status, diagnostic) in [
        (
            r#"Status: superseded [{"part":null,"by":["docs/adr/0003-missing.md"]}]"#,
            "0003-missing.md",
        ),
        ("Status: superseded [{bad}]", "docs/adr/0002-b.md"),
        ("Status: accepted\nStatus: accepted", "ステータスの行"),
    ] {
        let dir = repo();
        let root = dir.path();
        write(root, "docs/adr/0001-a.md", "Status: accepted");
        write(root, "docs/adr/0002-b.md", status);
        for format in ["--list", "--graph"] {
            let output = trace(root, &["--reverse", format, "docs/adr/0001-a.md"]);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&output.stderr).contains(diagnostic),
                "{:?}",
                output
            );
        }
    }
}

#[test]
fn adr0030_a1_reverse_does_not_allow_both_output_modes() {
    let dir = repo();
    let output = trace(
        dir.path(),
        &["--reverse", "--list", "--graph", "docs/adr/0001-a.md"],
    );
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"));
}

#[test]
fn adr0030_a2_help_explains_reverse() {
    let output = Command::new(BIN).arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>"));
    assert!(help.contains("--reverse    指定ADRから、それを修正先とする元のADRへさかのぼる。"));
}

fn assert_reachable_cycle_excluding_root_is_atomic(reverse: bool) {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/0002-b.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/0003-c.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0003-c.md",
        r#"Status: superseded [{"part":null,"by":["docs/adr/0002-b.md","docs/adr/0004-d.md"]}]"#,
    );
    write(root, "docs/adr/0004-d.md", "Status: accepted");

    for format in ["--list", "--graph"] {
        let output = if reverse {
            trace(root, &[format, "--reverse", "docs/adr/0004-d.md"])
        } else {
            trace(root, &[format, "docs/adr/0001-a.md"])
        };
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("循環"));
    }
}

#[test]
fn adr0023_i3_forward_reachable_cycle_excluding_root_is_atomic() {
    assert_reachable_cycle_excluding_root_is_atomic(false);
}

#[test]
fn adr0030_i2_reverse_reachable_cycle_excluding_root_is_atomic() {
    assert_reachable_cycle_excluding_root_is_atomic(true);
}

#[test]
fn adr0036_i1_i2_both_graph_and_list() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0000-init.md",
        r#"Status: superseded [{"part":"初期","by":["docs/adr/0001-a.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":"入力","by":["docs/adr/0003-c.md"]},{"part":"分岐","by":["docs/adr/0002-b.md"]},{"part":"別枝","by":["docs/adr/0099-side.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":"合流","by":["docs/adr/0003-c.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0003-c.md",
        r#"Status: superseded [{"part":"出力","by":["docs/adr/0004-d.md","docs/adr/0005-e.md"],"kind":"supplement","note":"追記"},{"part":"外部","by":["https://example.com/spec"]},{"part":"参考","by":[],"kind":"note","note":"メモ"}]"#,
    );
    write(
        root,
        "docs/adr/0004-d.md",
        r#"Status: superseded [{"part":"後続","by":["docs/adr/0006-f.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0005-e.md",
        r#"Status: superseded [{"part":"合流先","by":["docs/adr/0006-f.md"]}]"#,
    );
    write(root, "docs/adr/0006-f.md", "Status: accepted");
    write(root, "docs/adr/0007-isolated.md", "Status: accepted");
    write(root, "docs/adr/0099-side.md", "Status: accepted");

    let expected_graph = concat!(
        "docs/adr/0003-c.md\n",
        "├── 入力 <- docs/adr/0001-a.md\n",
        "│   └── 初期 <- docs/adr/0000-init.md\n",
        "├── 合流 <- docs/adr/0002-b.md\n",
        "│   └── 分岐 <- docs/adr/0001-a.md [表示済み]\n",
        "├── 出力 -> docs/adr/0004-d.md (補足) (追記)\n",
        "│   └── 後続 -> docs/adr/0006-f.md\n",
        "├── 出力 -> docs/adr/0005-e.md (補足) (追記)\n",
        "│   └── 合流先 -> docs/adr/0006-f.md [表示済み]\n",
        "├── 外部 -> https://example.com/spec\n",
        "└── 参考: メモ\n",
    );
    for args in [
        &["--both", "--graph", "docs/adr/0003-c.md"][..],
        &["docs/adr/0003-c.md", "--graph", "--both"],
    ] {
        let output = trace(root, args);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            expected_graph,
            "{args:?}"
        );
    }

    let expected_list = concat!(
        "root\t\tdocs/adr/0003-c.md\t\t\t\n",
        "edge\tdocs/adr/0001-a.md\tdocs/adr/0003-c.md\t入力\treplace\t\n",
        "edge\tdocs/adr/0000-init.md\tdocs/adr/0001-a.md\t初期\treplace\t\n",
        "edge\tdocs/adr/0002-b.md\tdocs/adr/0003-c.md\t合流\treplace\t\n",
        "edge\tdocs/adr/0001-a.md\tdocs/adr/0002-b.md\t分岐\treplace\t\n",
        "edge\tdocs/adr/0003-c.md\tdocs/adr/0004-d.md\t出力\tsupplement\t追記\n",
        "edge\tdocs/adr/0004-d.md\tdocs/adr/0006-f.md\t後続\treplace\t\n",
        "edge\tdocs/adr/0003-c.md\tdocs/adr/0005-e.md\t出力\tsupplement\t追記\n",
        "edge\tdocs/adr/0005-e.md\tdocs/adr/0006-f.md\t合流先\treplace\t\n",
        "edge\tdocs/adr/0003-c.md\thttps://example.com/spec\t外部\treplace\t\n",
        "edge\tdocs/adr/0003-c.md\t\t参考\tnote\tメモ\n",
    );
    for args in [
        &["--both", "docs/adr/0003-c.md"][..],
        &["--both", "--list", "docs/adr/0003-c.md"],
    ] {
        let output = trace(root, args);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            expected_list,
            "{args:?}"
        );
    }

    // 片側のみの起点では片方向の結果と一致する
    for format in ["--list", "--graph"] {
        let both_fwd = trace(root, &["--both", format, "docs/adr/0000-init.md"]);
        let fwd = trace(root, &[format, "docs/adr/0000-init.md"]);
        assert!(both_fwd.status.success());
        assert_eq!(both_fwd.stdout, fwd.stdout);

        let both_rev = trace(root, &["--both", format, "docs/adr/0006-f.md"]);
        let rev = trace(root, &["--reverse", format, "docs/adr/0006-f.md"]);
        assert!(both_rev.status.success());
        assert_eq!(both_rev.stdout, rev.stdout);

        let isolated = trace(root, &["--both", format, "docs/adr/0007-isolated.md"]);
        assert!(isolated.status.success());
        let expected = if format == "--graph" {
            "docs/adr/0007-isolated.md\n"
        } else {
            "root\t\tdocs/adr/0007-isolated.md\t\t\t\n"
        };
        assert_eq!(String::from_utf8(isolated.stdout).unwrap(), expected);
    }
}

#[test]
fn adr0036_i3_depth_limits_and_zero() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":"1段目","by":["docs/adr/0002-b.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":"2段目","by":["docs/adr/0003-c.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0003-c.md",
        r#"Status: superseded [{"part":"3段目","by":["docs/adr/0004-d.md"]},{"part":"外部","by":["https://example.com/3"]},{"part":"注","by":[],"kind":"note","note":"メモ"}]"#,
    );
    write(
        root,
        "docs/adr/0004-d.md",
        r#"Status: superseded [{"part":"4段目","by":["docs/adr/0005-e.md"]}]"#,
    );
    write(
        root,
        "docs/adr/0005-e.md",
        r#"Status: superseded [{"part":"5段目","by":["docs/adr/0006-f.md"]}]"#,
    );
    write(root, "docs/adr/0006-f.md", "Status: accepted");

    // --depth 0: 起点だけを出す
    for dir_args in [&[][..], &["--reverse"][..], &["--both"][..]] {
        let mut list_args = dir_args.to_vec();
        list_args.extend(["--depth", "0", "docs/adr/0003-c.md"]);
        let out = trace(root, &list_args);
        assert!(out.status.success(), "{dir_args:?}: {out:?}");
        assert!(out.stderr.is_empty());
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "root\t\tdocs/adr/0003-c.md\t\t\t\n"
        );

        let mut graph_args = dir_args.to_vec();
        graph_args.extend(["--graph", "--depth", "0", "docs/adr/0003-c.md"]);
        let out = trace(root, &graph_args);
        assert!(out.status.success(), "{dir_args:?}: {out:?}");
        assert!(out.stderr.is_empty());
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "docs/adr/0003-c.md\n"
        );
    }

    // --depth 1: 順方向・逆方向・両方向
    let fwd_d1 = trace(root, &["--graph", "--depth", "1", "docs/adr/0003-c.md"]);
    assert!(fwd_d1.status.success(), "{fwd_d1:?}");
    assert_eq!(
        String::from_utf8(fwd_d1.stdout).unwrap(),
        concat!(
            "docs/adr/0003-c.md\n",
            "├── 3段目 -> docs/adr/0004-d.md\n",
            "├── 外部 -> https://example.com/3\n",
            "└── 注: メモ\n",
        )
    );

    let rev_d1 = trace(
        root,
        &["--reverse", "--graph", "--depth", "1", "docs/adr/0003-c.md"],
    );
    assert!(rev_d1.status.success(), "{rev_d1:?}");
    assert_eq!(
        String::from_utf8(rev_d1.stdout).unwrap(),
        "docs/adr/0003-c.md\n└── 2段目 <- docs/adr/0002-b.md\n"
    );

    let both_d1_graph = trace(
        root,
        &["--both", "--graph", "--depth", "1", "docs/adr/0003-c.md"],
    );
    assert!(both_d1_graph.status.success(), "{both_d1_graph:?}");
    assert_eq!(
        String::from_utf8(both_d1_graph.stdout).unwrap(),
        concat!(
            "docs/adr/0003-c.md\n",
            "├── 2段目 <- docs/adr/0002-b.md\n",
            "├── 3段目 -> docs/adr/0004-d.md\n",
            "├── 外部 -> https://example.com/3\n",
            "└── 注: メモ\n",
        )
    );

    let both_d1_list = trace(root, &["--both", "--depth", "1", "docs/adr/0003-c.md"]);
    assert!(both_d1_list.status.success(), "{both_d1_list:?}");
    assert_eq!(
        String::from_utf8(both_d1_list.stdout).unwrap(),
        concat!(
            "root\t\tdocs/adr/0003-c.md\t\t\t\n",
            "edge\tdocs/adr/0002-b.md\tdocs/adr/0003-c.md\t2段目\treplace\t\n",
            "edge\tdocs/adr/0003-c.md\tdocs/adr/0004-d.md\t3段目\treplace\t\n",
            "edge\tdocs/adr/0003-c.md\thttps://example.com/3\t外部\treplace\t\n",
            "edge\tdocs/adr/0003-c.md\t\t注\tnote\tメモ\n",
        )
    );

    // --depth 2: 2段目まで出力し、3段目（0006-f）は出ない
    let both_d2_graph = trace(
        root,
        &["--both", "--graph", "--depth", "2", "docs/adr/0003-c.md"],
    );
    assert!(both_d2_graph.status.success(), "{both_d2_graph:?}");
    assert_eq!(
        String::from_utf8(both_d2_graph.stdout).unwrap(),
        concat!(
            "docs/adr/0003-c.md\n",
            "├── 2段目 <- docs/adr/0002-b.md\n",
            "│   └── 1段目 <- docs/adr/0001-a.md\n",
            "├── 3段目 -> docs/adr/0004-d.md\n",
            "│   └── 4段目 -> docs/adr/0005-e.md\n",
            "├── 外部 -> https://example.com/3\n",
            "└── 注: メモ\n",
        )
    );

    // 存在しない起点は --depth 0 でも終了コード 1 かつ標準出力が空
    for args in [
        &["--depth", "0", "docs/adr/9999-missing.md"][..],
        &["--reverse", "--depth", "0", "docs/adr/9999-missing.md"],
        &["--both", "--depth", "0", "docs/adr/9999-missing.md"],
    ] {
        let out = trace(root, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }

    // --depth 0 でも壊れた索引・構文エラーは終了コード 1 かつ標準出力が空
    let broken_dir = repo();
    let broken_root = broken_dir.path();
    write(broken_root, "docs/adr/0001-a.md", "Status: accepted");
    write(
        broken_root,
        "docs/adr/0002-b.md",
        "Status: superseded [{bad}]",
    );
    for args in [
        &["--reverse", "--depth", "0", "docs/adr/0001-a.md"][..],
        &["--both", "--depth", "0", "docs/adr/0001-a.md"],
        &["--depth", "0", "docs/adr/0002-b.md"],
    ] {
        let out = trace(broken_root, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }

    // 自己参照は --depth 0 では成功し、--depth 1 で循環エラーになる
    let self_dir = repo();
    let self_root = self_dir.path();
    write(
        self_root,
        "docs/adr/0001-self.md",
        r#"Status: superseded [{"part":"自己","by":["docs/adr/0001-self.md"]}]"#,
    );
    for dir_args in [&[][..], &["--reverse"][..], &["--both"][..]] {
        let mut d0 = dir_args.to_vec();
        d0.extend(["--depth", "0", "docs/adr/0001-self.md"]);
        let out0 = trace(self_root, &d0);
        assert!(out0.status.success(), "{d0:?}: {out0:?}");
        assert_eq!(
            String::from_utf8(out0.stdout).unwrap(),
            "root\t\tdocs/adr/0001-self.md\t\t\t\n"
        );

        let mut d1 = dir_args.to_vec();
        d1.extend(["--depth", "1", "docs/adr/0001-self.md"]);
        let out1 = trace(self_root, &d1);
        assert_eq!(out1.status.code(), Some(1), "{d1:?}");
        assert!(out1.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out1.stderr).contains("循環"));
    }

    // 2段の循環は --depth 1 では範囲外、--depth 2 で循環エラーになる
    let two_cycle_dir = repo();
    let two_cycle_root = two_cycle_dir.path();
    write(
        two_cycle_root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":"往","by":["docs/adr/0002-b.md"]}]"#,
    );
    write(
        two_cycle_root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":"復","by":["docs/adr/0001-a.md"]}]"#,
    );
    for dir_args in [&[][..], &["--reverse"][..], &["--both"][..]] {
        let mut d1 = dir_args.to_vec();
        d1.extend(["--depth", "1", "docs/adr/0001-a.md"]);
        let out1 = trace(two_cycle_root, &d1);
        assert!(out1.status.success(), "{d1:?}: {out1:?}");

        let mut d2 = dir_args.to_vec();
        d2.extend(["--depth", "2", "docs/adr/0001-a.md"]);
        let out2 = trace(two_cycle_root, &d2);
        assert_eq!(out2.status.code(), Some(1), "{d2:?}");
        assert!(out2.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out2.stderr).contains("循環"));
    }

    // 順方向で --depth 1 の範囲外にある壊れた参照は --depth 1 では成功し、--depth 2 で失敗する
    let partial_dir = repo();
    let partial_root = partial_dir.path();
    write(
        partial_root,
        "docs/adr/0001-a.md",
        r#"Status: superseded [{"part":"次","by":["docs/adr/0002-b.md"]}]"#,
    );
    write(
        partial_root,
        "docs/adr/0002-b.md",
        r#"Status: superseded [{"part":"欠","by":["docs/adr/9999-missing.md"]}]"#,
    );
    let ok_d1 = trace(partial_root, &["--depth", "1", "docs/adr/0001-a.md"]);
    assert!(ok_d1.status.success(), "{ok_d1:?}");
    let err_d2 = trace(partial_root, &["--depth", "2", "docs/adr/0001-a.md"]);
    assert_eq!(err_d2.status.code(), Some(1));
    assert!(err_d2.stdout.is_empty());
}

#[test]
fn adr0036_i4_invalid_arguments() {
    let dir = repo();
    let root = dir.path();
    write(root, "docs/adr/0001-a.md", "Status: accepted");
    for args in [
        &["--reverse", "--both", "docs/adr/0001-a.md"][..],
        &["--list", "--graph", "docs/adr/0001-a.md"],
        &["--reverse", "--reverse", "docs/adr/0001-a.md"],
        &["--both", "--both", "docs/adr/0001-a.md"],
        &["--list", "--list", "docs/adr/0001-a.md"],
        &["--graph", "--graph", "docs/adr/0001-a.md"],
        &["--depth", "1", "--depth", "2", "docs/adr/0001-a.md"],
        &["docs/adr/0001-a.md", "--depth"],
        &["--depth", "--graph", "docs/adr/0001-a.md"],
        &["--depth", "-1", "docs/adr/0001-a.md"],
        &["--depth", "abc", "docs/adr/0001-a.md"],
        &["--depth", "", "docs/adr/0001-a.md"],
        &["--both"],
        &["docs/adr/0001-a.md", "docs/adr/0001-a.md"],
        &["--unknown", "docs/adr/0001-a.md"],
    ] {
        let out = trace(root, args);
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("usage:"),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn adr0036_a2_help_mentions_both_and_depth() {
    let output = Command::new(BIN).arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("trace [--reverse|--both] [--list|--graph] [--depth <N>] <path>"));
    assert!(help.contains("--both       指定ADRから元のADRと修正先のADRの両方向をたどる（--reverse とは併用できない）。"));
    assert!(help.contains(
        "--depth <N>  起点からたどる最大段数を0以上の整数で指定する。0なら起点だけを出す。"
    ));
}

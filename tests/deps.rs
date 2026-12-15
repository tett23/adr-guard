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

fn deps(root: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .arg("deps")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn adr0038_i3_deps_order_list_graph_and_cycles() {
    // 1. --order の基本 (A -> B -> C)、辞書順最小優先 Kahn 法、外部 URL
    let dir = repo();
    let p = dir.path();
    write(
        p,
        "docs/adr/0001-a.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0002-b.md","https://example.com/ext.md"]}"#,
    );
    write(
        p,
        "docs/adr/0002-b.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0003-c.md"]}"#,
    );
    write(p, "docs/adr/0003-c.md", "Status: accepted");
    write(
        p,
        "docs/adr/0004-d.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0003-c.md"]}"#,
    );
    write(p, "docs/adr/0005-e.md", "Status: accepted-pending");

    let out = deps(p, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(out.stderr.is_empty());
    // in-degree 0: 0003-c, 0005-e -> pop 0003-c -> unlocks 0002-b, 0004-d ->
    // ready: 0002-b, 0004-d, 0005-e -> pop 0002-b -> unlocks 0001-a ->
    // pop 0001-a, 0004-d, 0005-e
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0003-c.md\n\
         docs/adr/0002-b.md\n\
         docs/adr/0001-a.md\n\
         docs/adr/0004-d.md\n\
         docs/adr/0005-e.md\n"
    );

    // 2. --unimplemented と --scope（外部依存の検証と対象集合の絞り込み）
    let out = deps(p, &["--unimplemented"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0002-b.md\n\
         docs/adr/0001-a.md\n\
         docs/adr/0004-d.md\n\
         docs/adr/0005-e.md\n"
    );

    write(
        p,
        "docs/sub/adr/0001-sub.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0002-b.md"]}"#,
    );
    write(p, "docs/sub/adr/0002-sub2.md", "Status: accepted");
    let out = deps(p, &["--scope", "docs/sub"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/sub/adr/0001-sub.md\ndocs/sub/adr/0002-sub2.md\n"
    );
    let out = deps(p, &["--unimplemented", "--scope", "docs/sub"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "docs/sub/adr/0001-sub.md\n");

    // 外部 ADR 経由の間接依存 (pending -> accepted -> pending) の順序保持
    write(
        p,
        "docs/adr/0006-f.md",
        r#"Status: accepted {"depends":["docs/adr/0007-g.md"]}"#,
    );
    write(p, "docs/adr/0007-g.md", "Status: accepted-pending");
    write(
        p,
        "docs/adr/0000-top.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0006-f.md"]}"#,
    );
    let out = deps(p, &["--unimplemented"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_owned).collect();
    let pos_g = lines
        .iter()
        .position(|l| l == "docs/adr/0007-g.md")
        .unwrap();
    let pos_top = lines
        .iter()
        .position(|l| l == "docs/adr/0000-top.md")
        .unwrap();
    assert!(pos_g < pos_top, "{lines:?}");

    // 3. <path> 省略時 --list
    let out = deps(p, &["--list", "--scope", "docs/sub"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "edge\tdocs/sub/adr/0001-sub.md\tdocs/adr/0002-b.md\n"
    );

    // 4. <path> 指定時: 相対パス解決、--list (既定)、--graph、--reverse、--both、--depth、--order
    let sub_cwd = p.join("docs/adr");
    let out = deps(&sub_cwd, &["0001-a.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "root\t\tdocs/adr/0001-a.md\n\
         edge\tdocs/adr/0001-a.md\tdocs/adr/0002-b.md\n\
         edge\tdocs/adr/0002-b.md\tdocs/adr/0003-c.md\n\
         edge\tdocs/adr/0001-a.md\thttps://example.com/ext.md\n"
    );

    let out = deps(p, &["--graph", "docs/adr/0001-a.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0001-a.md\n\
         ├── -> docs/adr/0002-b.md\n\
         │   └── -> docs/adr/0003-c.md\n\
         └── -> https://example.com/ext.md\n"
    );

    // --both --graph on 0002-b.md
    let out = deps(p, &["--graph", "--both", "docs/adr/0002-b.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0002-b.md\n\
         ├── <- docs/adr/0001-a.md\n\
         ├── <- docs/sub/adr/0001-sub.md\n\
         └── -> docs/adr/0003-c.md\n"
    );

    // --reverse --order on 0002-b.md: 0002-b (target) comes before 0001-a and 0001-sub (sources)
    let out = deps(p, &["--reverse", "--order", "docs/adr/0002-b.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0002-b.md\n\
         docs/adr/0001-a.md\n\
         docs/sub/adr/0001-sub.md\n"
    );

    // --both --order --depth 1 on 0002-b.md
    let out = deps(
        p,
        &["--both", "--order", "--depth", "1", "docs/adr/0002-b.md"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/adr/0003-c.md\n\
         docs/adr/0002-b.md\n\
         docs/adr/0001-a.md\n\
         docs/sub/adr/0001-sub.md\n"
    );

    // --depth 0
    let out = deps(p, &["--depth", "0", "--order", "docs/adr/0001-a.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "docs/adr/0001-a.md\n");

    // 合流先の [表示済み]
    let diamond = repo();
    let dp = diamond.path();
    write(
        dp,
        "docs/adr/0001-a.md",
        r#"Status: accepted {"depends":["docs/adr/0002-b.md","docs/adr/0003-c.md"]}"#,
    );
    write(
        dp,
        "docs/adr/0002-b.md",
        r#"Status: accepted {"depends":["docs/adr/0004-d.md"]}"#,
    );
    write(
        dp,
        "docs/adr/0003-c.md",
        r#"Status: accepted {"depends":["docs/adr/0004-d.md"]}"#,
    );
    write(dp, "docs/adr/0004-d.md", "Status: accepted");
    let out = deps(dp, &["--graph", "docs/adr/0001-a.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        concat!(
            "docs/adr/0001-a.md\n",
            "├── -> docs/adr/0002-b.md\n",
            "│   └── -> docs/adr/0004-d.md\n",
            "└── -> docs/adr/0003-c.md\n",
            "    └── -> docs/adr/0004-d.md [表示済み]\n",
        )
    );

    // 5. 循環と欠落のエラー (終了コード 1、標準出力空)
    let bad = repo();
    let bp = bad.path();
    write(
        bp,
        "docs/adr/0001-a.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0002-b.md"]}"#,
    );
    write(
        bp,
        "docs/adr/0002-b.md",
        r#"Status: accepted-pending {"depends":["docs/adr/0001-a.md"]}"#,
    );
    write(bp, "docs/adr/0003-ok.md", "Status: accepted");
    let out = deps(bp, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(text(&out.stderr).contains("循環"), "{}", text(&out.stderr));

    // 到達範囲外の循環は起点指定時や --scope 指定時に失敗しない
    let out = deps(bp, &["docs/adr/0003-ok.md"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // 依存先の欠落
    write(
        bp,
        "docs/adr/0002-b.md",
        r#"Status: accepted-pending {"depends":["docs/adr/9999-missing.md"]}"#,
    );
    let out = deps(bp, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(
        text(&out.stderr).contains("docs/adr/9999-missing.md"),
        "{}",
        text(&out.stderr)
    );

    // 構文エラー
    write(bp, "docs/adr/0002-b.md", "Status: proposed {}");
    let out = deps(bp, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());

    // 不正な --scope
    let out = deps(bp, &["--scope", "no-such-dir"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());

    // 6. 引数の誤り (終了コード 64)
    let bad_args: &[&[&str]] = &[
        &["docs/adr/0001-a.md", "--unimplemented"],
        &["docs/adr/0001-a.md", "--scope", "docs/adr"],
        &["--graph"],
        &["--reverse"],
        &["--both"],
        &["--depth", "1"],
        &["--reverse", "--both", "docs/adr/0001-a.md"],
        &["--list", "--graph", "docs/adr/0001-a.md"],
        &["--list", "--order", "docs/adr/0001-a.md"],
        &["--graph", "--order", "docs/adr/0001-a.md"],
        &["--order", "--order"],
        &["--unimplemented", "--unimplemented"],
        &["--depth"],
        &["--depth", "--list", "docs/adr/0001-a.md"],
        &["--depth", "abc", "docs/adr/0001-a.md"],
        &["--scope"],
        &["--scope", "--list"],
        &["docs/adr/0001-a.md", "docs/adr/0002-b.md"],
    ];
    for args in bad_args {
        let out = deps(p, args);
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(text(&out.stderr).starts_with("usage:"), "{args:?}");
    }
}

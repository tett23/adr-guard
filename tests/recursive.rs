//! ADR 0033, ADR 0034: ディレクトリの下のリポジトリの ADR をまとめて一覧する。

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Output};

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

fn write(dir: &Path, path: &str, status: &str) {
    let file = dir.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("# ADR\n\nStatus: {status}\n")).unwrap();
}

/// ADR を置いてコミットしたリポジトリを `dir` に作る。
fn init(dir: &Path, adrs: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
    for (path, status) in adrs {
        write(dir, path, status);
    }
    git(dir, &["add", "-A"]);
    git(
        dir,
        &["commit", "-q", "--no-verify", "--allow-empty", "-m", "init"],
    );
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

fn ok(output: &Output) -> Vec<String> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    lines(output)
}

/// 深さ1の `a` と、深さ2の `group/b`（worktree `group/b-wt` を持つ）。
fn tree() -> TempDir {
    let base = TempDir::new().unwrap();
    let p = base.path();
    init(
        &p.join("a"),
        &[
            ("docs/adr/0001-a.md", "proposed"),
            ("docs/adr/0002-b.md", "accepted-pending"),
            ("docs/adr/0003-c.md", "accepted"),
        ],
    );
    let b = p.join("group/b");
    init(&b, &[("docs/adr/0001-x.md", "proposed")]);
    git(&b, &["worktree", "add", "-q", "../b-wt", "-b", "topic"]);
    let wt = p.join("group/b-wt");
    write(&wt, "docs/adr/0002-y.md", "accepted-pending");
    base
}

#[test]
fn recursive_inv1_inv3_lines() {
    let base = tree();
    let p = base.path();
    let cases: [(&str, &[&str]); 6] = [
        ("list", &[]),
        ("list", &["--status"]),
        ("proposed", &[]),
        ("proposed", &["--status"]),
        ("unimplemented", &[]),
        ("unimplemented", &["--status"]),
    ];
    for (command, extra) in cases {
        let expected: BTreeSet<String> = [
            ("a", "a"),
            ("group/b", "group/b"),
            ("group/b", "group/b-wt"),
        ]
        .iter()
        .flat_map(|(name, dir)| {
            let mut args = vec![command];
            args.extend_from_slice(extra);
            ok(&run(&p.join(dir), &args))
                .into_iter()
                .map(move |line| format!("{name}\t{line}"))
        })
        .collect();
        let mut args = vec![command, "--recursive"];
        args.extend_from_slice(extra);
        let actual = ok(&run(p, &args));
        assert_eq!(
            actual.iter().cloned().collect::<BTreeSet<_>>(),
            expected,
            "{command} {extra:?}"
        );
        // リポジトリの名前、パス、ステータスの順に並ぶ（ADR 0033）
        let key = |line: &String| {
            let fields: Vec<&str> = line.split('\t').collect();
            let (name, path) = (fields[0], fields[fields.len() - 1]);
            (name.to_owned(), path.to_owned(), line.clone())
        };
        let mut sorted = actual.clone();
        sorted.sort_by_key(key);
        assert_eq!(actual, sorted, "{command} {extra:?}: sorted");
    }
    assert_eq!(
        ok(&run(p, &["proposed", "--recursive", "--status"])),
        vec![
            "a\tproposed\tdocs/adr/0001-a.md",
            "group/b\tproposed\tdocs/adr/0001-x.md"
        ]
    );
    assert_eq!(
        ok(&run(p, &["unimplemented", "--recursive"])),
        vec!["a\tdocs/adr/0002-b.md", "group/b\tdocs/adr/0002-y.md"]
    );
}

#[test]
fn recursive_inv2_duplicates() {
    let base = TempDir::new().unwrap();
    let p = base.path();
    let r = p.join("r");
    init(&r, &[("docs/adr/0001-a.md", "proposed")]);
    git(&r, &["worktree", "add", "-q", "../r-wt", "-b", "topic"]);
    // 同じステータスなら1行
    assert_eq!(
        ok(&run(p, &["list", "--recursive", "--status"])),
        vec!["r\tproposed\tdocs/adr/0001-a.md"]
    );
    // ステータスが違えば2行
    write(&p.join("r-wt"), "docs/adr/0001-a.md", "accepted");
    assert_eq!(
        ok(&run(p, &["list", "--recursive", "--status"])),
        vec![
            "r\taccepted\tdocs/adr/0001-a.md",
            "r\tproposed\tdocs/adr/0001-a.md"
        ]
    );
}

#[test]
fn recursive_inv4_depth() {
    let base = tree();
    let p = base.path();
    let names = |args: &[&str]| -> BTreeSet<String> {
        ok(&run(p, args))
            .iter()
            .map(|line| line.split('\t').next().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(&["list", "--recursive", "--depth", "1"]),
        BTreeSet::from(["a".to_owned()])
    );
    assert!(names(&["list", "--recursive", "--depth", "0"]).is_empty());
    assert_eq!(
        names(&["list", "--recursive", "--depth", "2"]),
        BTreeSet::from(["a".to_owned(), "group/b".to_owned()])
    );
    assert_eq!(
        names(&["list", "--recursive"]),
        BTreeSet::from(["a".to_owned(), "group/b".to_owned()])
    );
}

#[test]
fn recursive_inv5_nested() {
    let base = TempDir::new().unwrap();
    let p = base.path();
    let outer = p.join("outer");
    init(&outer, &[("docs/adr/0001-a.md", "proposed")]);
    init(
        &outer.join("vendor/inner"),
        &[("docs/adr/0001-z.md", "proposed")],
    );
    assert_eq!(
        ok(&run(p, &["proposed", "--recursive"])),
        vec!["outer\tdocs/adr/0001-a.md"]
    );
}

#[test]
fn recursive_inv6_names() {
    // 主な作業ツリーの隣の worktree は、主な作業ツリーの名前で1組
    let base = tree();
    let p = base.path();
    let names: BTreeSet<String> = ok(&run(p, &["list", "--recursive"]))
        .iter()
        .map(|line| line.split('\t').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        BTreeSet::from(["a".to_owned(), "group/b".to_owned()])
    );

    // 基準のディレクトリの外の worktree の ADR も出る
    let outside = TempDir::new().unwrap();
    let wt = outside.path().join("wt");
    git(
        &p.join("a"),
        &[
            "worktree",
            "add",
            "-q",
            wt.to_str().unwrap(),
            "-b",
            "outside",
        ],
    );
    write(&wt, "docs/adr/0009-out.md", "proposed");
    assert!(
        ok(&run(p, &["proposed", "--recursive"])).contains(&"a\tdocs/adr/0009-out.md".to_owned())
    );

    // 基準のディレクトリ自身がリポジトリの根なら `.`
    assert_eq!(
        ok(&run(&p.join("group/b"), &["proposed", "--recursive"])),
        vec![".\tdocs/adr/0001-x.md"]
    );
    // --dir で基準のディレクトリを指定する
    assert_eq!(
        ok(&run(p, &["proposed", "--recursive", "--dir", "group"])),
        vec!["b\tdocs/adr/0001-x.md"]
    );
}

#[test]
fn recursive_inv7_unchanged() {
    let base = tree();
    let a = base.path().join("a");
    assert_eq!(
        ok(&run(&a, &["proposed", "--status"])),
        vec!["proposed\tdocs/adr/0001-a.md"]
    );
    assert_eq!(ok(&run(&a, &["list"])).len(), 3);
}

#[test]
fn recursive_arguments() {
    let base = tree();
    let p = base.path();
    for args in [
        &["list", "--depth", "1"][..],
        &["list", "--dir", "."],
        &["list", "--recursive", "--depth", "-1"],
        &["list", "--recursive", "--depth", "x"],
        &["list", "--recursive", "--depth"],
        &["list", "--recursive", "--dir"],
        &["list", "--recursive", "--recursive"],
        &["unimplemented", "--recursive", "--scope", "a"],
    ] {
        assert_eq!(run(p, args).status.code(), Some(64), "{args:?}");
    }
    let missing = run(p, &["list", "--recursive", "--dir", "no-such-dir"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(lines(&missing).is_empty());

    // 空のディレクトリは空の出力で成功
    let empty = TempDir::new().unwrap();
    assert!(ok(&run(empty.path(), &["list", "--recursive"])).is_empty());
}

#[cfg(unix)]
#[test]
fn recursive_symlinks_are_not_followed() {
    let base = TempDir::new().unwrap();
    let elsewhere = TempDir::new().unwrap();
    init(
        &elsewhere.path().join("r"),
        &[("docs/adr/0001-a.md", "proposed")],
    );
    std::os::unix::fs::symlink(elsewhere.path(), base.path().join("link")).unwrap();
    assert!(ok(&run(base.path(), &["list", "--recursive"])).is_empty());
}

#[cfg(unix)]
#[test]
fn recursive_dir_symlink_is_accepted() {
    let base = tree();
    let link_parent = TempDir::new().unwrap();
    let link = link_parent.path().join("link");
    std::os::unix::fs::symlink(base.path(), &link).unwrap();
    let output = run(
        link_parent.path(),
        &["proposed", "--recursive", "--dir", link.to_str().unwrap()],
    );
    assert_eq!(
        ok(&output),
        vec!["a\tdocs/adr/0001-a.md", "group/b\tdocs/adr/0001-x.md"]
    );
}

#[test]
fn recursive_broken_repository_is_reported() {
    let base = tree();
    let p = base.path();
    let broken = p.join("broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join(".git"), "gitdir: /no/such/gitdir\n").unwrap();
    let output = run(p, &["proposed", "--recursive"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        lines(&output),
        vec!["a\tdocs/adr/0001-a.md", "group/b\tdocs/adr/0001-x.md"]
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("リポジトリを読めませんでした"), "{stderr}");
}

/// `repo` に worktree `name` を作り、`.git` ファイルを消して `prunable` にする。
fn make_prunable(repo: &Path, name: &str) {
    git(
        repo,
        &["worktree", "add", "-q", &format!("../{name}"), "-b", name],
    );
    let wt = repo.parent().unwrap().join(name);
    std::fs::remove_file(wt.join(".git")).unwrap();
    assert!(wt.is_dir());
    let listed = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(repo)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&listed.stdout);
    assert!(
        text.lines()
            .any(|l| l == "prunable" || l.starts_with("prunable ")),
        "{text}"
    );
}

#[test]
fn adr0034_i1_i2_i3_prunable_worktree_is_skipped() {
    let base = tree();
    let p = base.path();
    let expected = ok(&run(p, &["proposed", "--recursive"]));
    make_prunable(&p.join("group/b"), "gone1");
    let one = run(p, &["proposed", "--recursive"]);
    assert_eq!(one.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&one.stderr), "");
    assert_eq!(lines(&one), expected);
    make_prunable(&p.join("group/b"), "gone2");
    let two = run(p, &["proposed", "--recursive"]);
    assert_eq!(two.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&two.stderr), "");
    assert_eq!(lines(&two), expected);
}

#[test]
fn adr0034_i1_i4_other_failures_are_reported() {
    let base = tree();
    let p = base.path();
    make_prunable(&p.join("group/b"), "gone1");
    let broken = p.join("broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join(".git"), "gitdir: /no/such/gitdir\n").unwrap();
    let output = run(p, &["proposed", "--recursive"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("broken"), "{stderr}");
    assert!(!stderr.contains("gone1"), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
}

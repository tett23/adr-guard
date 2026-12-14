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

/// ADR 0035 用。主な作業ツリー `zmain` と、worktree `a1`、`a2`。
fn paths_tree() -> TempDir {
    let base = TempDir::new().unwrap();
    let p = base.path();
    let main = p.join("zmain");
    init(
        &main,
        &[
            ("docs/adr/0001-a.md", "proposed"),
            ("docs/adr/0002-both.md", "proposed"),
            ("docs/adr/0005-flip.md", "accepted"),
        ],
    );
    git(&main, &["worktree", "add", "-q", "../a1", "-b", "a1"]);
    git(&main, &["worktree", "add", "-q", "../a2", "-b", "a2"]);
    write(&p.join("a1"), "docs/adr/0003-only-a1.md", "proposed");
    write(&p.join("a1"), "docs/adr/0004-x.md", "proposed");
    write(&p.join("a1"), "docs/adr/0005-flip.md", "proposed");
    write(&p.join("a2"), "docs/adr/0004-x.md", "accepted-pending");
    base
}

/// 出力の各行が、現在のディレクトリから開けるファイルで、中身が `statuses` のどれかであること。
fn assert_openable(cwd: &Path, output: &[String], statuses: &[&str]) {
    for line in output {
        let content =
            std::fs::read_to_string(cwd.join(line)).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert!(
            statuses
                .iter()
                .any(|status| content.contains(&format!("Status: {status}\n"))),
            "{line}: {content}"
        );
    }
}

#[test]
fn adr0035_i1_i3_i4_i5_recursive_selection() {
    let base = paths_tree();
    let p = base.path();
    // 主な作業ツリーを優先する。主な作業ツリーで対象でなければ、対象になる worktree を選ぶ
    let proposed = ok(&run(p, &["proposed", "--recursive", "--paths"]));
    assert_eq!(
        proposed,
        [
            "zmain/docs/adr/0001-a.md",
            "zmain/docs/adr/0002-both.md",
            "a1/docs/adr/0003-only-a1.md",
            "a1/docs/adr/0004-x.md",
            "a1/docs/adr/0005-flip.md",
        ]
    );
    assert_openable(p, &proposed, &["proposed"]);
    // 一つの ADR が一行だけ。集合は --paths 無しと同じ
    let plain = ok(&run(p, &["proposed", "--recursive"]));
    assert_eq!(proposed.len(), plain.len());
    let files = |lines: &[String]| -> BTreeSet<String> {
        lines
            .iter()
            .map(|line| line.rsplit('/').next().unwrap().to_owned())
            .collect()
    };
    assert_eq!(files(&proposed), files(&plain));
    // ステータスが worktree ごとに違う ADR は、パスがバイト順で最初の worktree
    let list = ok(&run(p, &["list", "--recursive", "--paths"]));
    assert_eq!(
        list,
        [
            "zmain/docs/adr/0001-a.md",
            "zmain/docs/adr/0002-both.md",
            "a1/docs/adr/0003-only-a1.md",
            "a1/docs/adr/0004-x.md",
            "zmain/docs/adr/0005-flip.md",
        ]
    );
    assert_openable(p, &list, &["proposed", "accepted-pending", "accepted"]);
    assert_eq!(list.len(), ok(&run(p, &["list", "--recursive"])).len());
    let unimplemented = ok(&run(p, &["unimplemented", "--recursive", "--paths"]));
    assert_eq!(unimplemented, ["a2/docs/adr/0004-x.md"]);
    assert_openable(p, &unimplemented, &["accepted-pending"]);
    // 基準のディレクトリの外の worktree は .. を使う
    let outer = TempDir::new().unwrap();
    let q = outer.path();
    init(&q.join("r/m"), &[("docs/adr/0001-a.md", "accepted")]);
    git(
        &q.join("r/m"),
        &["worktree", "add", "-q", "../../wts/w1", "-b", "w1"],
    );
    write(&q.join("wts/w1"), "docs/adr/0002-b.md", "proposed");
    let outside = ok(&run(&q.join("r"), &["proposed", "--recursive", "--paths"]));
    assert_eq!(outside, ["../wts/w1/docs/adr/0002-b.md"]);
    assert_openable(&q.join("r"), &outside, &["proposed"]);
}

#[test]
fn adr0035_i6_dir_does_not_change_base() {
    let base = TempDir::new().unwrap();
    let p = base.path();
    init(&p.join("sub/r"), &[("docs/adr/0001-a.md", "proposed")]);
    let output = ok(&run(
        p,
        &["proposed", "--recursive", "--dir", "sub", "--paths"],
    ));
    assert_eq!(output, ["sub/r/docs/adr/0001-a.md"]);
    assert_openable(p, &output, &["proposed"]);
    let output = ok(&run(
        &p.join("sub/r"),
        &["proposed", "--recursive", "--dir", "..", "--paths"],
    ));
    assert_eq!(output, ["docs/adr/0001-a.md"]);
}

#[test]
fn adr0035_i1_symlinked_current_directory_recursive() {
    let base = TempDir::new().unwrap();
    let p = base.path();
    init(&p.join("real/r"), &[("docs/adr/0001-a.md", "proposed")]);
    std::fs::create_dir_all(p.join("real/r/src")).unwrap();
    let links = TempDir::new().unwrap();
    let link = links.path().join("link");
    std::os::unix::fs::symlink(p.join("real/r/src"), &link).unwrap();
    let output = ok(&run(
        &link,
        &[
            "proposed",
            "--recursive",
            "--dir",
            p.join("real").to_str().unwrap(),
            "--paths",
        ],
    ));
    assert_eq!(output, ["../docs/adr/0001-a.md"]);
    assert_openable(&link, &output, &["proposed"]);
}

#[test]
fn adr0035_i8_invalid_arguments() {
    let base = paths_tree();
    let p = base.path().join("zmain");
    for args in [
        &["list", "--paths", "--status"][..],
        &["list", "--status", "--paths"],
        &["list", "--paths", "--paths"],
        &["proposed", "--paths", "--status"],
        &["proposed", "--paths", "--paths"],
        &["unimplemented", "--paths", "--status"],
        &["unimplemented", "--paths", "--paths"],
        &["list", "--paths", "--recursive", "--status"],
        &["proposed", "--paths", "--recursive", "--paths"],
        &["unimplemented", "--paths", "--scope", ".", "--recursive"],
        &["list", "--paths", "--dir", "."],
        &["list", "--paths", "--depth", "1"],
    ] {
        let output = run(&p, args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

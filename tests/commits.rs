//! `links --commits` の結合テスト（ADR 0017）。

use std::path::Path;
use std::process::{Command, Stdio};

use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_adr-guard");
const COMMITTED_ADR: &str = "docs/adr/0001-a.md";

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

fn run(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = Command::new(BIN)
        .args(args)
        .current_dir(dir)
        .env_remove("ADR_GUARD_ALLOW")
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// コミットを2つ作り、1つ目の完全なハッシュを返す。`origin` は `remote` に設定する。
fn repo(remote: Option<&str>) -> (TempDir, String) {
    let dir = TempDir::new().unwrap();
    let p = dir.path();
    git(p, &["init", "-q"]);
    git(p, &["config", "user.name", "test"]);
    git(p, &["config", "user.email", "test@example.com"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    if let Some(remote) = remote {
        git(p, &["remote", "add", "origin", remote]);
    }
    write(p, "a.txt", "1\n");
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "first"]);
    let first = git(p, &["rev-parse", "HEAD"]);
    write(
        p,
        COMMITTED_ADR,
        &format!(
            "# ADR 0001: a\n\nStatus: accepted\n\n本文 {}\n",
            &first[..7]
        ),
    );
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "second"]);
    (dir, first)
}

fn with_docs(dir: &Path, first: &str) {
    let short = &first[..7];
    write(dir, "README.md", &format!("変更は {short} と abcdef1\n"));
    write(
        dir,
        "docs/adr/0002-b.md",
        &format!("# ADR 0002: b\n\nStatus: proposed\n\n{short}\n"),
    );
}

const GITHUB: Option<&str> = Some("git@github.com:o/r.git");

#[test]
fn adr0017_links_without_commits_ignores_hashes() {
    let (dir, first) = repo(GITHUB);
    with_docs(dir.path(), &first);
    assert_eq!(run(dir.path(), &["links"]), (0, String::new()));
}

#[test]
fn adr0017_links_commits_reports_resolvable_hashes_only() {
    let (dir, first) = repo(GITHUB);
    with_docs(dir.path(), &first);
    let short = &first[..7];
    let (code, stderr) = run(dir.path(), &["links", "--commits"]);
    assert_eq!(code, 1);
    assert!(
        stderr.contains(&format!(
            "README.md:1: コミット {short} にリンクがありません"
        )),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!(
            "docs/adr/0002-b.md:5: コミット {short} にリンクがありません"
        )),
        "{stderr}"
    );
    assert!(!stderr.contains("abcdef1"), "{stderr}");
}

#[test]
fn adr0017_fix_commits_rewrites_all_but_committed_adr() {
    let (dir, first) = repo(GITHUB);
    let p = dir.path();
    with_docs(p, &first);
    let short = &first[..7];
    let link = format!("[{short}](https://github.com/o/r/commit/{first})");
    let (code, stderr) = run(p, &["links", "--fix", "--commits"]);
    assert_eq!(code, 1, "{stderr}");
    assert_eq!(read(p, "README.md"), format!("変更は {link} と abcdef1\n"));
    assert!(read(p, "docs/adr/0002-b.md").contains(&link));
    assert!(!read(p, COMMITTED_ADR).contains("]("));
    assert!(
        stderr.contains("README.md: 1件の参照をリンクにしました"),
        "{stderr}"
    );
    assert!(stderr.contains("--include-committed"), "{stderr}");
}

#[test]
fn adr0017_fix_include_committed_then_check_and_pre_commit() {
    let (dir, first) = repo(GITHUB);
    let p = dir.path();
    with_docs(p, &first);
    let (code, stderr) = run(p, &["links", "--fix", "--include-committed", "--commits"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(run(p, &["links", "--commits"]), (0, String::new()));
    assert!(read(p, COMMITTED_ADR).contains(&format!("/commit/{first})")));
    git(p, &["add", COMMITTED_ADR]);
    assert_eq!(run(p, &["pre-commit", "--allow-links"]).0, 0);
    assert_eq!(run(p, &["pre-commit"]).0, 1);
}

#[test]
fn adr0017_option_order_is_free_and_duplicates_are_usage_errors() {
    let (a, first) = repo(GITHUB);
    let (b, _) = repo(GITHUB);
    with_docs(a.path(), &first);
    with_docs(b.path(), &first);
    let ra = run(a.path(), &["links", "--commits", "--fix"]);
    let rb = run(b.path(), &["links", "--fix", "--commits"]);
    assert_eq!(ra, rb);
    assert_eq!(read(a.path(), "README.md"), read(b.path(), "README.md"));
    assert_eq!(run(a.path(), &["links", "--commits", "--commits"]).0, 64);
}

#[test]
fn adr0017_requires_a_github_origin_only_with_commits() {
    for remote in [None, Some("https://gitlab.com/o/r.git")] {
        let (dir, first) = repo(remote);
        with_docs(dir.path(), &first);
        let (code, stderr) = run(dir.path(), &["links", "--commits"]);
        assert_eq!(code, 1, "{remote:?}");
        assert!(
            stderr.contains("links: origin が GitHub のリポジトリではありません"),
            "{stderr}"
        );
        assert_eq!(run(dir.path(), &["links"]), (0, String::new()));
    }
}

#[test]
fn adr0017_help_mentions_commits() {
    let output = Command::new(BIN).arg("--help").output().unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("--commits"));
    assert!(help.contains("adr-guard links --fix --commits"));
}

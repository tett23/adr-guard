//! ディレクトリの下のリポジトリの ADR をまとめて一覧する（ADR 0033）。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::{Output, adr_paths, ai, git, relpath, status, work_tree_files_in};

/// `--recursive` のオプション。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options<'a> {
    /// 基準のディレクトリ（`--dir`）。省いたときは現在のディレクトリ
    pub dir: Option<&'a str>,
    /// 探す深さの上限（`--depth`）。省いたときは上限なし
    pub depth: Option<usize>,
}

/// リポジトリの根（`.git` がディレクトリかファイルとしてあるディレクトリ）か。
fn is_root(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// 基準のディレクトリから深さ優先で辿り、見つけたリポジトリの根。根の中には入らず、
/// シンボリックリンクは辿らない。深さが上限のディレクトリの中は読まない。
fn find_roots(dir: &Path, depth: usize, limit: Option<usize>) -> Vec<PathBuf> {
    if is_root(dir) {
        return vec![dir.to_path_buf()];
    }
    if limit.is_some_and(|limit| depth >= limit) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name() != ".git")
        .map(|entry| entry.path())
        .collect();
    children.sort();
    children
        .iter()
        .flat_map(|child| find_roots(child, depth + 1, limit))
        .collect()
}

/// `git worktree list --porcelain` の項目。
struct Worktree {
    path: PathBuf,
    bare: bool,
    /// git が `git worktree prune` で片付けてよいとした (ADR 0034)。
    prunable: bool,
}

fn worktrees(root: &Path) -> Option<Vec<Worktree>> {
    let output = git(&["worktree", "list", "--porcelain"], root)?;
    let text = String::from_utf8_lossy(&output);
    Some(
        text.split("\n\n")
            .filter_map(|block| {
                let mut lines = block.lines();
                let path = lines.next()?.strip_prefix("worktree ")?;
                Some(Worktree {
                    path: PathBuf::from(path),
                    bare: block.lines().any(|line| line == "bare"),
                    prunable: block
                        .lines()
                        .any(|line| line == "prunable" || line.starts_with("prunable ")),
                })
            })
            .collect(),
    )
}

fn common_dir(root: &Path) -> Option<PathBuf> {
    let output = git(
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        root,
    )?;
    PathBuf::from(String::from_utf8_lossy(&output).trim())
        .canonicalize()
        .ok()
}

/// 基準のディレクトリからの相対パス。基準のディレクトリの下になければ None。空なら `.`。
fn relative(base: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(base).ok()?.to_string_lossy().into_owned();
    Some(if rest.is_empty() {
        ".".to_owned()
    } else {
        rest
    })
}

/// 見つけた一つのリポジトリ。
struct Repository {
    roots: Vec<PathBuf>,
    worktrees: Vec<Worktree>,
}

impl Repository {
    fn name(&self, base: &Path) -> String {
        let main = self
            .worktrees
            .first()
            .filter(|worktree| !worktree.bare)
            .and_then(|worktree| worktree.path.canonicalize().ok())
            .and_then(|path| relative(base, &path));
        main.unwrap_or_else(|| {
            self.roots
                .iter()
                .filter_map(|root| relative(base, root))
                .min()
                .unwrap_or_else(|| ".".to_owned())
        })
    }
}

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Entry {
    path: String,
    status: Option<String>,
    depends: Vec<String>,
}

/// 一つの作業ツリーの ADR の（パス、ステータスの元の値、依存一覧）。列挙できなければ None。
fn entries(
    dir: &Path,
    include: &impl Fn(Option<&status::StatusLine>) -> bool,
) -> Option<Vec<Entry>> {
    let (root, files) = work_tree_files_in(dir)?;
    Some(
        adr_paths(&files)
            .into_iter()
            .filter_map(|path| {
                let content = std::fs::read(root.join(&path))
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default();
                let line = status::status(&content);
                include(line.as_ref()).then(|| match line {
                    Some(line) => Entry {
                        path,
                        status: Some(line.raw.to_owned()),
                        depends: line.depends,
                    },
                    None => Entry {
                        path,
                        status: None,
                        depends: Vec::new(),
                    },
                })
            })
            .collect(),
    )
}

/// `<サブコマンド> --recursive` を実行する。
pub fn run(
    command: &str,
    output: Output,
    options: &Options,
    ai: bool,
    include: impl Fn(Option<&status::StatusLine>) -> bool,
) -> ExitCode {
    let fail = |message: String| -> ExitCode {
        if ai {
            ai::error(command, &message)
        } else {
            eprintln!("{command}: {message}");
            ExitCode::FAILURE
        }
    };
    let given = options.dir.unwrap_or(".");
    let base = match Path::new(given).canonicalize() {
        Ok(base) if base.is_dir() => base,
        Ok(_) => return fail(format!("{given}: ディレクトリではありません")),
        Err(error) => return fail(format!("{given}: {error}")),
    };
    let with_status = output == Output::Status;
    let cwd = match std::env::current_dir().and_then(|cwd| cwd.canonicalize()) {
        Ok(cwd) => cwd,
        Err(error) => return fail(format!("現在のディレクトリを解決できませんでした: {error}")),
    };
    let mut errors = Vec::new();
    let mut record_error = |path: String, message: &str| {
        if ai {
            errors.push(json!({ "path": path, "message": message }));
        } else {
            eprintln!("{command}: {path}: {message}");
            errors.push(Value::Null);
        }
    };
    let mut repositories: BTreeMap<PathBuf, Repository> = BTreeMap::new();
    for root in find_roots(&base, 0, options.depth) {
        let root = root.canonicalize().unwrap_or(root);
        let Some(common) = common_dir(&root) else {
            record_error(root.display().to_string(), "リポジトリを読めませんでした");
            continue;
        };
        if let Some(repository) = repositories.get_mut(&common) {
            repository.roots.push(root);
            continue;
        }
        let Some(worktrees) = worktrees(&root) else {
            record_error(root.display().to_string(), "リポジトリを読めませんでした");
            continue;
        };
        repositories.insert(
            common,
            Repository {
                roots: vec![root],
                worktrees,
            },
        );
    }

    let mut lines: BTreeMap<String, BTreeSet<Entry>> = BTreeMap::new();
    // --paths: (リポジトリの名前, ADR のパス) ごとに選んだ worktree。主な作業ツリーを優先し、
    // なければパスがバイト順で最初のもの (ADR 0035)
    let mut chosen: BTreeMap<(String, String), (bool, PathBuf)> = BTreeMap::new();
    for repository in repositories.values() {
        let name = repository.name(&base);
        let collected = lines.entry(name.clone()).or_default();
        for (index, worktree) in repository
            .worktrees
            .iter()
            .enumerate()
            .filter(|(_, worktree)| !worktree.bare && !worktree.prunable && worktree.path.is_dir())
        {
            match entries(&worktree.path, &include) {
                Some(found) => {
                    let canonical = worktree
                        .path
                        .canonicalize()
                        .unwrap_or_else(|_| worktree.path.clone());
                    for entry in &found {
                        let candidate = (index != 0, canonical.clone());
                        chosen
                            .entry((name.clone(), entry.path.clone()))
                            .and_modify(|current| {
                                *current = (*current).clone().min(candidate.clone())
                            })
                            .or_insert(candidate);
                    }
                    collected.extend(found.into_iter().map(|entry| {
                        let (status, depends) = if !with_status {
                            (None, Vec::new())
                        } else if ai {
                            (entry.status, entry.depends)
                        } else {
                            (Some(entry.status.unwrap_or_default()), Vec::new())
                        };
                        Entry {
                            path: entry.path,
                            status,
                            depends,
                        }
                    }));
                }
                None => {
                    record_error(
                        worktree.path.display().to_string(),
                        "ADRを列挙できませんでした",
                    );
                }
            }
        }
    }

    let failed = !errors.is_empty();
    let code = if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    };
    if ai {
        let items: Vec<Value> = if output == Output::Paths {
            chosen
                .iter()
                .map(|((name, path), (_, worktree))| {
                    json!({
                        "repository": name,
                        "path": relpath::relative_path(&cwd, &worktree.join(path)),
                    })
                })
                .collect()
        } else {
            lines
                .iter()
                .flat_map(|(name, entries)| {
                    entries.iter().map(move |entry| {
                        if with_status {
                            json!({
                                "repository": name,
                                "path": entry.path,
                                "status": entry.status,
                                "depends": entry.depends,
                            })
                        } else {
                            json!({
                                "repository": name,
                                "path": entry.path,
                            })
                        }
                    })
                })
                .collect()
        };
        return ai::respond_with(
            command,
            !failed,
            json!({
                "recursive": true,
                "mode": output.name(),
                "items": items,
                "errors": errors,
            }),
            code,
        );
    }

    let out: String = if output == Output::Paths {
        chosen
            .iter()
            .map(|((_, path), (_, worktree))| {
                format!("{}\n", relpath::relative_path(&cwd, &worktree.join(path)))
            })
            .collect()
    } else {
        lines
            .iter()
            .flat_map(|(name, entries)| {
                entries.iter().map(move |entry| {
                    if with_status {
                        format!(
                            "{name}\t{}\t{}\n",
                            entry.status.as_deref().unwrap_or(""),
                            entry.path
                        )
                    } else {
                        format!("{name}\t{}\n", entry.path)
                    }
                })
            })
            .collect()
    };
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    code
}

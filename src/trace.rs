//! ADRのステータスにある修正を順方向と逆方向にたどる（ADR 0023、0030）。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::revisions;
use crate::status::{self, Change, Kind, Status, Target};

#[derive(Clone)]
struct Edge {
    source: String,
    part: Option<String>,
    /// 修正先。注記の種類では None（ADR 0025）
    target: Option<String>,
    kind: Kind,
    note: Option<String>,
}

impl Edge {
    /// たどる先のADRのパス。URL と注記はたどらない（ADR 0025）。
    fn local_target(&self) -> Option<&str> {
        match Target::of(self.target.as_deref()?) {
            Target::Path(path) => Some(path),
            Target::Url(_) => None,
        }
    }
}

struct Frame {
    path: String,
    edges: Vec<Edge>,
    next: usize,
    /// 各祖先の後に兄弟の枝があるか。
    later_siblings: Vec<bool>,
}

fn checked_file(root: &Path, path: &str) -> Result<PathBuf, String> {
    let mut file = root.to_path_buf();
    for component in Path::new(path).components() {
        file.push(component);
        let metadata = std::fs::symlink_metadata(&file)
            .map_err(|error| format!("{path}: 読み込みに失敗しました: {error}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("{path}: シンボリックリンクをたどれません"));
        }
    }
    Ok(file)
}

fn edges(root: &Path, path: &str, adrs: &[String]) -> Result<Vec<Edge>, String> {
    let file = checked_file(root, path)?;
    let content = std::fs::read_to_string(file)
        .map_err(|error| format!("{path}: 読み込みに失敗しました: {error}"))?;
    let Some(line) = status::status(&content) else {
        return Err(format!("{path}: ステータスの行がちょうど1つ必要です"));
    };
    let canonical = status::is_reserved(line.raw);
    if canonical {
        status::parse_canonical_line(&format!("Status: {}", line.raw))
            .map_err(|error| format!("{path}: {error}"))?;
    }
    let changes = match line.status {
        Status::Superseded(changes) | Status::SupersededPending(changes) if canonical => changes,
        Status::Superseded(_) => revisions::resolve_legacy(path, line.raw, adrs)
            .map_err(|error| format!("{path}: {error}"))?,
        _ => Vec::<Change>::new(),
    };
    changes
        .into_iter()
        .flat_map(|change| {
            let targets: Vec<Option<String>> = if change.by.is_empty() {
                vec![None]
            } else {
                change.by.iter().cloned().map(Some).collect()
            };
            targets.into_iter().map(move |target| Edge {
                source: path.to_owned(),
                part: change.part.clone(),
                target,
                kind: change.kind,
                note: change.note.clone(),
            })
        })
        .map(|edge| match edge.local_target() {
            Some(next) if !adrs.iter().any(|adr| adr == next) => {
                Err(format!("{path}: 修正先 {next} がありません"))
            }
            _ => Ok(edge),
        })
        .collect()
}

/// リポジトリ相対パスの昇順で各ADRを読み、修正先ごとに参照元を集める。
fn reverse_index(root: &Path, adrs: &[String]) -> Result<HashMap<String, Vec<Edge>>, String> {
    let mut incoming = HashMap::<String, Vec<Edge>>::new();
    for path in adrs {
        for edge in edges(root, path, adrs)? {
            if let Some(target) = edge.local_target() {
                incoming.entry(target.to_owned()).or_default().push(edge);
            }
        }
    }
    Ok(incoming)
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

fn render(
    start: &str,
    graph: bool,
    reverse: bool,
    edges_at: impl Fn(&str) -> Result<Vec<Edge>, String>,
) -> Result<String, String> {
    let mut output = if graph {
        format!("{}\n", escape(start))
    } else {
        format!("root\t\t{}\t\t\t\n", escape(start))
    };
    let mut seen = HashSet::from([start.to_owned()]);
    let mut ancestors = seen.clone();
    let mut stack = vec![Frame {
        path: start.to_owned(),
        edges: edges_at(start)?,
        next: 0,
        later_siblings: Vec::new(),
    }];
    while let Some(frame) = stack.last_mut() {
        if frame.next == frame.edges.len() {
            ancestors.remove(&frame.path);
            stack.pop();
            continue;
        }
        let edge = &frame.edges[frame.next];
        let last = frame.next + 1 == frame.edges.len();
        frame.next += 1;
        let (destination, next) = if reverse {
            (Some(edge.source.as_str()), Some(edge.source.as_str()))
        } else {
            (edge.target.as_deref(), edge.local_target())
        };
        let next = next.map(str::to_owned);
        if let Some(next) = next.as_ref().filter(|next| ancestors.contains(*next)) {
            return Err(format!("{}: {next} への参照が循環しています", frame.path));
        }
        let already_seen = next.as_ref().is_some_and(|next| !seen.insert(next.clone()));
        if graph {
            for later in &frame.later_siblings {
                output.push_str(if *later { "│   " } else { "    " });
            }
            output.push_str(if last { "└── " } else { "├── " });
            output.push_str(&escape(edge.part.as_deref().unwrap_or("(範囲指定なし)")));
            match (destination, edge.kind, &edge.note) {
                (None, _, note) => {
                    output.push_str(": ");
                    output.push_str(&escape(note.as_deref().unwrap_or_default()));
                }
                (Some(target), kind, note) => {
                    output.push_str(if reverse { " <- " } else { " -> " });
                    output.push_str(&escape(target));
                    if kind == Kind::Supplement {
                        output.push_str(" (補足)");
                    }
                    if let Some(note) = note {
                        output.push_str(&format!(" ({})", escape(note)));
                    }
                }
            }
            if already_seen {
                output.push_str(" [表示済み]");
            }
            output.push('\n');
        } else {
            output.push_str(&format!(
                "edge\t{}\t{}\t{}\t{}\t{}\n",
                escape(&edge.source),
                escape(edge.target.as_deref().unwrap_or("")),
                escape(edge.part.as_deref().unwrap_or("")),
                edge.kind.name(),
                escape(edge.note.as_deref().unwrap_or("")),
            ));
        }
        if let Some(next_path) = next.filter(|_| !already_seen) {
            let mut later_siblings = frame.later_siblings.clone();
            later_siblings.push(!last);
            ancestors.insert(next_path.clone());
            stack.push(Frame {
                edges: edges_at(&next_path)?,
                path: next_path,
                next: 0,
                later_siblings,
            });
        }
    }
    Ok(output)
}

/// 作業ツリーにあるADRの修正関係を表示する。
pub fn run(path: &str, graph: bool, reverse: bool) -> ExitCode {
    let Some((root, adrs)) = crate::adr_files() else {
        eprintln!("trace: ADRを列挙できませんでした");
        return ExitCode::FAILURE;
    };
    if std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        eprintln!("trace: {path}: シンボリックリンクをたどれません");
        return ExitCode::FAILURE;
    }
    let absolute = Path::new(path).canonicalize();
    let relative = absolute
        .as_ref()
        .ok()
        .and_then(|path| path.strip_prefix(&root).ok());
    let Some(relative) = relative.and_then(|path| path.to_str()) else {
        eprintln!("trace: {path}: ADRのパスを解決できませんでした");
        return ExitCode::FAILURE;
    };
    if !adrs.iter().any(|adr| adr == relative) {
        eprintln!("trace: {path}: ADRの一覧にありません");
        return ExitCode::FAILURE;
    }
    let result = if reverse {
        reverse_index(&root, &adrs).and_then(|incoming| {
            render(relative, graph, true, |path| {
                Ok(incoming.get(path).cloned().unwrap_or_default())
            })
        })
    } else {
        render(relative, graph, false, |path| edges(&root, path, &adrs))
    };
    match result {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("trace: {error}");
            ExitCode::FAILURE
        }
    }
}

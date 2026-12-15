//! ADRのステータスにある修正をたどり、関連するADRを一覧する（ADR 0023、0030、0031、0036）。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::revisions;
use crate::status::{self, Change, Kind, Status, Target};

/// `trace` がたどる向き（ADR 0030、0036）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse,
    Both,
}

#[derive(Clone)]
struct Edge {
    source: String,
    /// 同じ元のADR内での変更と修正先の出現順。
    index: usize,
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
    depth: usize,
}

struct Document {
    state: &'static str,
    edges: Vec<Edge>,
}

struct Index<'a> {
    documents: HashMap<&'a str, Document>,
    incoming: HashMap<String, Vec<(&'a str, usize)>>,
}

impl Index<'_> {
    fn edges_at(&self, path: &str, reverse: bool) -> Vec<Edge> {
        if reverse {
            return self
                .incoming
                .get(path)
                .into_iter()
                .flatten()
                .map(|&(source, index)| self.documents[source].edges[index].clone())
                .collect();
        }
        self.documents[path].edges.clone()
    }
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

fn read_document(root: &Path, path: &str, adrs: &[String]) -> Result<Document, String> {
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
    let state = match &line.status {
        Status::Proposed => "proposed",
        Status::Accepted => "accepted",
        Status::AcceptedNotImplemented => "accepted-pending",
        Status::Superseded(_) => "superseded",
        Status::SupersededPending(_) => "superseded-pending",
        Status::Rejected => "rejected",
        Status::Discarded => "discarded",
        Status::Deprecated => "deprecated",
        Status::Unknown => "unknown",
    };
    let changes = match line.status {
        Status::Superseded(changes) | Status::SupersededPending(changes) if canonical => changes,
        Status::Superseded(_) => revisions::resolve_legacy(path, line.raw, adrs)
            .map_err(|error| format!("{path}: {error}"))?,
        _ => Vec::<Change>::new(),
    };
    let edges = changes
        .into_iter()
        .flat_map(|change| {
            let targets: Vec<Option<String>> = if change.by.is_empty() {
                vec![None]
            } else {
                change.by.iter().cloned().map(Some).collect()
            };
            targets.into_iter().map(move |target| {
                (
                    target,
                    change.part.clone(),
                    change.kind,
                    change.note.clone(),
                )
            })
        })
        .enumerate()
        .map(|(index, (target, part, kind, note))| Edge {
            source: path.to_owned(),
            index,
            part,
            target,
            kind,
            note,
        })
        .map(|edge| match edge.local_target() {
            Some(next) if !adrs.iter().any(|adr| adr == next) => {
                Err(format!("{path}: 修正先 {next} がありません"))
            }
            _ => Ok(edge),
        })
        .collect::<Result<_, _>>()?;
    Ok(Document { state, edges })
}

/// リポジトリ相対パスの昇順で各ADRを読み、修正先ごとに参照元を集める。
fn index<'a>(root: &Path, adrs: &'a [String]) -> Result<Index<'a>, String> {
    let mut index = Index {
        documents: HashMap::new(),
        incoming: HashMap::new(),
    };
    for path in adrs {
        let document = read_document(root, path, adrs)?;
        for edge in &document.edges {
            if let Some(target) = edge.local_target() {
                index
                    .incoming
                    .entry(target.to_owned())
                    .or_default()
                    .push((path.as_str(), edge.index));
            }
        }
        index.documents.insert(path.as_str(), document);
    }
    Ok(index)
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

struct Step<'a> {
    edge: &'a Edge,
    destination: Option<&'a str>,
    later_siblings: &'a [bool],
    last: bool,
    already_seen: bool,
}

struct WalkOptions {
    reverse: bool,
    max_depth: Option<usize>,
    root_has_later_siblings: bool,
}

impl WalkOptions {
    fn simple(reverse: bool) -> Self {
        Self {
            reverse,
            max_depth: None,
            root_has_later_siblings: false,
        }
    }
}

fn walk(
    start: &str,
    options: WalkOptions,
    edges_at: impl Fn(&str) -> Result<Vec<Edge>, String>,
    mut visit: impl FnMut(Step<'_>),
) -> Result<HashSet<String>, String> {
    let mut seen = HashSet::from([start.to_owned()]);
    let mut ancestors = seen.clone();
    let start_edges = edges_at(start)?;
    let mut stack = if options.max_depth == Some(0) {
        Vec::new()
    } else {
        vec![Frame {
            path: start.to_owned(),
            edges: start_edges,
            next: 0,
            later_siblings: Vec::new(),
            depth: 0,
        }]
    };
    while let Some(frame) = stack.last_mut() {
        if frame.next == frame.edges.len() {
            ancestors.remove(&frame.path);
            stack.pop();
            continue;
        }
        let edge = &frame.edges[frame.next];
        let last = frame.next + 1 == frame.edges.len()
            && !(frame.depth == 0 && options.root_has_later_siblings);
        frame.next += 1;
        let (destination, next) = if options.reverse {
            (Some(edge.source.as_str()), Some(edge.source.as_str()))
        } else {
            (edge.target.as_deref(), edge.local_target())
        };
        let next = next.map(str::to_owned);
        if let Some(next) = next.as_ref().filter(|next| ancestors.contains(*next)) {
            return Err(format!("{}: {next} への参照が循環しています", frame.path));
        }
        let already_seen = next.as_ref().is_some_and(|next| !seen.insert(next.clone()));
        visit(Step {
            edge,
            destination,
            later_siblings: &frame.later_siblings,
            last,
            already_seen,
        });
        let next_depth = frame.depth + 1;
        if let Some(next_path) = next
            .filter(|_| !already_seen && options.max_depth.is_none_or(|limit| next_depth < limit))
        {
            let mut later_siblings = frame.later_siblings.clone();
            later_siblings.push(!last);
            ancestors.insert(next_path.clone());
            stack.push(Frame {
                edges: edges_at(&next_path)?,
                path: next_path,
                next: 0,
                later_siblings,
                depth: next_depth,
            });
        }
    }
    Ok(seen)
}

fn append_step(output: &mut String, graph: bool, reverse: bool, step: Step<'_>) {
    let edge = step.edge;
    if graph {
        for later in step.later_siblings {
            output.push_str(if *later { "│   " } else { "    " });
        }
        output.push_str(if step.last {
            "└── "
        } else {
            "├── "
        });
        output.push_str(&escape(edge.part.as_deref().unwrap_or("(範囲指定なし)")));
        match (step.destination, edge.kind, &edge.note) {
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
        if step.already_seen {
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
}

fn render(
    start: &str,
    graph: bool,
    passes: &[(bool, bool)],
    max_depth: Option<usize>,
    edges_at: impl Fn(&str, bool) -> Result<Vec<Edge>, String>,
) -> Result<String, String> {
    let mut output = if graph {
        format!("{}\n", escape(start))
    } else {
        format!("root\t\t{}\t\t\t\n", escape(start))
    };
    for &(reverse, root_has_later_siblings) in passes {
        walk(
            start,
            WalkOptions {
                reverse,
                max_depth,
                root_has_later_siblings,
            },
            |path| edges_at(path, reverse),
            |step| append_step(&mut output, graph, reverse, step),
        )?;
    }
    Ok(output)
}

fn context_row(output: &mut String, fields: [&str; 7]) {
    output.push_str(&fields.map(escape).join("\t"));
    output.push('\n');
}

fn context(root: &Path, start: &str, adrs: &[String]) -> Result<String, String> {
    let index = index(root, adrs)?;
    let mut changes = BTreeSet::new();
    let mut record = |step: Step<'_>| {
        changes.insert((step.edge.source.clone(), step.edge.index));
    };
    let forward = walk(
        start,
        WalkOptions::simple(false),
        |path| Ok(index.edges_at(path, false)),
        &mut record,
    )?;
    let reverse = walk(
        start,
        WalkOptions::simple(true),
        |path| Ok(index.edges_at(path, true)),
        &mut record,
    )?;
    let paths: BTreeSet<_> = forward.into_iter().chain(reverse).collect();

    let mut output = String::new();
    context_row(
        &mut output,
        ["root", start, index.documents[start].state, "", "", "", ""],
    );
    for path in &paths {
        let document = &index.documents[path.as_str()];
        if path != start {
            context_row(&mut output, ["adr", path, document.state, "", "", "", ""]);
        }
        for edge in &document.edges {
            if edge.local_target().is_none() {
                changes.insert((edge.source.clone(), edge.index));
            }
        }
    }
    for (source, position) in changes {
        let edge = &index.documents[source.as_str()].edges[position];
        context_row(
            &mut output,
            [
                "edge",
                &source,
                "",
                edge.target.as_deref().unwrap_or(""),
                edge.part.as_deref().unwrap_or(""),
                edge.kind.name(),
                edge.note.as_deref().unwrap_or(""),
            ],
        );
    }
    Ok(output)
}

fn run_from_adr(
    command: &str,
    path: &str,
    render: impl FnOnce(&Path, &str, &[String]) -> Result<String, String>,
) -> ExitCode {
    let Some((root, adrs)) = crate::adr_files() else {
        eprintln!("{command}: ADRを列挙できませんでした");
        return ExitCode::FAILURE;
    };
    if std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        eprintln!("{command}: {path}: シンボリックリンクをたどれません");
        return ExitCode::FAILURE;
    }
    let absolute = Path::new(path).canonicalize();
    let relative = absolute
        .as_ref()
        .ok()
        .and_then(|path| path.strip_prefix(&root).ok());
    let Some(relative) = relative.and_then(|path| path.to_str()) else {
        eprintln!("{command}: {path}: ADRのパスを解決できませんでした");
        return ExitCode::FAILURE;
    };
    if !adrs.iter().any(|adr| adr == relative) {
        eprintln!("{command}: {path}: ADRの一覧にありません");
        return ExitCode::FAILURE;
    }
    match render(&root, relative, &adrs) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{command}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// 作業ツリーにあるADRの修正関係を表示する。
pub fn run(path: &str, graph: bool, direction: Direction, max_depth: Option<usize>) -> ExitCode {
    run_from_adr("trace", path, |root, start, adrs| {
        if direction == Direction::Forward {
            return render(start, graph, &[(false, false)], max_depth, |path, _| {
                read_document(root, path, adrs).map(|document| document.edges)
            });
        }
        let index = index(root, adrs)?;
        let passes: Vec<(bool, bool)> = if direction == Direction::Both {
            let has_forward = !index.edges_at(start, false).is_empty();
            vec![(true, has_forward), (false, false)]
        } else {
            vec![(true, false)]
        };
        render(start, graph, &passes, max_depth, |path, reverse| {
            Ok(index.edges_at(path, reverse))
        })
    })
}

/// 起点と前後の修正関係を7列のTSVで表示する。
pub fn run_context(path: &str) -> ExitCode {
    run_from_adr("context", path, context)
}

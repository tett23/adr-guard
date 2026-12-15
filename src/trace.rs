//! ADRのステータスにある修正をたどり、関連するADRを一覧する（ADR 0023、0030、0031、0036）。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::status::{self, Change, Kind, Status, Target};
use crate::{ai, revisions};

/// `trace` がたどる向き（ADR 0030、0036）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse,
    Both,
}

impl Direction {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Reverse => "reverse",
            Self::Both => "both",
        }
    }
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
    depends: Vec<String>,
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

pub(crate) fn checked_file(root: &Path, path: &str) -> Result<PathBuf, String> {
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
    let state = line.status.name();
    let depends = line.depends;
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
    Ok(Document {
        state,
        depends,
        edges,
    })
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

pub(crate) fn escape(value: &str) -> String {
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
    depth: usize,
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
            depth: frame.depth + 1,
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

fn build_tree_children(
    current: &str,
    depth: usize,
    reverse: bool,
    max_depth: Option<usize>,
    seen: &mut HashSet<String>,
    ancestors: &mut HashSet<String>,
    edges_at: &impl Fn(&str) -> Result<Vec<Edge>, String>,
) -> Result<Vec<Value>, String> {
    let edges = edges_at(current)?;
    if max_depth == Some(0) {
        return Ok(Vec::new());
    }
    let dir_name = if reverse { "reverse" } else { "forward" };
    let mut children = Vec::with_capacity(edges.len());
    for edge in edges {
        let next = if reverse {
            Some(edge.source.as_str())
        } else {
            edge.local_target()
        };
        if let Some(n) = next
            && ancestors.contains(n)
        {
            return Err(format!("{current}: {n} への参照が循環しています"));
        }
        let already_seen = next.is_some_and(|n| !seen.insert(n.to_owned()));
        let next_depth = depth + 1;
        let sub_children = match next {
            Some(next_path)
                if !already_seen && max_depth.is_none_or(|limit| next_depth < limit) =>
            {
                ancestors.insert(next_path.to_owned());
                let nodes = build_tree_children(
                    next_path, next_depth, reverse, max_depth, seen, ancestors, edges_at,
                )?;
                ancestors.remove(next_path);
                nodes
            }
            _ => Vec::new(),
        };
        children.push(json!({
            "direction": dir_name,
            "source": edge.source,
            "target": edge.target,
            "path": next,
            "part": edge.part,
            "kind": edge.kind.name(),
            "note": edge.note,
            "already_seen": already_seen,
            "children": sub_children,
        }));
    }
    Ok(children)
}

fn render_ai(
    start: &str,
    direction: Direction,
    graph: bool,
    passes: &[(bool, bool)],
    max_depth: Option<usize>,
    edges_at: impl Fn(&str, bool) -> Result<Vec<Edge>, String>,
) -> Result<Value, String> {
    let mut payload = json!({
        "schema_version": 1,
        "command": "trace",
        "ok": true,
        "direction": direction.name(),
        "format": if graph { "graph" } else { "list" },
        "depth": max_depth,
        "root": start,
    });
    if graph {
        let mut children = Vec::new();
        for &(reverse, _) in passes {
            let mut seen = HashSet::from([start.to_owned()]);
            let mut ancestors = seen.clone();
            let pass_children = build_tree_children(
                start,
                0,
                reverse,
                max_depth,
                &mut seen,
                &mut ancestors,
                &|path| edges_at(path, reverse),
            )?;
            children.extend(pass_children);
        }
        payload["tree"] = json!({
            "path": start,
            "children": children,
        });
    } else {
        let mut edges = Vec::new();
        for &(reverse, root_has_later_siblings) in passes {
            let dir_name = if reverse { "reverse" } else { "forward" };
            walk(
                start,
                WalkOptions {
                    reverse,
                    max_depth,
                    root_has_later_siblings,
                },
                |path| edges_at(path, reverse),
                |step| {
                    edges.push(json!({
                        "direction": dir_name,
                        "depth": step.depth,
                        "source": step.edge.source,
                        "target": step.edge.target,
                        "part": step.edge.part,
                        "kind": step.edge.kind.name(),
                        "note": step.edge.note,
                    }));
                },
            )?;
        }
        payload["edges"] = Value::Array(edges);
    }
    Ok(payload)
}

fn context_row(output: &mut String, fields: [&str; 7]) {
    output.push_str(&fields.map(escape).join("\t"));
    output.push('\n');
}

struct ContextData<'a> {
    index: Index<'a>,
    paths: BTreeSet<String>,
    changes: BTreeSet<(String, usize)>,
}

fn collect_context<'a>(
    root: &Path,
    start: &str,
    adrs: &'a [String],
) -> Result<ContextData<'a>, String> {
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
    for path in &paths {
        for edge in &index.documents[path.as_str()].edges {
            if edge.local_target().is_none() {
                changes.insert((edge.source.clone(), edge.index));
            }
        }
    }
    Ok(ContextData {
        index,
        paths,
        changes,
    })
}

fn context(root: &Path, start: &str, adrs: &[String]) -> Result<String, String> {
    let data = collect_context(root, start, adrs)?;
    let mut output = String::new();
    context_row(
        &mut output,
        [
            "root",
            start,
            data.index.documents[start].state,
            "",
            "",
            "",
            "",
        ],
    );
    for path in &data.paths {
        if path != start {
            let document = &data.index.documents[path.as_str()];
            context_row(&mut output, ["adr", path, document.state, "", "", "", ""]);
        }
    }
    for (source, position) in data.changes {
        let edge = &data.index.documents[source.as_str()].edges[position];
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

fn context_ai(root: &Path, start: &str, adrs: &[String]) -> Result<Value, String> {
    let data = collect_context(root, start, adrs)?;
    let adrs_json: Vec<Value> = data
        .paths
        .iter()
        .filter(|path| path.as_str() != start)
        .map(|path| {
            let doc = &data.index.documents[path.as_str()];
            json!({
                "path": path,
                "status": doc.state,
                "depends": doc.depends,
            })
        })
        .collect();
    let edges_json: Vec<Value> = data
        .changes
        .iter()
        .map(|(source, position)| {
            let edge = &data.index.documents[source.as_str()].edges[*position];
            json!({
                "source": source,
                "target": edge.target,
                "part": edge.part,
                "kind": edge.kind.name(),
                "note": edge.note,
            })
        })
        .collect();
    let root_doc = &data.index.documents[start];
    Ok(json!({
        "schema_version": 1,
        "command": "context",
        "ok": true,
        "root": {
            "path": start,
            "status": root_doc.state,
            "depends": root_doc.depends,
        },
        "adrs": adrs_json,
        "edges": edges_json,
    }))
}

enum Rendered {
    Text(String),
    Json(Value),
}

pub(crate) fn resolve_adr_path(root: &Path, path: &str, adrs: &[String]) -> Result<String, String> {
    if std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(format!("{path}: シンボリックリンクをたどれません"));
    }
    let absolute = Path::new(path).canonicalize();
    let relative = absolute
        .as_ref()
        .ok()
        .and_then(|path| path.strip_prefix(root).ok());
    let Some(relative) = relative.and_then(|path| path.to_str()) else {
        return Err(format!("{path}: ADRのパスを解決できませんでした"));
    };
    if !adrs.iter().any(|adr| adr == relative) {
        return Err(format!("{path}: ADRの一覧にありません"));
    }
    Ok(relative.to_owned())
}

fn run_from_adr(
    command: &str,
    path: &str,
    ai: bool,
    produce: impl FnOnce(&Path, &str, &[String]) -> Result<Rendered, String>,
) -> ExitCode {
    let fail = |message: String| -> ExitCode {
        if ai {
            ai::error(command, &message)
        } else {
            eprintln!("{command}: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, adrs)) = crate::adr_files() else {
        return fail("ADRを列挙できませんでした".to_owned());
    };
    let relative = match resolve_adr_path(&root, path, &adrs) {
        Ok(relative) => relative,
        Err(error) => return fail(error),
    };
    match produce(&root, &relative, &adrs) {
        Ok(Rendered::Text(output)) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Ok(Rendered::Json(value)) => ai::respond(value, ExitCode::SUCCESS),
        Err(error) => fail(error),
    }
}

/// 作業ツリーにあるADRの修正関係を表示する。
pub fn run(
    path: &str,
    graph: bool,
    direction: Direction,
    max_depth: Option<usize>,
    ai: bool,
) -> ExitCode {
    run_from_adr("trace", path, ai, |root, start, adrs| {
        if direction == Direction::Forward {
            let edges_at = |p: &str, _: bool| read_document(root, p, adrs).map(|doc| doc.edges);
            return if ai {
                render_ai(
                    start,
                    direction,
                    graph,
                    &[(false, false)],
                    max_depth,
                    edges_at,
                )
                .map(Rendered::Json)
            } else {
                render(start, graph, &[(false, false)], max_depth, edges_at).map(Rendered::Text)
            };
        }
        let index = index(root, adrs)?;
        let passes: Vec<(bool, bool)> = if direction == Direction::Both {
            let has_forward = !index.edges_at(start, false).is_empty();
            vec![(true, has_forward), (false, false)]
        } else {
            vec![(true, false)]
        };
        let edges_at = |p: &str, reverse: bool| Ok(index.edges_at(p, reverse));
        if ai {
            render_ai(start, direction, graph, &passes, max_depth, edges_at).map(Rendered::Json)
        } else {
            render(start, graph, &passes, max_depth, edges_at).map(Rendered::Text)
        }
    })
}

/// 起点と前後の修正関係を7列のTSV（または `--ai` で JSON）で表示する。
pub fn run_context(path: &str, ai: bool) -> ExitCode {
    run_from_adr("context", path, ai, |root, start, adrs| {
        if ai {
            context_ai(root, start, adrs).map(Rendered::Json)
        } else {
            context(root, start, adrs).map(Rendered::Text)
        }
    })
}

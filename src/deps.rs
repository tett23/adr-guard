//! ステータス行の `depends` から依存関係をたどり、依存順や依存グラフを表示する（ADR 0038）。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::status::{self, Status, Target};
use crate::trace::{self, Direction};
use crate::{adr_files, ai, print_lines, scoped_directory};

/// `deps` の出力形式。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    List,
    Graph,
    Order,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Graph => "graph",
            Self::Order => "order",
        }
    }
}

/// `deps` のオプション。
pub struct Options<'a> {
    pub path: Option<&'a str>,
    pub direction: Direction,
    pub format: Format,
    pub depth: Option<usize>,
    pub unimplemented: bool,
    pub scope: Option<&'a str>,
}

struct Doc {
    status: Status,
    depends: Vec<String>,
}

fn local_target(target: &str) -> Option<&str> {
    match Target::of(target) {
        Target::Path(path) => Some(path),
        Target::Url(_) => None,
    }
}

fn read_doc(root: &Path, path: &str, adrs: &[String]) -> Result<Doc, String> {
    let file = trace::checked_file(root, path)?;
    let content = std::fs::read_to_string(file)
        .map_err(|error| format!("{path}: 読み込みに失敗しました: {error}"))?;
    let Some(line) = status::status(&content) else {
        return Err(format!("{path}: ステータスの行がちょうど1つ必要です"));
    };
    if status::is_reserved(line.raw) {
        status::parse_canonical_line(&format!("Status: {}", line.raw))
            .map_err(|error| format!("{path}: {error}"))?;
    }
    for target in &line.depends {
        if let Some(next) = local_target(target)
            && !adrs.iter().any(|adr| adr == next)
        {
            return Err(format!("{path}: 依存先 {next} がありません"));
        }
    }
    Ok(Doc {
        status: line.status,
        depends: line.depends,
    })
}

fn is_unblocked(status: &Status) -> bool {
    matches!(
        status,
        Status::Accepted | Status::Superseded(_) | Status::Deprecated
    )
}

fn is_unimplemented(status: &Status) -> bool {
    matches!(
        status,
        Status::AcceptedNotImplemented | Status::SupersededPending(_)
    )
}

struct Store<'a> {
    root: &'a Path,
    adrs: &'a [String],
    docs: HashMap<String, Doc>,
    incoming: Option<HashMap<String, Vec<String>>>,
}

impl<'a> Store<'a> {
    fn new(root: &'a Path, adrs: &'a [String]) -> Self {
        Self {
            root,
            adrs,
            docs: HashMap::new(),
            incoming: None,
        }
    }

    fn ensure(&mut self, path: &str) -> Result<(), String> {
        if !self.docs.contains_key(path) {
            let doc = read_doc(self.root, path, self.adrs)?;
            self.docs.insert(path.to_owned(), doc);
        }
        Ok(())
    }

    fn build_incoming(&mut self) -> Result<(), String> {
        if self.incoming.is_some() {
            return Ok(());
        }
        let mut incoming: HashMap<String, Vec<String>> = HashMap::new();
        for path in self.adrs {
            self.ensure(path)?;
            for dep in &self.docs[path].depends {
                if let Some(target) = local_target(dep) {
                    incoming
                        .entry(target.to_owned())
                        .or_default()
                        .push(path.clone());
                }
            }
        }
        self.incoming = Some(incoming);
        Ok(())
    }

    fn edges_at(&mut self, path: &str, reverse: bool) -> Result<Vec<(String, String)>, String> {
        if reverse {
            self.build_incoming()?;
            return Ok(self
                .incoming
                .as_ref()
                .expect("built incoming")
                .get(path)
                .into_iter()
                .flatten()
                .map(|source| (source.clone(), path.to_owned()))
                .collect());
        }
        self.ensure(path)?;
        Ok(self.docs[path]
            .depends
            .iter()
            .map(|target| (path.to_owned(), target.clone()))
            .collect())
    }

    /// `path` から順方向にたどれるすべてのローカル依存先を調べ、`ready` と `blocked_by` を返す。
    fn readiness(&mut self, path: &str) -> Result<(bool, Vec<String>), String> {
        let mut visited = BTreeSet::from([path.to_owned()]);
        let mut blocked = BTreeSet::new();
        let mut stack = vec![path.to_owned()];
        while let Some(current) = stack.pop() {
            self.ensure(&current)?;
            let depends = self.docs[&current].depends.clone();
            for dep in depends {
                if let Some(target) = local_target(&dep) {
                    if !visited.insert(target.to_owned()) {
                        continue;
                    }
                    self.ensure(target)?;
                    if !is_unblocked(&self.docs[target].status) {
                        blocked.insert(target.to_owned());
                    }
                    stack.push(target.to_owned());
                }
            }
        }
        let blocked_by: Vec<String> = blocked.into_iter().collect();
        let ready = blocked_by.is_empty();
        Ok((ready, blocked_by))
    }

    fn order_items(&mut self, ordered: Vec<String>) -> Result<Vec<Value>, String> {
        let mut items = Vec::with_capacity(ordered.len());
        for path in ordered {
            let (ready, blocked_by) = self.readiness(&path)?;
            let doc = &self.docs[&path];
            items.push(json!({
                "path": path,
                "status": doc.status.name(),
                "depends": doc.depends,
                "ready": ready,
                "blocked_by": blocked_by,
            }));
        }
        Ok(items)
    }
}

struct Frame {
    path: String,
    edges: Vec<(String, String)>,
    next: usize,
    later_siblings: Vec<bool>,
    depth: usize,
}

struct Step<'a> {
    source: &'a str,
    target: &'a str,
    local: Option<&'a str>,
    later_siblings: &'a [bool],
    last: bool,
    already_seen: bool,
    depth: usize,
}

fn walk(
    store: &mut Store<'_>,
    start: &str,
    reverse: bool,
    max_depth: Option<usize>,
    root_has_later_siblings: bool,
    mut visit: impl FnMut(Step<'_>),
) -> Result<(), String> {
    let mut seen = HashSet::from([start.to_owned()]);
    let mut ancestors = seen.clone();
    let start_edges = store.edges_at(start, reverse)?;
    let mut stack = if max_depth == Some(0) {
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
        let (source, target) = &frame.edges[frame.next];
        let last =
            frame.next + 1 == frame.edges.len() && !(frame.depth == 0 && root_has_later_siblings);
        frame.next += 1;
        let next_local = if reverse {
            Some(source.as_str())
        } else {
            local_target(target)
        };
        if let Some(next) = next_local.filter(|next| ancestors.contains(*next)) {
            return Err(format!("{}: {next} への依存が循環しています", frame.path));
        }
        let next_owned = next_local.map(str::to_owned);
        let already_seen = next_owned
            .as_ref()
            .is_some_and(|next| !seen.insert(next.clone()));
        visit(Step {
            source,
            target,
            local: next_local,
            later_siblings: &frame.later_siblings,
            last,
            already_seen,
            depth: frame.depth + 1,
        });
        let next_depth = frame.depth + 1;
        if let Some(next_path) =
            next_owned.filter(|_| !already_seen && max_depth.is_none_or(|limit| next_depth < limit))
        {
            let mut later_siblings = frame.later_siblings.clone();
            later_siblings.push(!last);
            ancestors.insert(next_path.clone());
            stack.push(Frame {
                edges: store.edges_at(&next_path, reverse)?,
                path: next_path,
                next: 0,
                later_siblings,
                depth: next_depth,
            });
        }
    }
    Ok(())
}

fn build_tree_children(
    store: &mut Store<'_>,
    current: &str,
    depth: usize,
    reverse: bool,
    max_depth: Option<usize>,
    seen: &mut HashSet<String>,
    ancestors: &mut HashSet<String>,
) -> Result<Vec<Value>, String> {
    let edges = store.edges_at(current, reverse)?;
    if max_depth == Some(0) {
        return Ok(Vec::new());
    }
    let dir_name = if reverse { "reverse" } else { "forward" };
    let mut children = Vec::with_capacity(edges.len());
    for (source, target) in edges {
        let next_local = if reverse {
            Some(source.as_str())
        } else {
            local_target(&target)
        };
        if let Some(next) = next_local
            && ancestors.contains(next)
        {
            return Err(format!("{current}: {next} への依存が循環しています"));
        }
        let next_owned = next_local.map(str::to_owned);
        let already_seen = next_owned
            .as_ref()
            .is_some_and(|next| !seen.insert(next.clone()));
        let next_depth = depth + 1;
        let sub_children = match next_owned.as_deref() {
            Some(next_path)
                if !already_seen && max_depth.is_none_or(|limit| next_depth < limit) =>
            {
                ancestors.insert(next_path.to_owned());
                let nodes = build_tree_children(
                    store, next_path, next_depth, reverse, max_depth, seen, ancestors,
                )?;
                ancestors.remove(next_path);
                nodes
            }
            _ => Vec::new(),
        };
        children.push(json!({
            "direction": dir_name,
            "source": source,
            "target": target,
            "path": next_owned,
            "already_seen": already_seen,
            "children": sub_children,
        }));
    }
    Ok(children)
}

/// 辞書順最小優先の Kahn 法で、依存先が先・依存元が後になる順を返す。
/// `edges` の要素 `(source, target)` は「`source` が `target` に依存する」ことを表す。
fn topo_sort(nodes: &BTreeSet<String>, edges: &BTreeSet<(String, String)>) -> Option<Vec<String>> {
    if edges.iter().any(|(source, target)| source == target) {
        return None;
    }
    let mut in_degree: HashMap<&str, usize> = nodes.iter().map(|node| (node.as_str(), 0)).collect();
    let mut dependents: HashMap<&str, Vec<&str>> = HashMap::new();
    for (source, target) in edges {
        if nodes.contains(source) && nodes.contains(target) {
            *in_degree.get_mut(source.as_str())? += 1;
            dependents
                .entry(target.as_str())
                .or_default()
                .push(source.as_str());
        }
    }
    let mut ready: BTreeSet<&str> = in_degree
        .iter()
        .filter(|&(_, degree)| *degree == 0)
        .map(|(&node, _)| node)
        .collect();
    let mut ordered = Vec::with_capacity(nodes.len());
    while let Some(node) = ready.pop_first() {
        ordered.push(node.to_owned());
        if let Some(children) = dependents.get(node) {
            for &child in children {
                let degree = in_degree.get_mut(child)?;
                *degree -= 1;
                if *degree == 0 {
                    ready.insert(child);
                }
            }
        }
    }
    (ordered.len() == nodes.len()).then_some(ordered)
}

/// 起点からたどれる全ローカルノードを検証し、到達範囲の循環を検出する。
fn validate_reachable_dag(store: &mut Store<'_>, targets: &BTreeSet<String>) -> Result<(), String> {
    fn dfs(
        store: &mut Store<'_>,
        current: &str,
        color: &mut HashMap<String, u8>,
    ) -> Result<(), String> {
        color.insert(current.to_owned(), 1);
        store.ensure(current)?;
        let depends = store.docs[current].depends.clone();
        for dep in depends {
            if let Some(next) = local_target(&dep) {
                match color.get(next) {
                    Some(1) => {
                        return Err(format!("{current}: {next} への依存が循環しています"));
                    }
                    Some(2) => {}
                    _ => {
                        store.ensure(next)?;
                        dfs(store, next, color)?;
                    }
                }
            }
        }
        color.insert(current.to_owned(), 2);
        Ok(())
    }

    let mut color = HashMap::new();
    for path in targets {
        if !color.contains_key(path) {
            dfs(store, path, &mut color)?;
        }
    }
    Ok(())
}

/// `target_set` 上の直接・間接依存辺 `(source, target)` を求める。
fn projected_edges(store: &Store<'_>, targets: &BTreeSet<String>) -> BTreeSet<(String, String)> {
    let mut edges = BTreeSet::new();
    for source in targets {
        let mut visited = HashSet::from([source.clone()]);
        let mut stack = vec![source.clone()];
        while let Some(current) = stack.pop() {
            for dep in &store.docs[&current].depends {
                if let Some(next) = local_target(dep) {
                    if !visited.insert(next.to_owned()) {
                        continue;
                    }
                    if targets.contains(next) {
                        edges.insert((source.clone(), next.to_owned()));
                    }
                    stack.push(next.to_owned());
                }
            }
        }
    }
    edges
}

enum Rendered {
    Text(String),
    Order(Vec<String>),
    Json(Value),
}

fn run_from_path(
    root: &Path,
    adrs: &[String],
    raw_path: &str,
    options: &Options<'_>,
    ai: bool,
) -> Result<Rendered, String> {
    let start = trace::resolve_adr_path(root, raw_path, adrs)?;
    let mut store = Store::new(root, adrs);
    if matches!(options.direction, Direction::Reverse | Direction::Both) {
        store.build_incoming()?;
    } else {
        store.ensure(&start)?;
    }
    let passes: Vec<(bool, bool)> = match options.direction {
        Direction::Forward => vec![(false, false)],
        Direction::Reverse => vec![(true, false)],
        Direction::Both => {
            let has_forward = !store.docs[&start].depends.is_empty();
            vec![(true, has_forward), (false, false)]
        }
    };

    let mut meta = json!({
        "mode": options.format.name(),
        "direction": options.direction.name(),
        "depth": options.depth,
        "root": start,
        "unimplemented": false,
        "scope": null,
    });

    match options.format {
        Format::List => {
            if ai {
                let mut edges = Vec::new();
                for &(reverse, root_has_later_siblings) in &passes {
                    let dir_name = if reverse { "reverse" } else { "forward" };
                    walk(
                        &mut store,
                        &start,
                        reverse,
                        options.depth,
                        root_has_later_siblings,
                        |step| {
                            edges.push(json!({
                                "direction": dir_name,
                                "depth": step.depth,
                                "source": step.source,
                                "target": step.target,
                            }));
                        },
                    )?;
                }
                meta["edges"] = Value::Array(edges);
                Ok(Rendered::Json(meta))
            } else {
                let mut output = format!("root\t\t{}\n", trace::escape(&start));
                for &(reverse, root_has_later_siblings) in &passes {
                    walk(
                        &mut store,
                        &start,
                        reverse,
                        options.depth,
                        root_has_later_siblings,
                        |step| {
                            output.push_str(&format!(
                                "edge\t{}\t{}\n",
                                trace::escape(step.source),
                                trace::escape(step.target),
                            ));
                        },
                    )?;
                }
                Ok(Rendered::Text(output))
            }
        }
        Format::Graph => {
            if ai {
                let mut children = Vec::new();
                for &(reverse, _) in &passes {
                    let mut seen = HashSet::from([start.clone()]);
                    let mut ancestors = seen.clone();
                    let pass_children = build_tree_children(
                        &mut store,
                        &start,
                        0,
                        reverse,
                        options.depth,
                        &mut seen,
                        &mut ancestors,
                    )?;
                    children.extend(pass_children);
                }
                meta["tree"] = json!({
                    "path": start,
                    "children": children,
                });
                Ok(Rendered::Json(meta))
            } else {
                let mut output = format!("{}\n", trace::escape(&start));
                for &(reverse, root_has_later_siblings) in &passes {
                    walk(
                        &mut store,
                        &start,
                        reverse,
                        options.depth,
                        root_has_later_siblings,
                        |step| {
                            for later in step.later_siblings {
                                output.push_str(if *later { "│   " } else { "    " });
                            }
                            output.push_str(if step.last {
                                "└── "
                            } else {
                                "├── "
                            });
                            if reverse {
                                output.push_str("<- ");
                                output.push_str(&trace::escape(step.source));
                            } else {
                                output.push_str("-> ");
                                output.push_str(&trace::escape(step.target));
                            }
                            if step.already_seen {
                                output.push_str(" [表示済み]");
                            }
                            output.push('\n');
                        },
                    )?;
                }
                Ok(Rendered::Text(output))
            }
        }
        Format::Order => {
            let mut nodes = BTreeSet::from([start.clone()]);
            let mut edges = BTreeSet::new();
            for &(reverse, root_has_later_siblings) in &passes {
                walk(
                    &mut store,
                    &start,
                    reverse,
                    options.depth,
                    root_has_later_siblings,
                    |step| {
                        if let Some(next) = step.local {
                            nodes.insert(next.to_owned());
                            edges.insert((step.source.to_owned(), step.target.to_owned()));
                        }
                    },
                )?;
            }
            let ordered = topo_sort(&nodes, &edges)
                .ok_or_else(|| format!("{start}: 依存関係が循環しています"))?;
            if ai {
                meta["items"] = Value::Array(store.order_items(ordered)?);
                Ok(Rendered::Json(meta))
            } else {
                Ok(Rendered::Order(ordered))
            }
        }
    }
}

fn run_all(
    root: &Path,
    adrs: &[String],
    options: &Options<'_>,
    ai: bool,
) -> Result<Rendered, String> {
    let scope_dir = options
        .scope
        .map(|path| scoped_directory(root, path).map_err(|error| format!("{path}: {error}")))
        .transpose()?;
    let scope_str = scope_dir.as_ref().map(|dir| {
        if dir.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            dir.to_string_lossy().into_owned()
        }
    });
    let mut store = Store::new(root, adrs);
    let mut targets = BTreeSet::new();
    for path in adrs {
        if scope_dir
            .as_ref()
            .is_some_and(|dir| !Path::new(path).starts_with(dir))
        {
            continue;
        }
        store.ensure(path)?;
        if !options.unimplemented || is_unimplemented(&store.docs[path].status) {
            targets.insert(path.clone());
        }
    }
    validate_reachable_dag(&mut store, &targets)?;

    let mut meta = json!({
        "mode": options.format.name(),
        "direction": "forward",
        "depth": null,
        "root": null,
        "unimplemented": options.unimplemented,
        "scope": scope_str,
    });

    match options.format {
        Format::List => {
            if ai {
                let mut edges = Vec::new();
                for source in &targets {
                    for target in &store.docs[source].depends {
                        edges.push(json!({
                            "direction": "forward",
                            "depth": 1,
                            "source": source,
                            "target": target,
                        }));
                    }
                }
                meta["edges"] = Value::Array(edges);
                Ok(Rendered::Json(meta))
            } else {
                let mut output = String::new();
                for source in &targets {
                    for target in &store.docs[source].depends {
                        output.push_str(&format!(
                            "edge\t{}\t{}\n",
                            trace::escape(source),
                            trace::escape(target),
                        ));
                    }
                }
                Ok(Rendered::Text(output))
            }
        }
        Format::Order => {
            let edges = projected_edges(&store, &targets);
            let ordered =
                topo_sort(&targets, &edges).ok_or_else(|| "依存関係が循環しています".to_owned())?;
            if ai {
                meta["items"] = Value::Array(store.order_items(ordered)?);
                Ok(Rendered::Json(meta))
            } else {
                Ok(Rendered::Order(ordered))
            }
        }
        Format::Graph => unreachable!("validated by parse_deps_args"),
    }
}

/// 依存関係をたどって一覧・グラフ・依存順を表示する。
pub fn run(options: &Options<'_>, ai: bool) -> ExitCode {
    let fail = |message: String| -> ExitCode {
        if ai {
            ai::error("deps", &message)
        } else {
            eprintln!("deps: {message}");
            ExitCode::FAILURE
        }
    };
    let Some((root, adrs)) = adr_files() else {
        return fail("ADRを列挙できませんでした".to_owned());
    };
    let result = match options.path {
        Some(path) => run_from_path(&root, &adrs, path, options, ai),
        None => run_all(&root, &adrs, options, ai),
    };
    match result {
        Ok(Rendered::Text(output)) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Ok(Rendered::Order(lines)) => print_lines(lines.into_iter()),
        Ok(Rendered::Json(value)) => ai::ok("deps", value),
        Err(error) => fail(error),
    }
}

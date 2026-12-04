//! The parser's `File` is a tree that mirrors the source: groups nest tasks,
//! tasks hold `needs` as raw `Ref` text. To run tasks in order we need a graph,
//! and a graph wants to point tasks at each other. The borrow checker will not
//! let us hold `&Task` references into a collection we are still building and
//! walking, so we use the standard Rust answer: the index/ID pattern.
//!
//! Every task goes into one flat `Vec<TaskNode>`. Each gets a `TaskId`, which is
//! just its position in that vec. A dependency is stored as a `TaskId`, never as
//! a `&TaskNode`: an id is `Copy`, borrows nothing, and is dereferenced only at
//! the moment we need the node (`&nodes[id.0]`).

use std::collections::{HashMap, HashSet, VecDeque};

use crate::ast::{File, Group, Ref, Task};
use crate::command::{Command};
use crate::token::Span;

/// A task's identity: its index into the table's `nodes`. `Copy` and cheap, so
/// edges can be `Vec<TaskId>` with no borrow of the collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaskId(pub usize);

/// One task, flattened out of the tree. `needs` are still the raw `Ref`s from
/// the parser; Part 2 turns them into `TaskId` edges.
// #[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNode<'a> {
    /// Full name: `build.compile` for a task `compile` in group `build`, or just
    /// `test` for a top-level task.
    pub name: String,
    pub run: Command<'a>,
    pub needs: Vec<Ref<'a>>,
}

/// Every task in one flat vec, plus a full-name lookup. `nodes[id.0]` is the
/// node for `id`; `index[name]` is the id for a full name.
// #[derive(Debug, Clone)]
pub struct TaskTable<'a> {
    nodes: Vec<TaskNode<'a>>,
    index: HashMap<String, TaskId>,
}

impl<'a> TaskTable<'a> {
    /// The id of the task with this full name, if the table has one.
    pub fn get(&self, name: &str) -> Option<TaskId> {
        self.index.get(name).copied()
    }

    /// The node behind an id. Panics if the id did not come from this table.
    pub fn node(&self, id: TaskId) -> &TaskNode<'a> {
        &self.nodes[id.0]
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn add(&mut self, name: &str, task: Task<'a>) -> Result<(), GraphError> {
        let name = String::from(name);
        let run = task.run;
        let needs = task.needs;

        if self.index.contains_key(&name) {
            return Err(GraphError::DuplicateTask { name })
        }

        self.index.insert(name.clone(), TaskId(self.nodes.len()));
        self.nodes.push(TaskNode { name, run, needs });
        Ok(())
    }
}

/// What can go wrong building or resolving the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    /// Two tasks resolved to the same full name.
    DuplicateTask { name: String },
    /// A `needs` ref pointed at a task that does not exist. Carries the ref text
    /// as written and the span so a diagnostic can point at the source.
    UnknownRef { reference: String, span: Span },
}

impl GraphError {
    pub fn to_string(&self, src: &str) -> String {
        match self {
            GraphError::DuplicateTask { name } => format!("duplicate task '{name}' found"),
            GraphError::UnknownRef { span, reference } => {
                let (line, col) = crate::lexer::line_col(src, span.start);
                format!("{line}:{col}: unknown ref '{reference}'")
            }
        }
    }
}

/// The resolved dependency graph: an adjacency list over `TaskId`s.
/// `edges[id.0]` holds the ids this task depends on, in source order. Produced
/// once every `Ref` resolves; Part 3 sorts it and looks for cycles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
    pub edges: Vec<Vec<TaskId>>,
}

/// Turn each node's raw `needs` into `TaskId` edges.
///
/// Resolution rule. A ref resolves by its exact full name: a bare ref
/// (`compile`) names a top-level task, a dotted ref (`build.compile`) names a
/// task inside a group. There is no scope search and no fallback, so a bare name
/// never reaches into a group and can never silently shadow one. A ref that
/// matches nothing is a `GraphError::UnknownRef`.
///
/// Every unknown ref is collected, not just the first: resolve walks all nodes,
/// gathers the errors, and returns them together. On success it returns the
/// `Graph`; otherwise the full list of what could not be resolved.
pub fn resolve(table: &TaskTable) -> Result<Graph, Vec<GraphError>> {
    // Walk every task in the table. Resolve each `Ref` in its `needs` by its
    // exact full name (`ref.segments.join(".")`): a bare ref names a top-level
    // task, a dotted ref names a group task. A ref that matches nothing becomes a
    // `GraphError::UnknownRef` carrying the ref text and its span. Collect every
    // unknown ref; return the `Graph` if there were none, else the full list.
    let mut errors= Vec::<GraphError>::new();
    let mut graph = Graph { edges: Vec::new() };
    for task in table.nodes.iter() {

        let mut local_graph: Vec<TaskId> = Vec::new();
        for needs in task.needs.iter() {
            let t = needs.emit();
            if let Some(task_id) = table.index.get(&t) {
                local_graph.push(*task_id);
            } else {
                errors.push(GraphError::UnknownRef { reference: t, span: needs.span });
            }
        }

        graph.edges.push(local_graph);
    }

    if !errors.is_empty() {
        return Err(errors)
    }

    Ok(graph)
}

/// A run order for the graph: every task listed after all of its dependencies.
///
/// This is Kahn's algorithm. `edges[id]` is a task's dependencies, so the number
/// of dependencies a task is still waiting on is its *in-degree*. Start from the
/// tasks that depend on nothing (in-degree 0), emit one, and for every task that
/// depended on it, drop that task's in-degree by one; when a task reaches zero it
/// is ready. When several are ready at once, the lowest `TaskId` (source order)
/// goes first, so the output is deterministic.
///
/// If a task never reaches in-degree 0 it is caught in a cycle (or behind one):
/// nothing can run first. In that case return `Err` with one actual cycle, as an
/// ordered list of `TaskId`s (a helper that walks the stuck tasks until it
/// revisits one is the natural way to recover it).
pub fn topo_order(graph: &Graph) -> Result<Vec<TaskId>, Vec<TaskId>> {
    // In-degree: how many dependencies each task is still waiting on.
    let mut in_degree: Vec<usize> = graph.edges.iter().map(|deps| deps.len()).collect();

    // Reverse adjacency: dependents[dep] is every task that depends on `dep`.
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); graph.edges.len()];
    for (id, deps) in graph.edges.iter().enumerate() {
        for dep in deps {
            dependents[dep.0].push(id);
        }
    }

    // Start from every task that depends on nothing.
    let mut queue: VecDeque<usize> = (0..graph.edges.len())
        .filter(|&id| in_degree[id] == 0)
        .collect();

    let mut order: Vec<TaskId> = Vec::with_capacity(graph.edges.len());
    while let Some(id) = queue.pop_front() {
        order.push(TaskId(id));
        for &dependent in &dependents[id] {
            in_degree[dependent] -= 1;
            if in_degree[dependent] == 0 {
                queue.push_back(dependent);
            }
        }
    }

    if order.len() == graph.edges.len() {
        Ok(order)
    } else {
        // Whatever still has an in-degree is caught in or behind a cycle.
        let stuck: Vec<usize> = (0..graph.edges.len())
            .filter(|&id| in_degree[id] > 0)
            .collect();
        Err(find_cycle(graph, &stuck))
    }
}

fn find_cycle(graph: &Graph, stuck: &[usize]) -> Vec<TaskId> {
    let stuck_set: HashSet<usize> = stuck.iter().copied().collect();
    let mut node = *stuck.iter().min().expect("a cycle has at least one task");

    let mut path: Vec<usize> = Vec::new();
    let mut on_path: HashSet<usize> = HashSet::new();

    loop {
        if on_path.contains(&node) {
            let start = path.iter().position(|&i| i == node).expect("node is on path");
            return path[start..].iter().map(|&i| TaskId(i)).collect();
        }
        on_path.insert(node);       // drop a breadcrumb
        path.push(node);            // remember the route
        node = graph.edges[node]    // walk through the first stuck door
            .iter()
            .map(|dep| dep.0)
            .find(|dep| stuck_set.contains(dep))
            .expect("a stuck task has a stuck dependency");
    }
}

/// Flatten `file` into a `TaskTable`.
///
/// Walk the items in source order. A top-level task's full name is its own name;
/// a task inside a group is `group.task`. Assign each task the next `TaskId`
/// (its position), store the node, and record `full_name -> id` in the index.
/// If a full name is already in the index, return `GraphError::DuplicateTask`.
pub fn build_table<'a>(file: File<'a>) -> Result<TaskTable<'a>, GraphError> {
    let mut task_table: TaskTable = TaskTable { nodes: Vec::new(), index: HashMap::new() };
    for item in file.items {
        match item {
            crate::ast::Item::Group(group) => add_group(group, &mut task_table)?,
            crate::ast::Item::Task(task) => task_table.add(task.name.0, task)?,
        }
    }

    Ok(task_table)
}

fn add_group<'a>(group: Group<'a>, task_table: &mut TaskTable<'a>) -> Result<(), GraphError> {
    for task in group.items {
        let name = format!("{}.{}", group.name.0, task.name.0);
        task_table.add(name.as_str(), task)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Ref;
    use crate::command::TaskCommand;
    use crate::lexer::lex;
    use crate::parser::parse;

    /// Lex, parse, and build the table, panicking on any failure. The returned
    /// `TaskTable<'_>` borrows from `src`, not from the local token vec, exactly
    /// like the parser's `File`.
    fn table(src: &str) -> TaskTable<'_> {
        let tokens = lex(src).expect("source should lex");
        let file = parse(&tokens).expect("source should parse");
        build_table(file).expect("source should build a table")
    }

    #[test]
    fn builds_a_single_top_level_task() {
        let t = table(r#"task clean { run "rm -rf dist" }"#);
        assert_eq!(t.len(), 1);

        let id = t.get("clean").expect("clean should exist");
        assert_eq!(id, TaskId(0));

        let node = t.node(id);
        assert_eq!(node.name, "clean");
        let invocation = node.run.invocation();
        assert_eq!(invocation.program, "sh");
        assert_eq!(invocation.args, ["-c", "rm -rf dist"]);
        assert!(node.needs.is_empty());
    }

    #[test]
    fn qualifies_task_names_by_group() {
        let t = table(r#"group build { task clean { run "rm -rf dist" } }"#);
        assert_eq!(t.len(), 1);

        // A grouped task is addressable only by its full name.
        assert!(t.get("clean").is_none());
        let id = t.get("build.clean").expect("build.clean should exist");
        assert_eq!(t.node(id).name, "build.clean");
    }

    #[test]
    fn assigns_ids_in_source_order() {
        let src = r#"
            group build {
              task clean   { run "rm -rf dist" }
              task compile { needs build.clean run "tsc -p ." }
            }
            task test { needs build.compile run "npm test" }
        "#;
        let t = table(src);
        assert_eq!(t.len(), 3);
        assert_eq!(t.get("build.clean"), Some(TaskId(0)));
        assert_eq!(t.get("build.compile"), Some(TaskId(1)));
        assert_eq!(t.get("test"), Some(TaskId(2)));

        // The needs are carried through unresolved, ready for Part 2.
        assert_eq!(
            t.node(TaskId(2)).needs,
            vec![Ref {
                segments: vec!["build", "compile"],
                span: Span { start: 0, end: 1 },
            }]
        );
    }

    #[test]
    fn allows_the_same_bare_name_in_different_scopes() {
        // `build.compile` and a top-level `compile` are distinct full names, so
        // both are allowed. Only the final name has to be unique.
        let t = table(r#"group build { task compile { run "a" } } task compile { run "b" }"#);
        assert_eq!(t.len(), 2);
        assert!(t.get("build.compile").is_some());
        assert!(t.get("compile").is_some());
    }

    #[test]
    fn rejects_duplicate_full_names() {
        let tokens = lex(r#"task a { run "x" } task a { run "y" }"#).expect("should lex");
        let file = parse(&tokens).expect("should parse");
        let err = build_table(file).err().expect("duplicate names should fail");
        assert_eq!(
            err,
            GraphError::DuplicateTask {
                name: "a".to_string(),
            }
        );
    }

    // --- Part 2: resolving refs into edges ---

    #[test]
    fn resolves_a_dotted_ref() {
        let t = table(
            r#"
            group build { task compile { run "tsc" } }
            task test { needs build.compile run "jest" }
        "#,
        );
        let g = resolve(&t).expect("refs should resolve");

        let test_id = t.get("test").expect("test exists");
        let compile_id = t.get("build.compile").expect("build.compile exists");
        assert_eq!(g.edges[test_id.0], vec![compile_id]);
    }

    #[test]
    fn resolves_a_sibling_by_its_full_name() {
        // A task depends on a sibling in the same group by its full dotted name.
        // A bare `clean` would mean a top-level task, so siblings stay explicit.
        let t = table(
            r#"
            group build {
              task clean   { run "rm -rf dist" }
              task compile { needs build.clean run "tsc" }
            }
        "#,
        );
        let g = resolve(&t).expect("refs should resolve");

        let compile_id = t.get("build.compile").expect("build.compile exists");
        let clean_id = t.get("build.clean").expect("build.clean exists");
        assert_eq!(g.edges[compile_id.0], vec![clean_id]);
    }

    #[test]
    fn resolves_a_bare_ref_to_a_top_level_task() {
        let t = table(
            r#"
            task setup { run "npm install" }
            group build { task compile { needs setup run "tsc" } }
        "#,
        );
        let g = resolve(&t).expect("refs should resolve");

        let compile_id = t.get("build.compile").expect("build.compile exists");
        let setup_id = t.get("setup").expect("setup exists");
        assert_eq!(g.edges[compile_id.0], vec![setup_id]);
    }

    #[test]
    fn bare_ref_means_top_level_even_with_a_same_named_group_task() {
        // A top-level `compile` and a `build.compile` both exist. A bare `compile`
        // always means the top-level one; the grouped one is reached only by its
        // full name. No silent shadowing, and both spellings resolve distinctly.
        let t = table(
            r#"
            task compile { run "top-level" }
            group build {
              task compile { run "grouped" }
              task bundle  { needs compile build.compile run "webpack" }
            }
        "#,
        );
        let g = resolve(&t).expect("refs should resolve");

        let bundle_id = t.get("build.bundle").expect("build.bundle exists");
        let top_level = t.get("compile").expect("top-level compile exists");
        let grouped = t.get("build.compile").expect("build.compile exists");
        // bare `compile` -> top-level; dotted `build.compile` -> grouped.
        assert_eq!(g.edges[bundle_id.0], vec![top_level, grouped]);
    }

    #[test]
    fn reports_an_unknown_ref_with_its_span() {
        let src = r#"task test { needs nope run "jest" }"#;
        let errs = resolve(&table(src)).expect_err("unknown ref should fail");

        assert_eq!(errs.len(), 1);
        match &errs[0] {
            GraphError::UnknownRef { reference, span } => {
                assert_eq!(reference, "nope");
                // `nope` sits at bytes 18..22 in `src`.
                let start = src.find("nope").expect("nope is in the source");
                assert_eq!(*span, Span::new(start, start + "nope".len()));
            }
            other => panic!("expected UnknownRef, got {other:?}"),
        }
    }

    #[test]
    fn collects_every_unknown_ref() {
        let t = table(
            r#"
            task a { needs x y run "a" }
            task b { needs z run "b" }
        "#,
        );
        let errs = resolve(&t).expect_err("unknown refs should fail");

        let names: Vec<&str> = errs
            .iter()
            .map(|err| match err {
                GraphError::UnknownRef { reference, .. } => reference.as_str(),
                other => panic!("expected UnknownRef, got {other:?}"),
            })
            .collect();
        assert_eq!(names, vec!["x", "y", "z"]);
    }

    // --- Part 3: topological sort and cycle detection ---

    /// Lex, parse, build, and resolve `src` into a `Graph`, panicking on failure.
    fn graph(src: &str) -> (TaskTable<'_>, Graph) {
        let tokens = lex(src).expect("source should lex");
        let file = parse(&tokens).expect("source should parse");
        let table = build_table(file).expect("source should build a table");
        let g = resolve(&table).expect("refs should resolve");
        (table, g)
    }

    #[test]
    fn orders_dependencies_before_their_dependents() {
        let (t, g) = graph(
            r#"
            group build {
              task clean   { run "rm -rf dist" }
              task compile { needs build.clean run "tsc" }
            }
            task test { needs build.compile run "jest" }
        "#,
        );
        let order = topo_order(&g).expect("acyclic graph should order");

        // clean(0) -> compile(1) -> test(2): the only valid order.
        assert_eq!(
            order,
            vec![
                t.get("build.clean").unwrap(),
                t.get("build.compile").unwrap(),
                t.get("test").unwrap(),
            ]
        );
    }

    #[test]
    fn breaks_ties_by_source_order() {
        // `a` and `b` are both ready from the start; the lowest id goes first.
        let (t, g) = graph(
            r#"
            task a { run "a" }
            task b { run "b" }
            task c { needs a b run "c" }
        "#,
        );
        let order = topo_order(&g).expect("acyclic graph should order");

        assert_eq!(
            order,
            vec![
                t.get("a").unwrap(),
                t.get("b").unwrap(),
                t.get("c").unwrap(),
            ]
        );
    }

    #[test]
    fn detects_a_cycle_and_names_its_tasks() {
        let (t, g) = graph(
            r#"
            group build {
              task clean   { needs build.compile run "rm -rf dist" }
              task compile { needs build.clean   run "tsc" }
            }
        "#,
        );
        let mut cycle = topo_order(&g).expect_err("a cycle has no run order");

        // find_cycle's start point is an implementation detail, so compare the
        // set of tasks in the cycle, not the rotation.
        cycle.sort_by_key(|id| id.0);
        assert_eq!(
            cycle,
            vec![
                t.get("build.clean").unwrap(),
                t.get("build.compile").unwrap(),
            ]
        );
    }

    #[test]
    fn a_task_that_needs_itself_is_a_cycle() {
        let (t, g) = graph(r#"task loop { needs loop run "x" }"#);
        let cycle = topo_order(&g).expect_err("a self-dependency is a cycle");
        assert_eq!(cycle, vec![t.get("loop").unwrap()]);
    }
}

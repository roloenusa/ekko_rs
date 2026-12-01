//! `ekko run <target>` runs one task and everything it needs, in dependency
//! order. The work splits in two:
//!
//!   - `plan` is a pure walk: it validates the whole file (shared with `check`),
//!     resolves the target, and returns the task full-names in the order they
//!     should run. No side effects, so the order is unit-testable as data.
//!   - the executor (see below) walks that plan and runs each task's command.
//!
//! The order is a depth-first, post-order walk that follows each task's `needs`
//! in declaration order: a need is fully resolved before the next one, and the
//! task itself runs last. There is no dedup, so a task reached by two paths runs
//! once per path. A current-path guard stops infinite recursion; whole-file
//! cycles are already rejected by validation before the walk begins.

use std::collections::{HashSet};

use crate::check::validate;
use crate::command::{Invocation};
use crate::graph::{Graph, TaskId, TaskTable};

/// Resolve `target` and walk its dependencies into a run order of `TaskId`s.
///
/// Depth-first, post-order, following `graph.edges[id]` in declaration order.
/// `on_path` tracks the tasks on the branch currently being descended so a cycle
/// cannot loop forever; it is not a "visited" set, so a shared dependency is
/// re-emitted on each path that reaches it.
fn plan_ids(table: &TaskTable, graph: &Graph, target: &str) -> Result<Vec<TaskId>, String> {
    // Resolve `target` with `table.get` (miss -> `unknown task '<target>'`), then
    // walk `graph.edges[id.0]` in order, post-order, pushing each id after its
    // needs. Keep an `on_path: HashSet<usize>` for the branch we are descending
    // (insert on entry, remove on exit) so a diamond re-emits but a cycle is
    // caught.

    let mut plan: Vec<TaskId> = Vec::new();
    let mut on_path: HashSet<usize> = HashSet::new();

    // Seed the edges into what it needs.
    if let Some(id) = table.get(target) {
        walk(id, graph, &mut on_path, &mut plan)?;
    } else {
        return Err(format!("unknown task '{}'", target))
    }

    Ok(plan)
}

fn walk(id: TaskId, graph: &Graph, on_path: &mut HashSet<usize>, plan: &mut Vec<TaskId>) -> Result<(), String> {
    on_path.insert(id.0);               // chalk the wall
    for dep in &graph.edges[id.0] {
        if on_path.contains(&dep.0) {   // walked into our own chalk
            return Err(String::from("Found cycle"));
        }
        walk(*dep, graph, on_path, plan)?;  // go down this tunnel
    }
    on_path.remove(&id.0);              // back out: erase chalk
    plan.push(id);                      // ...and log the chamber
    Ok(())
}

/// Validate `src`, resolve `target`, and return the task full-names in run order.
pub fn plan(src: &str, target: &str) -> Result<Vec<String>, String> {
    let (table, graph) = validate(src)?;
    let ids = plan_ids(&table, &graph, target)?;
    Ok(ids.iter().map(|id| table.node(*id).name.clone()).collect())
}

/// Where a task's command actually runs. The runner is written against this
/// trait, not against `std::process`, so tests drive it with a recording fake
/// while production spawns a real shell.
pub trait CommandSink {
    /// Run one command. `Ok(())` on success; `Err(reason)` on failure, where the
    /// runner wraps `reason` into `task '<name>' failed (<reason>)`.
    fn run(&mut self, invocation: Invocation<'_>) -> Result<(), String>;
}

/// The production sink: run each command through `sh -c`, inheriting stdio.
pub struct ProcessSink;

impl CommandSink for ProcessSink {
    fn run(&mut self, invocation: Invocation<'_>) -> Result<(), String> {
        let status = std::process::Command::new(invocation.program)
        .args(invocation.args)
        .status()
        .map_err(|e| e.to_string())?;

        if status.success() {
            Ok(())
        } else {
            match status.code() {
                Some(code) => Err(format!("exit {code}")),
                None => Err("terminated by signal".to_string()),
            }
        }
    }
}

fn shell(cmd: &str) -> Result<std::process::ExitStatus, String> {
    std::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .status()
        .map_err(|e| e.to_string())
}

fn brew(cmd: &str) -> Result<std::process::ExitStatus, String> {
    let cmds = cmd.split(" ");
    std::process::Command::new("brew")
        .args(cmds)
        .status()
        .map_err(|e| e.to_string())
}

/// Validate `src`, resolve `target`, and run every task in the plan through
/// `sink`, dependencies first. The first task whose command fails aborts the run;
/// later tasks do not run.
pub fn run(src: &str, target: &str, sink: &mut impl CommandSink) -> Result<(), String> {
    let (table, graph) = validate(src)?;
    let plan = plan_ids(&table, &graph, target)?;
    for task in plan {
        let node = table.node(task);
        sink.run(node.run.invocation()).map_err(|e| format!("task '{}' failed ({})", node.name, e))?;
    };

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the commands it is handed, and optionally fails one of them, so
    /// execution order and stop-on-failure are testable without real processes.
    struct FakeSink {
        seen: Vec<(String, Vec<String>)>,
        fail_on: Option<String>,
    }

    impl CommandSink for FakeSink {
        fn run(&mut self, invocation: Invocation<'_>) -> Result<(), String> {
            let first_argument = invocation.args.get(1).copied();
            let should_fail = first_argument == self.fail_on.as_deref();
            let should_fail = should_fail && self.fail_on.is_some();
            self.seen.push((
                invocation.program.to_owned(),
                invocation.args.into_iter().map(str::to_owned).collect(),
            ));
            if should_fail {
                Err("exit 1".into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn runs_commands_in_plan_order() {
        let src = r#"
            task y { run "cmd-y" }
            task x { needs y run "cmd-x" }
            task t { needs x run "cmd-t" }
        "#;
        let mut sink = FakeSink { seen: vec![], fail_on: None };
        run(src, "t", &mut sink).unwrap();
        assert_eq!(
            sink.seen,
            vec![
                (String::from("sh"), vec![String::from("-c"), String::from("cmd-y")]),
                (String::from("sh"), vec![String::from("-c"), String::from("cmd-x")]),
                (String::from("sh"), vec![String::from("-c"), String::from("cmd-t")]),
            ]
        );
    }

    #[test]
    fn stops_on_first_failure() {
        let src = r#"
            task y { run "cmd-y" }
            task x { needs y run "cmd-x" }
            task t { needs x run "cmd-t" }
        "#;
        let mut sink = FakeSink { seen: vec![], fail_on: Some("cmd-x".into()) };
        let err = run(src, "t", &mut sink).unwrap_err();
        assert_eq!(err, "task 'x' failed (exit 1)");
        assert_eq!(
            sink.seen,
            vec![
                (String::from("sh"), vec![String::from("-c"), String::from("cmd-y")]),
                (String::from("sh"), vec![String::from("-c"), String::from("cmd-x")]),
            ]
        );
    }

    #[test]
    fn plans_needs_before_target() {
        let src = r#"
            task x { needs y run "x" }
            task y { run "y" }
            task z { run "z" }
            task t { needs x z run "t" }
        "#;
        assert_eq!(plan(src, "t").unwrap(), vec!["y", "x", "z", "t"]);
    }

    #[test]
    fn reruns_shared_dependency_every_time() {
        let src = r#"
            task y { run "y" }
            task x { needs y run "x" }
            task z { needs y run "z" }
            task t { needs x z run "t" }
        "#;
        assert_eq!(plan(src, "t").unwrap(), vec!["y", "x", "y", "z", "t"]);
    }

    #[test]
    fn unknown_target_is_an_error() {
        let src = r#"group build { task clean { run "c" } }"#;
        assert_eq!(plan(src, "build").unwrap_err(), "unknown task 'build'");
    }

    #[test]
    fn plan_rejects_a_cycle_anywhere() {
        // The cycle is in group `bad`, which `t` never touches; eager validation
        // still rejects it.
        let src = r#"
            task t { run "t" }
            group bad {
              task a { needs bad.b run "a" }
              task b { needs bad.a run "b" }
            }
        "#;
        assert!(plan(src, "t").unwrap_err().starts_with("cycle detected:"));
    }

    #[test]
    fn plan_ids_guard_catches_a_cycle_without_validate() {
        // `plan_ids` is normally only reached after `validate` has already rejected
        // cycles, so its own path-guard never fires in the other tests. Here we
        // build a cyclic graph directly (build_table + resolve both accept a cycle;
        // only topo_order rejects it) and call `plan_ids` straight, proving the
        // guard turns an infinite recursion into an error instead of a stack
        // overflow.
        use crate::check::parse_source;
        use crate::graph::{build_table, resolve};

        let src = r#"task a { needs b run "a" } task b { needs a run "b" }"#;
        let file = parse_source(src).unwrap();
        let table = build_table(file).unwrap();
        let graph = resolve(&table).unwrap();

        assert!(plan_ids(&table, &graph, "a").is_err());
    }
}

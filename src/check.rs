//! One function, `check`, ties the lexer and parser together. It takes the raw
//! source text, runs it through `lex` and `parse`, and returns either a
//! rendered view of the tree (success) or a single positioned error message
//! (failure), formatted as `line:col: message`.
//!
//! Keeping the logic here, not in `main.rs`, is deliberate: `check` is a pure
//! `&str -> Result<String, String>` function with no filesystem or argv, so it
//! is unit-testable. `main.rs` stays a thin wrapper that reads a file and calls
//! this.

use crate::ast::File;
use crate::graph::{build_table, resolve, topo_order, Graph, TaskTable};
use crate::lexer::{lex, line_col, LexError};
use crate::parser::{parse, ParseError};

/// Lex and parse `src` into a `File`, or a single `line:col: message` string.
///
/// This is the shared front end of every command: `check` renders the tree,
/// `order` builds a graph from it, but both need the same positioned lex/parse
/// errors, so the mapping lives here once.
pub(crate) fn parse_source(src: &str) -> Result<File<'_>, String> {
    let tokens = lex(src).map_err(|e| match e {
        LexError::UnexpectedChar { ch, at } => {
            let (l, c) = line_col(src, at);
            format!("{l}:{c}: unexpected character '{ch}'")
        }
        LexError::UnterminatedString { at } => {
            let (l, c) = line_col(src, at);
            format!("{l}:{c}: unterminated string")
        }
    })?;

    parse(&tokens).map_err(|e| match e {
        ParseError::UnexpectedEof => {
            let (start, end) = line_col(src, src.len());
            format!("{start}:{end}: unexpected end of input")
        }
        ParseError::UnexpectedToken { span } => {
            let (start, end) = line_col(src, span.start);
            format!("{start}:{end}: unexpected token")
        }
        ParseError::MissingRun { span } => {
            let (start, end) = line_col(src, span.start);
            format!("{start}:{end}: missing run")
        }
    })
}

/// Build the graph from an already-parsed `File` and prove it sound.
///
/// This is the eager validation shared by every command: flatten the tree into a
/// `TaskTable` (duplicate full name is an error), resolve every `needs` ref into
/// edges (unknown refs collected together), and run `topo_order` purely to reject
/// a cycle anywhere in the file. Errors collapse to one message string; a cycle is
/// reported as its loop, `cycle detected: a -> b -> a`.
pub(crate) fn validate_tree<'a>(
    src: &'a str,
    file: File<'a>,
) -> Result<(TaskTable<'a>, Graph), String> {
    let task_table: TaskTable = build_table(file).map_err(|e| e.to_string(src))?;

    let graph = resolve(&task_table).map_err(|e| {
        e.iter()
            .map(|e| e.to_string(src))
            .collect::<Vec<String>>()
            .join("\n")
    })?;

    topo_order(&graph).map_err(|mut cycle| {
        // If there is an error, cycle is guaranteed to have at least 1 entry
        cycle.push(cycle[0]);

        // Iterate over the errors and get the cycles.
        let cycle = cycle
            .iter()
            .map(|id| task_table.node(*id).name.clone())
            .collect::<Vec<String>>()
            .join(" -> ");

        format!("cycle detected: {}", cycle)
    })?;

    Ok((task_table, graph))
}

/// Parse and validate `src`, returning the validated table and graph.
pub(crate) fn validate(src: &str) -> Result<(TaskTable<'_>, Graph), String> {
    let file = parse_source(src)?;
    validate_tree(src, file)
}

/// Lex, parse, and validate `src`. On success, return a rendered view of the
/// tree. On failure, return a single `line:col: message` string.
///
/// Part 3: once `validate_tree` is written, render the outline from the `&File`
/// first, then validate (which consumes the `File`), and return the outline only
/// if validation passed.
pub fn check(src: &str) -> Result<String, String> {
    let file = parse_source(src)?;
    let render_file = render(&file);
    validate_tree(src, file)?;
    Ok(render_file)
}

/// Walk a parsed `File` into an indented outline. A task's attributes sit one
/// level under its `task` line; a task inside a group sits one level under the
/// `group` line. A `Ref`'s segments join with `.`. Lines are joined with `\n`
/// and there is no trailing newline.
fn render(file: &File) -> String {
    file.emit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_single_task() {
        let out = check(r#"task clean { run "rm -rf dist" }"#).unwrap();
        assert_eq!(out, "task clean\n  run: -c rm -rf dist");
    }

    #[test]
    fn renders_a_task_with_a_dotted_need() {
        // The dotted need must resolve now that `check` validates, so the group it
        // points at is present. The outline still shows the need as `build.compile`.
        let src = r#"group build { task compile { run "tsc" } } task test { needs build.compile run "npm test" }"#;
        let out = check(src).unwrap();
        assert_eq!(
            out,
            "group build\n  task compile\n    run: -c tsc\ntask test\n  needs: build.compile\n  run: -c npm test"
        );
    }

    #[test]
    fn renders_a_group_with_a_task() {
        let out = check(r#"group build { task clean { run "rm -rf dist" } }"#).unwrap();
        assert_eq!(out, "group build\n  task clean\n    run: -c rm -rf dist");
    }

    #[test]
    fn reports_an_unexpected_character_with_its_position() {
        // `%` cannot start any token. The lexer flags it; `check` must turn the
        // byte offset into a 1-based line:col.
        let err = check("task clean { run \"ok\" }\n%").unwrap_err();
        assert_eq!(err, "2:1: unexpected character '%'");
    }

    #[test]
    fn reports_an_unterminated_string_with_its_position() {
        // The opening quote is at offset 0. The error must be positioned like
        // every other, not a bare byte offset.
        let err = check("\"abc").unwrap_err();
        assert_eq!(err, "1:1: unterminated string");
    }

    #[test]
    fn reports_an_unexpected_token_with_its_position() {
        // `nope` lexes fine (one Ident) but is not a valid top-level item. The
        // parser rejects it; the span's start becomes the position.
        let err = check("nope").unwrap_err();
        assert_eq!(err, "1:1: unexpected token");
    }

    #[test]
    fn reports_a_parse_error_on_a_later_line() {
        let src = "task t { run \"x\" }\nnope";
        assert_eq!(check(src).unwrap_err(), "2:1: unexpected token");
    }

    #[test]
    fn reports_unexpected_end_of_input() {
        // A genuinely truncated body: the opening `{` is never closed, so the
        // parser really does run out of input. UnexpectedEof carries no span, so
        // the position is the end of the source.
        let err = check("task clean {").unwrap_err();
        assert_eq!(err, "1:13: unexpected end of input");
    }

    #[test]
    fn check_rejects_a_cycle_anywhere() {
        // ids: a=0, b=1. find_cycle starts at the lowest stuck id, so the loop is
        // deterministic: a -> b -> a.
        let src = r#"
            task a { needs b run "a" }
            task b { needs a run "b" }
        "#;
        assert_eq!(check(src).unwrap_err(), "cycle detected: a -> b -> a");
    }

    #[test]
    fn reports_missing_run_with_its_position() {
        // `task clean { }` is a complete, well-formed body that simply lacks a
        // `run`. That is not an unexpected end of input: the parser read the whole
        // task and then found the required `run` absent. The error must say so and
        // point at the closing `}` where it was proven missing.
        let err = check("task clean { }").unwrap_err();
        assert_eq!(err, "1:14: missing run");
    }
}

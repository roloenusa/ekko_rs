//! The abstract syntax tree: the typed tree the parser builds from the token
//! stream. The shape mirrors the config's nesting (a file holds items, a group
//! holds tasks, a task holds dependencies and a run), and it is designed so the
//! illegal states cannot be constructed: a task has exactly one `run`, a group
//! can only hold tasks, and an item is either a group or a task, never both.
//!
//! Every text-bearing node borrows `&'a str` from the source, so the lifetime
//! `'a` rides down from `File` to the leaves, exactly like `Token<'a>`.

use crate::token::Span;

/// A name as written in the source (a task or group identifier).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Ident<'a>(pub &'a str);

impl<'a> Ident<'a> {
    pub fn emit(&self) -> String {
        self.0.to_string()
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RunType {
    Cmd,
    Brew,
}

pub trait CmdRunner {
    fn emit(&self, depth: usize) -> String;
}

/// A task's `run` command, e.g. `"npm test"`. Borrows the unquoted string.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Run<'a>(pub RunType, pub &'a str);
impl<'a> CmdRunner for Run<'a> {
    fn emit(&self, depth: usize) -> String {
        format!("{}run: {}", pad(depth), self.1)
    }
}

impl<'a> Run<'a> {
    pub fn emit(&self, depth: usize) -> String {
        let t = match self.0 {
            RunType::Cmd => "run",
            RunType::Brew => "brew",
        };
        format!("{}{t}: {}", pad(depth), self.1)
    }
}




pub struct Brew<'a>(pub RunType, pub &'a str);
impl<'a> CmdRunner for Brew<'a> {
    fn emit(&self, depth: usize) -> String {
        format!("{}brew: {}", pad(depth), self.1)
    }
}


/// A single task: a name, zero or more dependencies, and exactly one run.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Task<'a, T: CmdRunner> {
    pub name: Ident<'a>,
    pub needs: Vec<Ref<'a>>,
    pub run: T,
}

impl<'a, T: CmdRunner> Task<'a, T> {
    pub fn emit(&self, depth: usize) -> String {
        let mut s: Vec<String> = Vec::new();
        s.push(format!("{}task {}", pad(depth), self.name.emit()));

        if !self.needs.is_empty() {
            let needs: String = self
                .needs
                .iter()
                .map(|n| n.emit())
                .collect::<Vec<String>>()
                .join(" ");
            s.push(format!("{}needs: {}", pad(depth + 1), needs));
        }

        s.push(self.run.emit(depth + 1));
        s.join("\n")
    }
}

/// A group of tasks under a shared name. Groups do not nest (tasks only).
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Group<'a, T: CmdRunner> {
    pub name: Ident<'a>,
    pub items: Vec<Task<'a, T>>,
}

impl<'a, T: CmdRunner> Group<'a, T> {
    pub fn emit(&self, depth: usize) -> String {
        let mut s: Vec<String> = Vec::new();
        s.push(format!("{}group {}", pad(depth), self.name.emit()));
        for item in self.items.iter() {
            s.push(item.emit(depth + 1));
        }

        s.join("\n")
    }
}

/// A whole `ekko.conf`: an ordered list of top-level items.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct File<'a> {
    pub items: Vec<Item<'a>>,
}

impl<'a> File<'a> {
    pub fn emit(&self) -> String {
        let mut s: Vec<String> = Vec::new();
        for item in self.items.iter() {
            match item {
                Item::Group(group) => {
                    s.push(group.emit(0));
                }
                Item::Task(task) => {
                    s.push(task.emit(0));
                }
            }
        }
        s.join("\n")
    }
}

/// A top-level item: either a group or a task, never both.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Item<'a> {
    Group(Group<'a>),
    Task(Task<'a>),
}

/// A dependency target as a scoped path: `clean` is one segment,
/// `build.compile` is two. Resolving these names into real edges is Stage 2.
#[derive(Debug, Eq, Clone)]
pub struct Ref<'a> {
    pub segments: Vec<&'a str>,
    pub span: Span,
}

impl<'a> Ref<'a> {
    pub fn emit(&self) -> String {
        self.segments.join(".")
    }
}

/// Compare the segments. The metadata (spans) is ignored as just diagnostics.
impl<'a> PartialEq for Ref<'a> {
    fn eq(&self, other: &Self) -> bool {
        self.segments == other.segments
    }
}

fn pad(depth: usize) -> String {
    " ".repeat(depth * 2)
}

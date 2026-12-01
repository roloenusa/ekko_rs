use crate::ast::pad;

pub trait TaskCommand {
    fn invocation(&self) -> Invocation<'_>;
}

pub struct Invocation<'a> {
    pub program: &'a str,
    pub args: Vec<&'a str>,
}


impl<'a> Invocation<'a> {
    pub fn emit(&self, depth: usize) -> String {
        format!("{}run: {}", pad(depth), self.args.join(" "))
    }
}

pub struct BrewCommand<'a> {
    arguments: &'a str,
}

impl<'a> BrewCommand<'a> {
    pub fn new(arguments: &'a str) -> Self {
        Self { arguments }
    }
}

impl<'a> TaskCommand for BrewCommand<'a> {
    fn invocation(&self) -> Invocation<'_> {
        Invocation { program: "brew", args: self.arguments.split(' ').collect() }
    }
}

pub struct ShellCommand<'a> {
    script: &'a str,
}

impl<'a> ShellCommand<'a> {
    pub fn new(script: &'a str) -> Self {
        Self { script }
    }
}

impl<'a> TaskCommand for ShellCommand<'a> {
    fn invocation(&self) -> Invocation<'_> {
        Invocation { program: "sh", args: vec!["-c", self.script] }
    }
}

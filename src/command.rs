use std::collections::HashMap;

use ekko_derive::CmdParser;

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

#[derive(CmdParser)]
#[program(name="brew")]
pub struct BrewCommand<'a>
{
    #[arg]
    arguments: &'a str,
}

#[derive(CmdParser)]
#[program(name="sh", flags="-c")]
pub struct ShellCommand<'a> {
    #[arg(literal)]
    script: &'a str,
}


#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum CmdToken {
    // Keywords.
    // Run(ShellCommand<'a>),
    // Brew(BrewCommand<'a>),
    Run,
    Brew,
}

pub fn process_cmd(lex: &str) -> Option<CmdToken> {
    match lex {
        "run" => Some(CmdToken::Run),
        "brew" => Some(CmdToken::Brew),
        _ => None,
    }
}

pub type CommandFactory = for<'src> fn(&'src str) -> Box<dyn TaskCommand + 'src>;

pub fn default_commands() -> HashMap<CmdToken, CommandFactory> {
    HashMap::from([
        (CmdToken::Run, build_shell as CommandFactory),
        (CmdToken::Brew, build_brew as CommandFactory),
    ])
}

fn build_shell(script: &str) -> Box<dyn TaskCommand + '_> {
    Box::new(ShellCommand::new(script))
}

fn build_brew(arguments: &str) -> Box<dyn TaskCommand + '_> {
    Box::new(BrewCommand::new(arguments))
}

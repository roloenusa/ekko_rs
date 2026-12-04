use ekko_derive::{CmdParser, TokenParser};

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


pub enum Command<'a> {
    Run(ShellCommand<'a>),
    Brew(BrewCommand<'a>),
}

impl TaskCommand for Command<'_> {
    fn invocation(&self) -> Invocation<'_> {
        match self {
            Self::Run(command) => command.invocation(),
            Self::Brew(command) => command.invocation(),
        }
    }
}







#[derive(TokenParser)]
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum CmdToken {
    // Keywords.
    // Run(ShellCommand<'a>),
    // Brew(BrewCommand<'a>),
    #[cmd(key="run")]
    Run,
    #[cmd(key="brew")]
    Brew,
}

pub fn get_cmd_struct(cmd: CmdToken, script: &str) -> Command<'_> {
    match cmd {
        CmdToken::Run => Command::Run(ShellCommand::new(script)),
        CmdToken::Brew => Command::Brew(BrewCommand::new(script)),
    }
}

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


#[derive(TokenParser)]
pub enum Command<'a> {
    #[cmd(key="run")]
    Run(ShellCommand<'a>),
    #[cmd(key="brew")]
    Brew(BrewCommand<'a>),
}

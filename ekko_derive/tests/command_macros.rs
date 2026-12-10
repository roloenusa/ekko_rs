// CmdParser generates references to ::ekko_rs::command.
extern crate self as ekko_rs;

use ekko_derive::{CmdParser, TokenParser};

use crate::command::{Invocation, TaskCommand};

mod command {
    pub trait TaskCommand {
        fn invocation(&self) -> Invocation<'_>;
    }

    pub struct Invocation<'a> {
        pub program: &'a str,
        pub args: Vec<&'a str>,
    }
}

#[derive(CmdParser)]
#[program(name = "split-tool")]
pub struct SplitCommand<'a> {
    #[arg]
    arguments: &'a str,
}

#[derive(CmdParser)]
#[program(name = "script-tool", flags = "-c")]
pub struct LiteralCommand<'a> {
    #[arg(literal)]
    script: &'a str,
}

#[derive(TokenParser)]
pub enum Command<'a> {
    #[cmd(key = "literal")]
    Literal(LiteralCommand<'a>),
    #[cmd(key = "split")]
    Split(SplitCommand<'a>),
}

#[derive(CmdParser)]
#[program(name = "tool", flags = "--quiet", flags = "--verbose")]
struct FlaggedCommand<'a> {
    #[arg]
    arguments: &'a str,
}

#[test]
fn cmd_parser_splits_arguments_on_spaces() {
    let command = SplitCommand::new("install ripgrep");
    let invocation = command.invocation();

    assert_eq!(invocation.program, "split-tool");
    assert_eq!(invocation.args, ["install", "ripgrep"]);
}

#[test]
fn cmd_parser_keeps_the_shell_script_as_one_argument() {
    let script = "printf '%s\\n' \"hello world\" | cat";
    let command = LiteralCommand::new(script);
    let invocation = command.invocation();

    assert_eq!(invocation.program, "script-tool");
    assert_eq!(invocation.args, ["-c", script]);
}

#[test]
fn cmd_parser_prepends_flags_in_declaration_order() {
    let command = FlaggedCommand::new("install package");
    let invocation = command.invocation();

    assert_eq!(invocation.program, "tool");
    assert_eq!(
        invocation.args,
        ["--quiet", "--verbose", "install", "package"]
    );
}

#[test]
fn token_parser_matches_exact_command_keys() {
    assert_eq!(process_cmd_token("literal"), Some(CmdToken::Literal));
    assert_eq!(process_cmd_token("split"), Some(CmdToken::Split));
    assert_eq!(process_cmd_token("unknown"), None);
    assert_eq!(process_cmd_token("Literal"), None);
}

#[test]
fn token_parser_constructs_and_dispatches_each_command() {
    let literal = get_cmd_struct(CmdToken::Literal, "echo hello");
    assert!(matches!(literal, Command::Literal(_)));
    let invocation = literal.invocation();
    assert_eq!(invocation.program, "script-tool");
    assert_eq!(invocation.args, ["-c", "echo hello"]);

    let split = get_cmd_struct(CmdToken::Split, "install jq");
    assert!(matches!(split, Command::Split(_)));
    let invocation = split.invocation();
    assert_eq!(invocation.program, "split-tool");
    assert_eq!(invocation.args, ["install", "jq"]);
}

//! Turn the flat `Spanned` token stream from the lexer into the typed tree in
//! `ast.rs`. This is a hand-written recursive-descent parser: one small
//! function per grammar rule, each consuming the tokens that belong to it and
//! leaving the rest for the caller.
//!
//! The grammar, informally:
//!
//! ```text
//! file  := item*
//! item  := group | task
//! group := "group" IDENT "{" task* "}"
//! task  := "task" IDENT "{" attr* "}"
//! attr  := "needs" ref | "run" STR
//! ref   := IDENT ("." IDENT)*
//! ```
//!
//! Lifetime note: `parse<'a>(tokens: &[Spanned<'a>]) -> Result<File<'a>, _>`.
//! The returned `File` borrows `'a` from the *source text the tokens point
//! into*, not from the token slice. The `Vec<Spanned>` can be dropped and the
//! `&'a str`s inside the returned tree still point at the original source.

use std::collections::HashMap;

use crate::ast::{File, Group, Ident, Item, Ref, Task};
use crate::command::{BrewCommand, ShellCommand, TaskCommand};
use crate::token::{CmdToken, Span, Spanned, Token};

type CommandFactory = for<'src> fn(&'src str) -> Box<dyn TaskCommand + 'src>;

fn default_commands() -> HashMap<CmdToken, CommandFactory> {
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


#[derive(Debug, PartialEq, Eq, Clone)]
pub enum ParseError {
    /// A token appeared where the grammar did not allow it.
    UnexpectedToken { span: Span },
    /// A task without a run is not allowed
    MissingRun { span: Span },
    /// The stream ended while the parser still expected more input.
    UnexpectedEof,
}

struct Parser<'t, 'a> {
    tokens: &'t [Spanned<'a>],
    pos: usize,
    commands: HashMap<CmdToken, CommandFactory>
}

impl<'t, 'a> Parser<'t, 'a> {
    /// Look at the current token. If one exists, return it but don't consume it.
    fn peek(&self) -> Option<&Spanned<'a>> {
        self.tokens.get(self.pos)
    }

    /// Move the position of the pointer to the next character
    fn next(&mut self) {
        self.pos += 1;
    }

    /// Take teh current token, return it, and move the pointer forward.
    fn consume(&mut self) -> Result<(Token<'a>, Span), ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((tok, span)) => {
                self.next();
                Ok((tok, span))
            }
            None => Err(ParseError::UnexpectedEof),
        }
    }

    /// Take the current token and compare it to what we want.
    /// If there is a match, then consume it and move the pointer.
    /// Otherwise, return an error.
    fn consume_distinct(&mut self, want: &Token) -> Result<(), ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((tok, _)) if &tok == want => {
                self.next();
                Ok(())
            }
            Some((_, span)) => Err(ParseError::UnexpectedToken { span }),
            None => Err(ParseError::UnexpectedEof),
        }
    }

    /// Take the current token and verify it's an `Ident`.
    /// If there is a match, then consume it and move the pointer forward.
    fn consume_ident(&mut self) -> Result<Ident<'a>, ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((Token::Ident(s), _)) => {
                self.next();
                Ok(Ident(s))
            }
            Some((_, span)) => Err(ParseError::UnexpectedToken { span }),
            None => Err(ParseError::UnexpectedEof),
        }
    }

    /// Take the current token and verify it's a `Cmd`.
    /// If there is a match, then consume it and move the pointer forward.
    fn consume_cmd(&mut self) -> Result<CmdToken, ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((Token::Cmd(s), _)) => {
                self.next();
                Ok(s)
            }
            Some((_, span)) => Err(ParseError::UnexpectedToken { span }),
            None => Err(ParseError::UnexpectedEof),
        }
    }

    /// Peek at the current token. Verify the current token is an `Ident` token.
    fn at_ident(&self) -> bool {
        matches!(
            self.peek(),
            Some(Spanned {
                token: Token::Ident(_),
                ..
            })
        )
    }

    /// Peek at the current token and verify it is what we want.
    fn expect(&self, want: &Token) -> bool {
        matches!(self.peek(), Some(s) if &s.token == want)
    }

    /// Parse a file.
    ///
    /// Iterates over the tokens until they are all been consumed.
    fn file(&mut self) -> Result<File<'a>, ParseError> {
        let mut file = File { items: Vec::new() };
        while self.peek().is_some() {
            file.items.push(self.item()?);
        }

        Ok(file)
    }

    /// Parse the item. Groups and Tasks are considered top level.
    fn item(&mut self) -> Result<Item<'a>, ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((Token::Group, _)) => Ok(Item::Group(self.group()?)),
            Some((Token::Task, _)) => Ok(Item::Task(self.task()?)),
            Some((_, span)) => Err(ParseError::UnexpectedToken { span }),
            None => Err(ParseError::UnexpectedEof),
        }
    }

    /// Parse a group.
    ///
    /// It may contain multiple tasks
    /// @example: group A { task b }
    fn group(&mut self) -> Result<Group<'a>, ParseError> {
        self.consume_distinct(&Token::Group)?;

        // Get the name of this group
        let name = self.consume_ident()?;

        self.consume_distinct(&Token::LBrace)?;

        // Consume the task
        let mut items: Vec<Task<'a>> = Vec::new();
        while !self.expect(&Token::RBrace) {
            items.push(self.task()?);
        }

        self.consume_distinct(&Token::RBrace)?;
        Ok(Group { name, items })
    }

    /// Parse a task.
    ///
    /// It may contain multiple needs
    /// It must contain a run
    /// @example: task B { needs C run "command" }
    fn task(&mut self) -> Result<Task<'a>, ParseError> {
        self.consume_distinct(&Token::Task)?;

        // Get the name of this group
        let name = self.consume_ident()?;

        self.consume_distinct(&Token::LBrace)?;

        let mut needs: Vec<Ref<'a>> = Vec::new();
        let mut run= None;

        loop {
            match self.peek().map(|s| (s.token.clone(), s.span)) {
                // Close the bracket
                Some((Token::RBrace, span)) => {
                    self.next(); // Consume the closing bracket
                    return match run {
                        Some(run) => Ok(Task { name, needs, run }),
                        None => Err(ParseError::MissingRun { span }),
                    }
                },
                // No needs, grab it and move on
                Some((Token::Needs, _)) if needs.is_empty() => needs = self.needs()?,

                // No run. Grab it and move on.
                Some((Token::Cmd(_), _)) if run.is_none() => run = Some(self.run()?),

                // This is unexpected token.
                Some((_, span)) => return Err(ParseError::UnexpectedToken { span }),
                None => return Err(ParseError::UnexpectedEof),
            }
        }
    }

    /// Parse a run.
    ///
    /// This is just a string with the command to run on the system.
    fn run(&mut self) -> Result<Box<dyn TaskCommand + 'a>, ParseError> {
        let cmd = self.consume_cmd()?;

        let (tok, span) = self.consume()?;
        let s = match tok {
            Token::Str(s) => s,
            _ => return Err(ParseError::UnexpectedToken { span }),
        };

        let function = self.commands.get(&cmd).expect("Missing command");

        Ok(function(s))
    }

    /// Parse needs
    ///
    /// This is a list of tasks to complete before a run.
    ///
    /// Tasks listed here can be dot delimited. The first part is the group name, followed by the
    /// task name.
    fn needs(&mut self) -> Result<Vec<Ref<'a>>, ParseError> {
        self.consume_distinct(&Token::Needs)?;

        let mut reference: Vec<Ref<'a>> = Vec::new();
        while self.at_ident() {
            reference.push(self.segments()?);
        }

        Ok(reference)
    }

    /// Parse all the segments inside the Needs
    ///
    /// This is the task defined inside a need.
    fn segments(&mut self) -> Result<Ref<'a>, ParseError> {
        let mut segments: Vec<&'a str> = Vec::new();

        let (s, span1) = self.segment()?;
        segments.push(s);

        let mut span = Span { start: span1.start, end: span1.end };


        if self.expect(&Token::Dot) {
            self.consume_distinct(&Token::Dot)?;
            let (segment, span2) = self.segment()?;
            segments.push(segment);
            span.end = span2.end;
        }

        Ok(Ref { segments, span })
    }

    /// Parse the individual segment.
    fn segment(&mut self) -> Result<(&'a str, Span), ParseError> {
        match self.peek().map(|s| (s.token.clone(), s.span)) {
            Some((Token::Ident(s), span)) => {
                self.next();
                Ok((s, span))
            }
            Some((_, span)) => Err(ParseError::UnexpectedToken { span }),
            None => Err(ParseError::UnexpectedEof),
        }
    }
}

/// Parse a token stream into a `File`, or report the first error.
pub fn parse<'a>(tokens: &[Spanned<'a>]) -> Result<File<'a>, ParseError> {
    let mut parser = Parser { tokens, pos: 0, commands: default_commands() };
    parser.file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    /// Lex then parse, panicking on either failure. Note the return type:
    /// `File<'_>` borrows from `src`, not from the local token vec, which is the
    /// whole point of the lifetime design.
    fn ast(src: &str) -> File<'_> {
        let tokens = lex(src).expect("source should lex");
        parse(&tokens).expect("source should parse")
    }

    fn assert_shell_task(task: &Task<'_>, name: &str, needs: &[&[&str]], script: &str) {
        assert_eq!(task.name.0, name);
        let actual_needs: Vec<_> = task
            .needs
            .iter()
            .map(|dependency| dependency.segments.as_slice())
            .collect();
        assert_eq!(actual_needs, needs);

        let invocation = task.run.invocation();
        assert_eq!(invocation.program, "sh");
        assert_eq!(invocation.args, ["-c", script]);
    }

    #[test]
    fn parses_empty_file() {
        assert!(ast("").items.is_empty());
    }

    #[test]
    fn parses_single_task_no_needs() {
        let file = ast(r#"task clean { run "rm -rf dist" }"#);
        let [Item::Task(task)] = file.items.as_slice() else {
            panic!("expected one top-level task");
        };
        assert_shell_task(task, "clean", &[], "rm -rf dist");
    }

    #[test]
    fn parses_task_with_one_need() {
        let file = ast(r#"task compile { needs clean run "tsc -p ." }"#);
        let [Item::Task(task)] = file.items.as_slice() else {
            panic!("expected one top-level task");
        };
        assert_shell_task(task, "compile", &[&["clean"]], "tsc -p .");
    }

    #[test]
    fn parses_dotted_need() {
        let file = ast(r#"task test { needs build.compile run "npm test" }"#);
        let [Item::Task(task)] = file.items.as_slice() else {
            panic!("expected one top-level task");
        };
        assert_shell_task(task, "test", &[&["build", "compile"]], "npm test");
    }

    #[test]
    fn parses_group_with_task() {
        let file = ast(r#"group build { task clean { run "rm -rf dist" } }"#);
        let [Item::Group(group)] = file.items.as_slice() else {
            panic!("expected one top-level group");
        };
        assert_eq!(group.name.0, "build");
        let [task] = group.items.as_slice() else {
            panic!("expected one task in the group");
        };
        assert_shell_task(task, "clean", &[], "rm -rf dist");
    }

    #[test]
    fn parses_full_strawman() {
        let src = r#"
            group build {
              task clean   { run "rm -rf dist" }
              task compile {
                needs clean
                run "tsc -p ."
              }
            }

            task test {
              needs build.compile
              run "npm test"
            }
        "#;
        let file = ast(src);
        let [Item::Group(group), Item::Task(test)] = file.items.as_slice() else {
            panic!("expected a top-level group followed by a task");
        };
        assert_eq!(group.name.0, "build");
        let [clean, compile] = group.items.as_slice() else {
            panic!("expected two tasks in the build group");
        };
        assert_shell_task(clean, "clean", &[], "rm -rf dist");
        assert_shell_task(compile, "compile", &[&["clean"]], "tsc -p .");
        assert_shell_task(test, "test", &[&["build", "compile"]], "npm test");
    }

    #[test]
    fn rejects_task_without_run() {
        // `run` is a required field: the parser cannot build a Task without one.
        let tokens = lex("task clean { }").expect("source should lex");
        assert!(parse(&tokens).is_err());
    }

    #[test]
    fn rejects_stray_top_level_token() {
        let tokens = lex("}").expect("source should lex");
        assert!(parse(&tokens).is_err());
    }
}

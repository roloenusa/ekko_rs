//! The `ekko` CLI: a thin wrapper over the library.
//!
//! clap handles the argv layer (subcommands, `--help`, usage errors).

use std::{path::PathBuf, process::exit};

use clap::{Parser, Subcommand};
use ekko_rs::{check::check, run::{run, ProcessSink}, CmdParser};

#[derive(CmdParser)]
#[program(name="testing", flags="pew", flags="pow")]
struct Test<'a> {
    test: &'a str,
}

#[derive(Parser)]
#[command(name = "ekko", about = "A tiny task-runner config tool")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Lex, parse, and print the structure of a config file.
    Check {
        /// Path to the config file to check.
        path: PathBuf,
    },
    /// Run a task and everything it depends on, dependencies first.
    Run {
        /// Path to the config file.
        file: PathBuf,
        /// The task to run (full-name, e.g. `build.compile`).
        target: String,
    },
}

fn main() {
    let example = Test { test: "hello" };
    let invocation = example.invocation();
    println!("Program: {}, {:?}", invocation.program, invocation.args);

    let cli = Cli::parse();

    match cli.command {
        Command::Check { path } => {
            match check_file(&path) {
                Ok(file) => {
                    println!("{file}");
                    exit(0)
                },
                Err(error) => {
                    println!("{error}");
                    exit(1)
                },
            }

        }
        Command::Run { file, target } => match run_file(&file, &target) {
            Ok(()) => exit(0),
            Err(e) => {
                eprintln!("error: {}", e);
                exit(1)
            }
        },
    }
}

fn check_file(path: &PathBuf) -> Result<String, String> {
    let f = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    check(&f)
}

fn run_file(path: &PathBuf, target: &str) -> Result<(), String> {
    let src = std::fs::read_to_string(path).map_err(|e| e.to_string())?;

    run(&src, target, &mut ProcessSink)
}

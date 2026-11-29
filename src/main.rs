//! The `ekko` CLI: a thin wrapper over the library.
//!
//! clap handles the argv layer (subcommands, `--help`, usage errors).

use std::{path::PathBuf};

use clap::{Parser, Subcommand};
use ekko_rs::check::check;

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
    let cli = Cli::parse();

    match cli.command {
        Command::Check { path } => {
            let f = std::fs::read_to_string(path).map_err(|e| e.to_string()).expect("Invalid path");
            match check(&f) {
                Ok(r) => println!("{r}"),
                Err(r) => println!("{r}"),
            }
        }
        Command::Run { file, target } => {
            println!("file: {:?}, target: {:?}", file, target);
        },
    }
}

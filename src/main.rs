use std::process::ExitCode;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "commitsmith", version, disable_help_subcommand = true)]
struct Cli {}

fn main() -> ExitCode {
    let _cli = Cli::parse();
    ExitCode::SUCCESS
}

use std::process::ExitCode;

use clap::Parser;
use commitsmith::application::App;
use commitsmith::infrastructure::config::Config;
use commitsmith::infrastructure::git;
use commitsmith::ui;

#[derive(Debug, Parser)]
#[command(name = "commitsmith", version, disable_help_subcommand = true)]
struct Cli {}

fn main() -> ExitCode {
    let _cli = Cli::parse();
    let cwd = std::env::current_dir().unwrap_or_default();
    let (config, _warnings) = Config::load(&cwd);
    let repo = git::open(&cwd);
    let mut app = App::new(config, repo, false);
    let mut terminal = ratatui::init();
    let result = ui::run(&mut terminal, &mut app);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("commitsmith: {error}");
            ExitCode::FAILURE
        }
    }
}

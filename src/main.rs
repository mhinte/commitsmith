mod cli;

use std::process::ExitCode;

use clap::Parser;
use commitsmith::application::{App, Effect};
use commitsmith::infrastructure::config::Config;
use commitsmith::infrastructure::git;
use commitsmith::ui;

#[derive(Debug, Parser)]
#[command(name = "commitsmith", version, disable_help_subcommand = true)]
struct Cli {
    /// Hand the finished message to `git commit` instead of printing it
    #[arg(short, long)]
    commit: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = std::env::current_dir().unwrap_or_default();
    let (config, _warnings) = Config::load(&cwd);
    let repo = git::open(&cwd);
    let root = repo.as_ref().map(|info| info.root.clone());
    let history = repo
        .as_ref()
        .map(|info| git::recent_commits(&info.root, config.history_depth))
        .unwrap_or_default();
    let mut app = App::new(config, repo, cli.commit);
    app.set_history(history);
    if let Some(root) = &root {
        app.set_branches(git::branches(root));
        app.set_files(git::changes(root));
    }
    let workdir = root.unwrap_or_else(|| cwd.clone());
    let mut executor = |app: &mut App, effect: Effect| cli::perform(app, effect, &workdir);
    let mut terminal = ratatui::init();
    let result = ui::run(&mut terminal, &mut app, &mut executor);
    ratatui::restore();
    match result {
        Ok(()) => cli::finish(app.outcome(), &cwd),
        Err(error) => {
            eprintln!("commitsmith: {error}");
            ExitCode::FAILURE
        }
    }
}

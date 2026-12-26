mod cli;

use std::process::ExitCode;

use clap::Parser;
use commitsmith::application::App;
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
    let history = repo
        .as_ref()
        .map(|repo| git::recent_commits(&repo.root, config.history_depth))
        .unwrap_or_default();
    let mut app = App::new(config, repo, cli.commit);
    app.set_history(history);
    let mut terminal = ratatui::init();
    let result = ui::run(&mut terminal, &mut app);
    ratatui::restore();
    match result {
        Ok(()) => cli::finish(app.outcome(), &cwd),
        Err(error) => {
            eprintln!("commitsmith: {error}");
            ExitCode::FAILURE
        }
    }
}

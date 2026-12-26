mod cli;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use commitsmith_core::application::Effect;
use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::git;
use commitsmith_tui::app::App;
use commitsmith_tui::ui;

#[derive(Debug, Parser)]
#[command(
    name = "commitsmith",
    version,
    about = "Write Conventional Commits and lint them from the command line",
    disable_help_subcommand = true
)]
struct Cli {
    /// Hand the finished message to `git commit` instead of printing it
    #[arg(short, long)]
    commit: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Lint a commit message: from a file, from the command line or from stdin
    ///
    /// Without an argument the message is read from stdin, which is how a
    /// commit-msg hook hands it over. `--file` is the path git passes to the
    /// hook; `--message` is for trying a line out by hand.
    #[command(after_help = "Examples:\n  \
        commitsmith check --file .git/COMMIT_EDITMSG\n  \
        commitsmith check --message \"feat(api): add a thing\"\n  \
        echo \"feat: x\" | commitsmith check")]
    Check {
        /// Read the message from this file (e.g. .git/COMMIT_EDITMSG)
        #[arg(long, value_name = "PATH", conflicts_with = "message")]
        file: Option<PathBuf>,
        /// Check this text instead of reading stdin
        #[arg(long, value_name = "TEXT")]
        message: Option<String>,
        /// Treat warnings as errors
        #[arg(long)]
        strict: bool,
        /// Repair the file in place before linting it (needs --file)
        #[arg(long, requires = "file", conflicts_with = "message")]
        fix: bool,
    },
    /// Make `git <name>` start this binary (a git alias in your global config)
    ///
    /// Needs no PATH entry and no administrator: the alias is written to your
    /// own global git config. Without a name it is `smith`.
    Alias {
        /// Alias name (default: smith)
        name: Option<String>,
        /// Remove the alias instead of setting it
        #[arg(long)]
        remove: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(command) = cli.command {
        return match command {
            Command::Check {
                file,
                message,
                strict,
                fix,
            } => cli::check::run(cli::check::Check {
                file,
                message,
                strict,
                fix,
            }),
            Command::Alias { name, remove } => {
                let binary =
                    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("commitsmith"));
                cli::alias::run(name.as_deref(), remove, &binary)
            }
        };
    }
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

//! What happens after the composer closes: print the message or run git.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use commitsmith::application::Outcome;
use commitsmith::infrastructure::process;

/// Runs what the composer handed over; `None` means nothing to do.
pub fn finish(outcome: Option<&Outcome>, dir: &Path) -> ExitCode {
    match outcome {
        Some(Outcome::Write(message)) => write_message(message),
        Some(Outcome::Commit(message)) => commit_message(dir, message),
        None => ExitCode::SUCCESS,
    }
}

/// Prints the finished message to stdout, the way V1 did without `--commit`.
pub fn write_message(message: &str) -> ExitCode {
    println!("{message}");
    eprintln!("commitsmith: message written to stdout, nothing committed · use -c/--commit");
    ExitCode::SUCCESS
}

/// Runs `git commit -m <message>` in `dir`, passing git's output through.
pub fn commit_message(dir: &Path, message: &str) -> ExitCode {
    match process::run(Some(dir), &["commit", "-m", message], &[]) {
        Ok(output) if output.status.success() => {
            // git wrote its own output, but stdout/stderr were captured so the
            // message survives on terminals that clear the screen on exit.
            let _ = std::io::stdout().write_all(&output.stdout);
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().write_all(&output.stderr);
            ExitCode::SUCCESS
        }
        Ok(output) => {
            let said = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            eprintln!("{}", failure_text(&said, message));
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("commitsmith: cannot run git: {error}");
            eprintln!("is git installed and on PATH?");
            ExitCode::FAILURE
        }
    }
}

/// The text shown when git refused the commit: a prefix, what git said, and the
/// message again so it can be retried.
pub fn failure_text(git_output: &str, message: &str) -> String {
    let mut text = String::from("commitsmith: git commit failed — git says:\n");
    if !git_output.trim().is_empty() {
        text.push_str(git_output.trim_end());
        text.push('\n');
    }
    text.push_str("--- 8< ---\n");
    text.push_str(message);
    text.push_str("\n--- 8< ---");
    text
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use super::{commit_message, failure_text, finish};
    use commitsmith::application::Outcome;
    use commitsmith::infrastructure::process::git;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-cli-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repository(name: &str) -> PathBuf {
        let dir = scratch(name);
        git(&dir, &["init", "-q", "-b", "main"]).unwrap();
        git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
        git(&dir, &["config", "user.name", "P"]).unwrap();
        dir
    }

    fn staged(dir: &Path, file: &str) {
        std::fs::write(dir.join(file), file).unwrap();
        git(dir, &["add", file]).unwrap();
    }

    #[test]
    fn failure_text_puts_the_prefix_first_and_ends_with_the_message() {
        let text = failure_text("nothing to commit\n", "feat: add a thing");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "commitsmith: git commit failed — git says:");
        assert!(lines.contains(&"nothing to commit"));
        assert!(text.ends_with("feat: add a thing\n--- 8< ---"), "{text}");
    }

    #[test]
    fn commit_message_commits_what_is_staged() {
        let dir = repository("commit");
        staged(&dir, "a.txt");
        assert_eq!(commit_message(&dir, "feat: add a thing"), ExitCode::SUCCESS);
        let subject = git(&dir, &["log", "-1", "--format=%s"]).unwrap();
        assert_eq!(subject.trim(), "feat: add a thing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commit_message_fails_without_staged_changes() {
        let dir = repository("empty");
        assert_eq!(commit_message(&dir, "feat: add a thing"), ExitCode::FAILURE);
        assert!(
            git(&dir, &["log", "--oneline"]).is_err(),
            "no commit was made"
        );
        staged(&dir, "a.txt");
        assert_eq!(commit_message(&dir, "feat: add a thing"), ExitCode::SUCCESS);
        assert_eq!(commit_message(&dir, "feat: again"), ExitCode::FAILURE);
        let log = git(&dir, &["log", "--oneline"]).unwrap();
        assert_eq!(log.lines().count(), 1, "the second commit did not land");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finish_writes_nothing_without_an_outcome() {
        let dir = scratch("none");
        assert_eq!(finish(None, &dir), ExitCode::SUCCESS);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finish_dispatches_write_and_commit() {
        let dir = repository("dispatch");
        let write = Outcome::Write("feat: add a thing".to_string());
        assert_eq!(finish(Some(&write), &dir), ExitCode::SUCCESS);
        assert!(
            git(&dir, &["log", "--oneline"]).is_err(),
            "writing commits nothing"
        );
        let commit = Outcome::Commit("feat: add a thing".to_string());
        assert_eq!(
            finish(Some(&commit), &dir),
            ExitCode::FAILURE,
            "nothing staged"
        );
        staged(&dir, "a.txt");
        assert_eq!(finish(Some(&commit), &dir), ExitCode::SUCCESS);
        let _ = std::fs::remove_dir_all(dir);
    }
}

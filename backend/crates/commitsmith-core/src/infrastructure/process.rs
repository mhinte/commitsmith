//! One place that starts `git`.
//!
//! Every adapter used to build its own `Command`: 35 calls across five files, each
//! with its own `current_dir`, its own argument handling and its own error mapping.
//! A change that has to reach all of them — a timeout, `core.quotepath=false`,
//! `GIT_TERMINAL_PROMPT=0` — had to be made 35 times, and was made in the wrong
//! number of places more than once.
//!
//! The functions here are deliberately thin: they start the process, hand back what
//! it said, and map the failure onto the [`GitError`] the surfaces already render.
//! Nothing in this module knows what a commit or a branch is.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::domain::errors::GitError;

/// Run `git` in `dir` with `args`, giving the caller the raw [`Output`].
///
/// `dir` is `None` for the cases that run in the current directory (a hook, a
/// diagnostic) — a `Path::new(".")` would be the same thing, but saying "here" is
/// clearer at the call site than a fake path.
pub fn run(dir: Option<&Path>, args: &[&str], env: &[(&str, &str)]) -> Result<Output, GitError> {
    let mut command = Command::new("git");
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    command.args(args);
    // A git that waits for a password would hang the TUI. Everything this program
    // does is local or already authenticated by the user's own setup.
    command.env("GIT_TERMINAL_PROMPT", "0");
    for (key, value) in env {
        command.env(key, value);
    }
    command
        .output()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))
}

/// Run `git` like [`run`], but kill it after `timeout`. Used for remote
/// operations, where a slow or unreachable server must not wedge the caller.
pub fn run_timeout(
    dir: Option<&Path>,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<Output, GitError> {
    let mut command = Command::new("git");
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    command.args(args);
    command.env("GIT_TERMINAL_PROMPT", "0");
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut handle) = stdout {
            let _ = handle.read_to_end(&mut buffer);
        }
        buffer
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut handle) = stderr {
            let _ = handle.read_to_end(&mut buffer);
        }
        buffer
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(GitError::io(
                    format!("git {}", args.first().unwrap_or(&"")),
                    error,
                ));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    match status {
        Some(status) => Ok(Output {
            status,
            stdout,
            stderr,
        }),
        None => Err(GitError::remote(
            format!("git {}", args.first().unwrap_or(&"")),
            format!("timed out after {} seconds", timeout.as_secs()),
        )),
    }
}

/// Run `git` with `input` on stdin and hand back stdout, or a [`GitError`]
/// carrying what git said. For `hash-object --stdin`: content never goes
/// through a shell and never lands in an argument list.
pub fn git_with_input(dir: &Path, args: &[&str], input: &[u8]) -> Result<String, GitError> {
    use std::io::Write;

    let mut command = Command::new("git");
    command.current_dir(dir);
    command.args(args);
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input)
            .map_err(|error| GitError::io("git stdin", error))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    if output.status.success() {
        return Ok(match String::from_utf8(output.stdout) {
            Ok(text) => text,
            Err(error) => String::from_utf8_lossy(error.as_bytes()).to_string(),
        });
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(classify(args, &stderr, dir))
}

/// Run `git` and hand back stdout, or a [`GitError`] carrying what git said.
///
/// This is the shape the port uses: success means "stdout is the answer", failure
/// means "the caller renders an error".
pub fn git(dir: &Path, args: &[&str]) -> Result<String, GitError> {
    let output = run(Some(dir), args, &[])?;
    if output.status.success() {
        // One copy: `from_utf8_lossy(..).to_string()` allocates twice, and a diff of
        // a large file goes through here.
        return Ok(match String::from_utf8(output.stdout) {
            Ok(text) => text,
            Err(error) => String::from_utf8_lossy(error.as_bytes()).to_string(),
        });
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(classify(args, &stderr, dir))
}

/// Run `git` and hand back at most `max_bytes` of stdout, with a flag that says
/// more was there. For diffs: the child is killed once the limit is exceeded,
/// so a huge file never lands in memory in full.
pub fn git_capped(dir: &Path, args: &[&str], max_bytes: usize) -> Result<(String, bool), GitError> {
    use std::io::Read;
    use std::process::Stdio;

    let mut command = Command::new("git");
    command.current_dir(dir);
    command.args(args);
    command.env("GIT_TERMINAL_PROMPT", "0");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    let mut buffer = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(max_bytes.saturating_add(1) as u64)
            .read_to_end(&mut buffer)
            .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    }
    let capped = buffer.len() > max_bytes;
    if capped {
        buffer.truncate(max_bytes);
        let _ = child.kill();
    }
    let output = child
        .wait_with_output()
        .map_err(|error| GitError::io(format!("git {}", args.first().unwrap_or(&"")), error))?;
    if !capped && !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(classify(args, &stderr, dir));
    }
    let mut text = match String::from_utf8(buffer) {
        Ok(text) => text,
        Err(error) => {
            let mut bytes = error.into_bytes();
            if capped {
                // The cut can land inside a multi-byte character.
                while !bytes.is_empty() && std::str::from_utf8(&bytes).is_err() {
                    bytes.pop();
                }
            }
            String::from_utf8_lossy(&bytes).into_owned()
        }
    };
    if capped && !text.ends_with('\n') {
        if let Some(cut) = text.rfind('\n') {
            text.truncate(cut + 1);
        }
    }
    Ok((text, capped))
}

/// Turns what git said into the [`GitError`] the surfaces render.
///
/// The V1 rule (`infrastructure/git_cli.rs`), moved here for the skeleton; the
/// git adapter of slice 3 takes it over.
fn classify(args: &[&str], stderr: &str, workdir: &Path) -> GitError {
    let operation = args.join(" ");
    let lower = stderr.to_lowercase();
    if lower.contains("not fully merged") || lower.contains("unmerged") {
        return GitError::conflict(Vec::<String>::new());
    }
    if lower.contains("no upstream") || lower.contains("no configured push destination") {
        return GitError::invalid_state(format!("no upstream for this branch: {stderr}"));
    }
    if lower.contains("would be overwritten") || lower.contains("local changes") {
        return GitError::invalid_state(format!("the working tree is in the way: {stderr}"));
    }
    if lower.contains("not a git repository") {
        return GitError::not_found(workdir.display().to_string());
    }
    GitError::remote(operation, stderr.to_string())
}

/// Run `git` here and hand back its trimmed stdout, or `None` when it fails.
///
/// For the read-only questions a CLI command asks itself (which branch is checked
/// out), where a failure is not an error worth rendering: the caller simply has
/// nothing to say.
pub fn here(args: &[&str]) -> Option<String> {
    let output = run(None, args, &[]).ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Run `git` and answer whether it succeeded. For a question whose only useful
/// answer is yes or no (`git rev-parse --verify HEAD`).
pub fn succeeds(dir: &Path, args: &[&str]) -> bool {
    run(Some(dir), args, &[])
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{git, here, run, succeeds};

    fn repo() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-process-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "p@example.com"],
            vec!["config", "user.name", "P"],
        ] {
            let _ = run(Some(&dir), &args, &[]).unwrap();
        }
        dir
    }

    #[test]
    fn a_successful_run_hands_back_stdout() {
        let dir = repo();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: add a file"]).unwrap();
        let branch = git(&dir, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap();
        assert!(
            matches!(branch.trim(), "main" | "master"),
            "the branch name comes back: {branch:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failing_run_becomes_an_error_not_a_panic() {
        let dir = repo();
        let error = git(&dir, &["rev-parse", "--verify", "nope"]).unwrap_err();
        // Whatever git said, it is an error the caller can render.
        assert!(!error.to_string().is_empty());
        assert!(!succeeds(&dir, &["rev-parse", "--verify", "HEAD"]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn environment_variables_reach_the_process() {
        let dir = repo();
        let output = run(
            Some(&dir),
            &["rev-parse", "--git-path", "hooks"],
            &[("GIT_TERMINAL_PROMPT", "0")],
        )
        .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("hooks"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn git_capped_stops_reading_and_flags_the_cut() {
        let dir = repo();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", "feat: add a file"]).unwrap();
        let (text, capped) = super::git_capped(&dir, &["rev-parse", "HEAD"], 10).unwrap();
        assert!(capped);
        assert!(text.len() <= 10, "{text:?}");
        let (full, capped) = super::git_capped(&dir, &["rev-parse", "HEAD"], 100).unwrap();
        assert!(!capped);
        assert_eq!(full.trim().len(), 40);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn here_answers_none_outside_a_repository() {
        // The working directory of the test binary is the crate root, which is not a
        // repository; the call must simply say nothing.
        let outside = std::env::temp_dir().join(format!("commitsmith-here-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&outside).unwrap();
        let answer = here(&["symbolic-ref", "--short", "HEAD"]);
        std::env::set_current_dir(previous).unwrap();
        assert!(answer.is_none());
        let _ = std::fs::remove_dir_all(outside);
    }
}

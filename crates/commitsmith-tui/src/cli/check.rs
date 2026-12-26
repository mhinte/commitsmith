//! `commitsmith check`: lint a commit message without opening the composer.

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use commitsmith_core::domain::repair;
use commitsmith_core::domain::text;
use commitsmith_core::domain::validate::{self, Issue, Severity};
use commitsmith_core::infrastructure::config::Config;

/// What the command line asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    /// Read the message from this file, e.g. `COMMIT_EDITMSG`.
    pub file: Option<PathBuf>,
    /// Check this text instead of reading stdin.
    pub message: Option<String>,
    /// Warnings count as errors.
    pub strict: bool,
    /// Repair the file in place before linting it.
    pub fix: bool,
}

/// Reads the message, lints it and reports: findings on stderr, the summary on
/// stdout, and the exit code says whether the message would pass.
///
/// The input is the one V1 had: `--file` or `--message` (they exclude each
/// other on the command line), otherwise stdin. `--fix` repairs the file in
/// place and reports every correction; it repairs, it never decides — the lint
/// runs on the result, so a message that is wrong for a reason the repair
/// cannot know is still refused. Nothing here touches the terminal, so `check`
/// works in a hook and in a pipe alike.
pub fn run(check: Check) -> ExitCode {
    // Clap refuses `--fix` without `--file` already; this backstop has to come
    // before stdin is read, or the command would block on a terminal waiting
    // for input it is going to reject anyway.
    if check.fix && check.file.is_none() {
        eprintln!("commitsmith: --fix needs --file");
        return ExitCode::FAILURE;
    }
    let mut text = match read_input(&check) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("commitsmith: {message}");
            return ExitCode::FAILURE;
        }
    };
    if check.fix {
        let Some(path) = check.file.as_deref() else {
            return ExitCode::FAILURE;
        };
        let repaired = repair::repair(&text);
        for fix in &repaired.fixes {
            eprintln!("fixed: {}", fix.what);
        }
        if !repaired.fixes.is_empty() {
            if let Err(error) = std::fs::write(path, &repaired.text) {
                eprintln!("commitsmith: cannot write {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
            text = repaired.text;
        }
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let (config, config_warnings) = Config::load(&cwd);
    for warning in &config_warnings {
        eprintln!("warning: {warning}");
    }
    let rules = config.rules();
    let issues = validate::lint_with(&text, &rules);
    report(&issues);
    let (errors, warnings) = validate::count(&issues);
    if errors > 0 || (check.strict && warnings > 0) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Prints the findings on stderr and the summary on stdout.
fn report(issues: &[Issue]) {
    for issue in issues {
        eprintln!("{}", issue_line(issue));
    }
    println!("{}", summary(issues));
}

/// The message the command line gave, in the order V1 read it.
fn read_input(check: &Check) -> Result<String, String> {
    if let Some(path) = &check.file {
        return std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()));
    }
    if let Some(message) = &check.message {
        return Ok(message.clone());
    }
    let mut buffer = String::new();
    std::io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|error| format!("cannot read stdin: {error}"))?;
    Ok(buffer)
}

/// `commit message is fine`, or both counts in words a person reads.
pub fn summary(issues: &[Issue]) -> String {
    if issues.is_empty() {
        return "commit message is fine".to_string();
    }
    let (errors, warnings) = validate::count(issues);
    format!(
        "{}, {}",
        text::plural(errors, "error"),
        text::plural(warnings, "warning")
    )
}

/// One finding as `error: [field] message`.
pub fn issue_line(issue: &Issue) -> String {
    let symbol = match issue.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    };
    format!("{symbol}: [{}] {}", issue.field, issue.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_uses_plural_for_both_counts() {
        assert_eq!(summary(&[]), "commit message is fine");
        assert_eq!(
            summary(&[Issue::error("type", "unknown")]),
            "1 error, 0 warnings"
        );
        assert_eq!(
            summary(&[
                Issue::error("type", "unknown"),
                Issue::warning("subject", "no period at the end"),
                Issue::warning("scope", "lower case"),
            ]),
            "1 error, 2 warnings"
        );
        assert_eq!(
            summary(&[Issue::info("subject", "fine")]),
            "0 errors, 0 warnings"
        );
    }

    #[test]
    fn an_issue_line_names_severity_and_field() {
        assert_eq!(
            issue_line(&Issue::error(
                "header",
                "header must look like `type(scope): subject`"
            )),
            "error: [header] header must look like `type(scope): subject`"
        );
        assert_eq!(
            issue_line(&Issue::warning("subject", "no period at the end")),
            "warning: [subject] no period at the end"
        );
        assert_eq!(
            issue_line(&Issue::info("subject", "fine")),
            "info: [subject] fine"
        );
    }
}

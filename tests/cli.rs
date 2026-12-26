//! What the binary promises on the command line.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CLEAN: &str = "feat: add a thing\n\nfor the reader, in plain words.";

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_commitsmith"))
}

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

/// Runs `commitsmith check <args>` in `dir`, stdin given when asked for.
fn check(dir: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = binary();
    command.arg("check").args(args).current_dir(dir);
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn the_help_names_the_commit_flag() {
    let output = binary().arg("--help").output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(text.contains("--commit"), "{text}");
    assert!(text.contains("-c"), "{text}");
    assert!(text.contains("check"), "the subcommand is listed: {text}");
}

#[test]
fn the_version_prints_the_crate_version() {
    let output = binary().arg("--version").output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        text.trim(),
        format!("commitsmith {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn check_reads_a_file_and_passes_a_clean_message() {
    let dir = scratch("file-clean");
    let path = dir.join("COMMIT_EDITMSG");
    std::fs::write(&path, CLEAN).unwrap();
    let output = check(&dir, &["--file", path.to_str().unwrap()], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
    assert_eq!(stderr(&output).trim(), "");
}

#[test]
fn check_refuses_a_bad_header_and_names_the_field() {
    let dir = scratch("bad-header");
    let output = check(&dir, &["--message", "no colon here"], None);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "1 error, 0 warnings");
    let errors = stderr(&output);
    assert!(
        errors.contains("error: [header] header must look like"),
        "{errors}"
    );
}

#[test]
fn check_reads_the_message_from_the_argument() {
    let dir = scratch("argument");
    let output = check(&dir, &["--message", CLEAN], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
}

#[test]
fn check_reads_stdin_when_no_file_or_message_is_given() {
    let dir = scratch("stdin");
    let output = check(&dir, &[], Some(CLEAN));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
    let bad = check(&dir, &[], Some("nope"));
    assert!(!bad.status.success(), "{bad:?}");
    assert!(stderr(&bad).contains("error: [header]"), "{bad:?}");
}

#[test]
fn check_strict_turns_a_warning_into_failure() {
    let dir = scratch("strict");
    let message = "feat: add a thing.";
    let loose = check(&dir, &["--message", message], None);
    assert!(loose.status.success(), "{loose:?}");
    assert_eq!(stdout(&loose).trim(), "0 errors, 1 warning");
    assert!(stderr(&loose).contains("warning: [subject]"), "{loose:?}");
    let strict = check(&dir, &["--message", message, "--strict"], None);
    assert!(!strict.status.success(), "{strict:?}");
    assert_eq!(stdout(&strict).trim(), "0 errors, 1 warning");
}

#[test]
fn check_prefers_the_file_over_the_message() {
    let dir = scratch("precedence");
    let path = dir.join("msg");
    std::fs::write(&path, "broken").unwrap();
    let output = check(
        &dir,
        &["--file", path.to_str().unwrap(), "--message", CLEAN],
        None,
    );
    assert!(!output.status.success(), "the file wins: {output:?}");
    assert!(stderr(&output).contains("error: [header]"), "{output:?}");
}

#[test]
fn check_reports_a_missing_file() {
    let dir = scratch("missing-file");
    let output = check(&dir, &["--file", "nowhere.txt"], None);
    assert!(!output.status.success(), "{output:?}");
    let errors = stderr(&output);
    assert!(
        errors.contains("commitsmith: cannot read nowhere.txt:"),
        "{errors}"
    );
    assert_eq!(stdout(&output).trim(), "");
}

#[test]
fn check_fix_repairs_the_file_in_place_and_lints_the_result() {
    let dir = scratch("fix");
    let path = dir.join("COMMIT_EDITMSG");
    std::fs::write(&path, "Feat: Add thing").unwrap();
    let output = check(&dir, &["--file", path.to_str().unwrap(), "--fix"], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "feat: Add thing",
        "the file was repaired in place"
    );
    let errors = stderr(&output);
    assert!(errors.contains("fixed: type `Feat` -> `feat`"), "{errors}");
    assert_eq!(stdout(&output).trim(), "0 errors, 1 warning");
}

#[test]
fn check_fix_leaves_a_clean_file_untouched() {
    let dir = scratch("fix-clean");
    let path = dir.join("COMMIT_EDITMSG");
    std::fs::write(&path, CLEAN).unwrap();
    let output = check(
        &dir,
        &["--file", path.to_str().unwrap(), "--fix", "--strict"],
        None,
    );
    assert!(output.status.success(), "{output:?}");
    assert!(!stderr(&output).contains("fixed:"), "{output:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), CLEAN);
    assert_eq!(stdout(&output).trim(), "commit message is fine");
}

#[test]
fn check_fix_leaves_what_it_cannot_parse_alone() {
    let dir = scratch("fix-broken");
    let path = dir.join("COMMIT_EDITMSG");
    std::fs::write(&path, "broken message").unwrap();
    let output = check(&dir, &["--file", path.to_str().unwrap(), "--fix"], None);
    assert!(!output.status.success(), "{output:?}");
    assert!(!stderr(&output).contains("fixed:"), "{output:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken message");
    assert!(stderr(&output).contains("error: [header]"), "{output:?}");
}

#[test]
fn check_fix_needs_a_file() {
    let dir = scratch("fix-no-file");
    let output = check(&dir, &["--message", CLEAN, "--fix"], None);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        stderr(&output).contains("commitsmith: --fix needs --file"),
        "{output:?}"
    );
}

#[test]
fn check_help_lists_the_flags() {
    let output = binary().args(["check", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    for flag in ["--file", "--message", "--strict", "--fix"] {
        assert!(text.contains(flag), "{flag} missing in {text}");
    }
}

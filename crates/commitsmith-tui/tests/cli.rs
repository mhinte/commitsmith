//! What the binary promises on the command line.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CLEAN: &str = "feat: add a thing\n\nfor the reader, in plain words.";

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_commitsmith"))
}

/// A throwaway directory that removes itself when the test drops it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-cli-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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
    assert!(text.contains("alias"), "the subcommand is listed: {text}");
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
    let dir = Scratch::new("file-clean");
    let path = dir.join("COMMIT_EDITMSG");
    std::fs::write(&path, CLEAN).unwrap();
    let output = check(&dir, &["--file", path.to_str().unwrap()], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
    assert_eq!(stderr(&output).trim(), "");
}

#[test]
fn check_refuses_a_bad_header_and_names_the_field() {
    let dir = Scratch::new("bad-header");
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
    let dir = Scratch::new("argument");
    let output = check(&dir, &["--message", CLEAN], None);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
}

#[test]
fn check_reads_stdin_when_no_file_or_message_is_given() {
    let dir = Scratch::new("stdin");
    let output = check(&dir, &[], Some(CLEAN));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(stdout(&output).trim(), "commit message is fine");
    let bad = check(&dir, &[], Some("nope"));
    assert!(!bad.status.success(), "{bad:?}");
    assert!(stderr(&bad).contains("error: [header]"), "{bad:?}");
}

#[test]
fn check_strict_turns_a_warning_into_failure() {
    let dir = Scratch::new("strict");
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
fn check_refuses_file_and_message_together() {
    let dir = Scratch::new("both-inputs");
    let path = dir.join("msg");
    std::fs::write(&path, CLEAN).unwrap();
    let output = check(
        &dir,
        &["--file", path.to_str().unwrap(), "--message", CLEAN],
        None,
    );
    assert_eq!(
        output.status.code(),
        Some(2),
        "clap refuses both: {output:?}"
    );
    let errors = stderr(&output);
    assert!(errors.contains("--file"), "{errors}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), CLEAN);
}

#[test]
fn check_uses_the_project_profile() {
    let dir = Scratch::new("profile");
    std::fs::write(
        dir.join(".commitsmith.toml"),
        "profile = \"default\"\n\n[[profiles]]\nname = \"default\"\ntypes = [{ name = \"wip\" }]\n",
    )
    .unwrap();
    let wip = check(&dir, &["--message", "wip: try a thing"], None);
    assert!(wip.status.success(), "{wip:?}");
    let feat = check(&dir, &["--message", "feat: try a thing"], None);
    assert!(!feat.status.success(), "{feat:?}");
    let errors = stderr(&feat);
    assert!(
        errors.contains("is not a conventional type (wip)"),
        "{errors}"
    );
}

#[test]
fn check_reports_a_missing_file() {
    let dir = Scratch::new("missing-file");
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
    let dir = Scratch::new("fix");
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
    let dir = Scratch::new("fix-clean");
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
    let dir = Scratch::new("fix-broken");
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
    let dir = Scratch::new("fix-no-file");
    let alone = check(&dir, &["--fix"], None);
    assert_eq!(
        alone.status.code(),
        Some(2),
        "clap asks for --file, without waiting on stdin: {alone:?}"
    );
    assert!(stderr(&alone).contains("--file"), "{alone:?}");
    let with_message = check(&dir, &["--message", CLEAN, "--fix"], None);
    assert_eq!(with_message.status.code(), Some(2), "{with_message:?}");
    assert!(stderr(&with_message).contains("--fix"), "{with_message:?}");
}

#[test]
fn check_help_lists_the_flags() {
    let output = binary().args(["check", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    for flag in ["--file", "--message", "--strict", "--fix"] {
        assert!(text.contains(flag), "{flag} missing in {text}");
    }
    assert!(text.contains("Examples:"), "{text}");
}

/// Runs `commitsmith alias <args>` against a throwaway global git config, so
/// the developer's own config is never touched.
fn alias(dir: &Path, args: &[&str]) -> Output {
    binary()
        .arg("alias")
        .args(args)
        .env("GIT_CONFIG_GLOBAL", dir.join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
}

#[test]
fn alias_sets_and_removes_a_global_git_alias() {
    let dir = Scratch::new("alias");
    let set = alias(&dir, &[]);
    assert!(set.status.success(), "{set:?}");
    let said = stdout(&set);
    assert!(said.contains("git smith -> "), "{said}");
    assert!(said.contains("commitsmith"), "{said}");
    let config = std::fs::read_to_string(dir.join("gitconfig")).unwrap();
    assert!(config.contains("[alias]"), "{config}");
    assert!(config.contains("smith = !"), "{config}");

    let named = alias(&dir, &["cs"]);
    assert!(named.status.success(), "{named:?}");
    let config = std::fs::read_to_string(dir.join("gitconfig")).unwrap();
    assert!(config.contains("cs = !"), "{config}");

    let removed = alias(&dir, &["--remove"]);
    assert!(removed.status.success(), "{removed:?}");
    assert!(
        stdout(&removed).contains("removed git smith"),
        "{removed:?}"
    );
    let config = std::fs::read_to_string(dir.join("gitconfig")).unwrap();
    assert!(!config.contains("smith = !"), "{config}");
    assert!(
        config.contains("cs = !"),
        "only the named one goes: {config}"
    );
    let again = alias(&dir, &["--remove"]);
    assert!(again.status.success(), "removing twice is fine: {again:?}");

    let gone = alias(&dir, &["--remove", "cs"]);
    assert!(gone.status.success(), "{gone:?}");
    let config = std::fs::read_to_string(dir.join("gitconfig")).unwrap_or_default();
    assert!(!config.contains("cs = !"), "{config}");
}

#[test]
fn alias_refuses_a_name_that_is_not_a_config_key() {
    let dir = Scratch::new("alias-bad");
    let bad = alias(&dir, &["My Alias"]);
    assert_eq!(bad.status.code(), Some(1), "{bad:?}");
    assert!(stderr(&bad).contains("not an alias name"), "{bad:?}");
    assert!(!dir.join("gitconfig").exists(), "nothing was written");
}

#[test]
fn the_alias_runs_from_a_path_with_shell_metacharacters() {
    let dir = Scratch::new("alias-shell");
    let bin_dir = dir.join("a&b");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let exe_name = if cfg!(windows) {
        "commitsmith.exe"
    } else {
        "commitsmith"
    };
    let copy = bin_dir.join(exe_name);
    std::fs::copy(env!("CARGO_BIN_EXE_commitsmith"), &copy).unwrap();
    let config = dir.join("gitconfig");
    let set = Command::new(&copy)
        .arg("alias")
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(set.status.success(), "{set:?}");
    assert!(stdout(&set).contains("git smith -> "), "{set:?}");
    let ran = Command::new("git")
        .args(["smith", "--version"])
        .current_dir(&*dir)
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "git smith did not run: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        String::from_utf8_lossy(&ran.stdout).contains("commitsmith"),
        "{ran:?}"
    );
}

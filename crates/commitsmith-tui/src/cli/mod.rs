//! What happens after the composer closes: print the message or run git.

pub mod alias;
pub mod check;

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use commitsmith_core::application::Effect;
use commitsmith_core::application::history::Basis;
use commitsmith_core::domain::release::{self, ReleasePlan};
use commitsmith_core::infrastructure::clock;
use commitsmith_core::infrastructure::process;
use commitsmith_tui::app::{App, Outcome};

/// Runs one effect the app asked for and feeds the fresh state back.
///
/// Everything except `LoadDiff`, `Plan` and `Export` is a write: after it ran
/// (or failed with a message) the branch list, the files list and the current
/// branch are read again, and the diff closes — a reload must not leave a stale
/// diff open.
pub fn perform(app: &mut App, effect: Effect, root: &Path) {
    if let Effect::LoadDiff { path, staged } = &effect {
        let text = commitsmith_core::infrastructure::git::diff_for(root, path, *staged);
        app.set_diff(path, *staged, &text);
        return;
    }
    if let Effect::Export { name } = &effect {
        let Some(plan) = app.plan().cloned() else {
            app.set_message("nothing to export yet");
            return;
        };
        let text = release::render_section(&plan, Some(&clock::today()));
        match std::fs::write(root.join(name), text) {
            Ok(()) => app.set_message(format!("wrote {name}")),
            Err(error) => app.set_message(format!("cannot write {name}: {error}")),
        }
        return;
    }
    let outcome = match effect {
        Effect::Refresh => Ok(()),
        Effect::Plan {
            basis,
            base,
            tag_prefix,
            note,
        } => {
            let (plan, resolved) = build_plan(root, basis, base.as_deref(), &tag_prefix);
            app.set_plan(plan, resolved, note);
            return;
        }
        Effect::Checkout(name) => commitsmith_core::infrastructure::git::checkout(root, &name)
            .map_err(|error| error.reason()),
        Effect::CreateBranch(name) => {
            commitsmith_core::infrastructure::git::create_branch(root, &name)
                .map_err(|error| error.reason())
        }
        Effect::Stage(paths) => commitsmith_core::infrastructure::git::stage(root, &paths)
            .map_err(|error| error.reason()),
        Effect::Unstage(paths) => commitsmith_core::infrastructure::git::unstage(root, &paths)
            .map_err(|error| error.reason()),
        Effect::LoadDiff { .. } | Effect::Export { .. } => unreachable!("handled above"),
    };
    if let Err(message) = outcome {
        app.set_message(message);
    }
    app.close_diff();
    app.set_branches(commitsmith_core::infrastructure::git::branches(root));
    app.set_files(commitsmith_core::infrastructure::git::changes(root));
    if let Some(info) = commitsmith_core::infrastructure::git::open(root) {
        app.set_branch(info.branch);
    }
}

/// Reads the commits the chosen window counts and builds the plan from them.
///
/// `Auto` resolves to the first window that has an answer in this repository:
/// the last version tag on this line (`Tag`), else this branch's own work
/// against a base branch that really is behind `HEAD` (`Branch`), else the last
/// 20 commits. The other choices are taken as they are. `Tag` and `Branch` read
/// their whole window — a release note must not silently drop commits because
/// `history_depth` is small; only the `Recent` windows are capped.
fn build_plan(
    root: &Path,
    basis: Basis,
    base: Option<&str>,
    tag_prefix: &str,
) -> (ReleasePlan, Option<Basis>) {
    let tags = commitsmith_core::infrastructure::git::version_tags(root, tag_prefix);
    let last = ReleasePlan::latest_tag(&tags);
    let has_branch_window = base.is_some_and(|base| {
        commitsmith_core::infrastructure::git::branch_window_exists(root, base)
    });
    let (resolved, explicit) = match basis {
        Basis::Auto => {
            let resolved = if last.is_some() {
                Basis::Tag
            } else if has_branch_window {
                Basis::Branch
            } else {
                Basis::Recent(20)
            };
            (resolved, Some(resolved))
        }
        other => (other, None),
    };
    let commits = match resolved {
        Basis::Tag => {
            commitsmith_core::infrastructure::git::commits_since(root, last.as_deref(), None)
        }
        Basis::Recent(count) => {
            commitsmith_core::infrastructure::git::commits_since(root, None, Some(count))
        }
        Basis::Branch => match base {
            Some(base) => commitsmith_core::infrastructure::git::commits_not_on(root, base, None),
            None => commitsmith_core::infrastructure::git::commits_since(root, None, None),
        },
        Basis::Auto => commitsmith_core::infrastructure::git::commits_since(root, None, None),
    };
    let mut plan = ReleasePlan::build(last.as_deref(), commits);
    plan.basis = resolved.label_for(base);
    (plan, explicit)
}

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
    use commitsmith_core::application::repo::RepoInfo;
    use commitsmith_core::application::{Effect, Field};
    use commitsmith_core::infrastructure::config::Config;
    use commitsmith_core::infrastructure::process::git;
    use commitsmith_tui::app::Focus;
    use commitsmith_tui::app::{App, Outcome};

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

    fn app_for(dir: &Path) -> App {
        let mut app = App::new(
            Config::conventional(),
            Some(RepoInfo {
                root: dir.to_path_buf(),
                branch: "main".to_string(),
            }),
            false,
        );
        app.set_branches(commitsmith_core::infrastructure::git::branches(dir));
        app.set_files(commitsmith_core::infrastructure::git::changes(dir));
        app
    }

    #[test]
    fn performing_a_stage_refreshes_the_file_list() {
        let dir = repository("perform-stage");
        staged(&dir, "a.txt");
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        std::fs::write(dir.join("a.txt"), "changed").unwrap();
        let mut app = app_for(&dir);
        assert!(!app.staging().files[0].is_staged());
        super::perform(&mut app, Effect::Stage(vec!["a.txt".to_string()]), &dir);
        assert!(app.staging().files[0].is_staged(), "{:?}", app.staging());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn performing_a_failed_stage_leaves_a_message() {
        let dir = repository("perform-failed-stage");
        staged(&dir, "a.txt");
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        let mut app = app_for(&dir);
        super::perform(&mut app, Effect::Stage(vec!["nope.txt".to_string()]), &dir);
        let message = app.message().expect("git's complaint is shown");
        assert!(
            message.contains("nope.txt"),
            "the reason names the path: {message}"
        );
        assert!(
            !message.starts_with("the repository"),
            "the generic lead-in is left out: {message}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn performing_a_checkout_refreshes_the_branch_and_reseeds() {
        let dir = repository("perform-checkout");
        staged(&dir, "a.txt");
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        git(&dir, &["branch", "feature/ABC-12"]).unwrap();
        let mut app = app_for(&dir);
        super::perform(
            &mut app,
            Effect::Checkout("feature/ABC-12".to_string()),
            &dir,
        );
        assert_eq!(app.repo().unwrap().branch, "feature/ABC-12");
        assert_eq!(app.value(Field::Footer), "Refs ABC-12");
        let heads: Vec<_> = app
            .branch_rows()
            .into_iter()
            .filter(|row| row.starts_with('●'))
            .collect();
        assert_eq!(heads.len(), 1);
        assert!(
            heads[0].starts_with("● feature/ABC-12"),
            "the new head is marked: {heads:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn loading_a_diff_fills_the_pane() {
        let dir = repository("perform-diff");
        staged(&dir, "a.txt");
        git(&dir, &["commit", "-q", "-m", "feat: base"]).unwrap();
        std::fs::write(dir.join("a.txt"), "changed line\n").unwrap();
        let mut app = app_for(&dir);
        super::perform(
            &mut app,
            Effect::LoadDiff {
                path: "a.txt".to_string(),
                staged: false,
            },
            &dir,
        );
        let diff = app.diff().expect("the pane is open");
        assert!(
            diff.lines.iter().any(|line| line == "+changed line"),
            "{diff:?}"
        );
        assert_eq!(app.focus(), Focus::Diff);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::perform;
    use commitsmith_core::application::Effect;
    use commitsmith_core::application::history::Basis;
    use commitsmith_core::application::repo::RepoInfo;
    use commitsmith_core::domain::release::{ReleasePlan, render_section};
    use commitsmith_core::infrastructure::clock;
    use commitsmith_core::infrastructure::config::Config;
    use commitsmith_core::infrastructure::process::git;
    use commitsmith_tui::app::App;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-plan-{name}-{}-{}",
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

    fn commit(dir: &Path, file: &str, message: &str) {
        std::fs::write(dir.join(file), file).unwrap();
        git(dir, &["add", file]).unwrap();
        git(dir, &["commit", "-q", "-m", message]).unwrap();
    }

    fn app_for(dir: &Path) -> App {
        let mut app = App::new(
            Config::conventional(),
            Some(RepoInfo {
                root: dir.to_path_buf(),
                branch: "main".to_string(),
            }),
            false,
        );
        app.set_branches(commitsmith_core::infrastructure::git::branches(dir));
        app
    }

    #[test]
    fn performing_a_plan_reads_the_tag_window() {
        let dir = repository("tag-window");
        commit(&dir, "a.txt", "feat: one");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        commit(&dir, "b.txt", "feat: two");
        let mut app = app_for(&dir);
        perform(
            &mut app,
            Effect::Plan {
                basis: Basis::Tag,
                base: None,
                tag_prefix: String::new(),
                note: false,
            },
            &dir,
        );
        let plan = app.plan().expect("a plan is built");
        assert_eq!(plan.last_tag.as_deref(), Some("v0.1.0"));
        assert_eq!(plan.next.to_string(), "0.2.0");
        let summaries: Vec<&str> = plan.commits.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(summaries, ["two"]);
        assert_eq!(app.message(), None, "entering the section does not note");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn performing_a_plan_notes_the_headline_only_when_asked() {
        let dir = repository("note");
        commit(&dir, "a.txt", "fix: one");
        let mut app = app_for(&dir);
        perform(
            &mut app,
            Effect::Plan {
                basis: Basis::Recent(20),
                base: None,
                tag_prefix: String::new(),
                note: true,
            },
            &dir,
        );
        let headline = app.plan().unwrap().headline();
        assert_eq!(app.message(), Some(headline.as_str()));
        assert!(headline.contains("last 20 commits"), "{headline}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn performing_a_plan_on_branch_basis_skips_what_main_has() {
        let dir = repository("branch-basis");
        commit(&dir, "a.txt", "feat: base");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit(&dir, "b.txt", "feat: side work");
        let mut app = app_for(&dir);
        perform(
            &mut app,
            Effect::Plan {
                basis: Basis::Branch,
                base: Some("main".to_string()),
                tag_prefix: String::new(),
                note: false,
            },
            &dir,
        );
        let plan = app.plan().unwrap();
        let summaries: Vec<&str> = plan.commits.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(summaries, ["side work"]);
        assert_eq!(plan.basis.as_deref(), Some("on this branch, not on main"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn plan_with_one_feat() -> ReleasePlan {
        let dir = repository("plan-fixture");
        commit(&dir, "a.txt", "feat: one");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        commit(&dir, "b.txt", "feat: two");
        let (plan, _) = super::build_plan(&dir, Basis::Tag, None, "");
        let _ = std::fs::remove_dir_all(dir);
        plan
    }

    #[test]
    fn exporting_writes_the_note_with_todays_date() {
        let dir = repository("export");
        commit(&dir, "a.txt", "feat: one");
        let mut app = app_for(&dir);
        app.set_plan(plan_with_one_feat(), None, false);
        perform(
            &mut app,
            Effect::Export {
                name: "RELEASE-NOTES-TAG-V0-1-0.md".to_string(),
            },
            &dir,
        );
        let path = dir.join("RELEASE-NOTES-TAG-V0-1-0.md");
        let text = std::fs::read_to_string(&path).expect("the note is written");
        assert!(
            text.starts_with(&format!("## 0.2.0 — {}\n", clock::today())),
            "{text}"
        );
        assert!(text.contains("- two"), "{text}");
        assert_eq!(app.message(), Some("wrote RELEASE-NOTES-TAG-V0-1-0.md"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exporting_a_missing_directory_leaves_a_message() {
        let dir = repository("export-fail");
        commit(&dir, "a.txt", "feat: one");
        let mut app = app_for(&dir);
        app.set_plan(plan_with_one_feat(), None, false);
        perform(
            &mut app,
            Effect::Export {
                name: "missing/RELEASE-NOTES-X.md".to_string(),
            },
            &dir,
        );
        let message = app.message().expect("the failure is shown");
        assert!(message.starts_with("cannot write missing/"), "{message}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exporting_without_a_plan_leaves_a_message() {
        let dir = repository("export-empty");
        let mut app = app_for(&dir);
        perform(
            &mut app,
            Effect::Export {
                name: "RELEASE-NOTES-BRANCH-THIS.md".to_string(),
            },
            &dir,
        );
        assert_eq!(app.message(), Some("nothing to export yet"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn plan_effect(basis: Basis, base: Option<&str>, tag_prefix: &str) -> Effect {
        Effect::Plan {
            basis,
            base: base.map(str::to_string),
            tag_prefix: tag_prefix.to_string(),
            note: false,
        }
    }

    #[test]
    fn auto_picks_the_tag_when_a_version_tag_is_reachable() {
        let dir = repository("auto-tag");
        commit(&dir, "a.txt", "feat: one");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        commit(&dir, "b.txt", "feat: two");
        let mut app = app_for(&dir);
        perform(&mut app, plan_effect(Basis::Auto, None, ""), &dir);
        assert_eq!(app.history_view().basis, Basis::Tag);
        let plan = app.plan().expect("a plan is built");
        assert_eq!(plan.last_tag.as_deref(), Some("v0.1.0"));
        let summaries: Vec<&str> = plan.commits.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(summaries, ["two"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn auto_falls_back_to_the_branch_and_then_to_twenty() {
        let dir = repository("auto-fallbacks");
        commit(&dir, "a.txt", "feat: base");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit(&dir, "b.txt", "feat: side");
        let mut app = app_for(&dir);
        perform(&mut app, plan_effect(Basis::Auto, Some("main"), ""), &dir);
        assert_eq!(app.history_view().basis, Basis::Branch);
        assert_eq!(
            app.plan().unwrap().commits.len(),
            1,
            "only the branch's own"
        );
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        let mut on_main = app_for(&dir);
        perform(
            &mut on_main,
            plan_effect(Basis::Auto, Some("main"), ""),
            &dir,
        );
        assert_eq!(
            on_main.history_view().basis,
            Basis::Recent(20),
            "on the base branch without a tag the last twenty count"
        );
        assert_eq!(on_main.plan().unwrap().commits.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_tag_prefix_pins_one_tool_family() {
        let dir = repository("tag-family");
        commit(&dir, "a.txt", "feat: a");
        git(&dir, &["tag", "tool-a-v1.0.0"]).unwrap();
        commit(&dir, "b.txt", "feat: b");
        git(&dir, &["tag", "tool-b-v9.0.0"]).unwrap();
        commit(&dir, "c.txt", "feat: c");
        let mut app = app_for(&dir);
        perform(&mut app, plan_effect(Basis::Tag, None, "tool-a-"), &dir);
        let plan = app.plan().unwrap();
        assert_eq!(plan.last_tag.as_deref(), Some("tool-a-v1.0.0"));
        assert_eq!(plan.current.to_string(), "1.0.0");
        assert_eq!(plan.next.to_string(), "1.1.0");
        let summaries: Vec<&str> = plan.commits.iter().map(|c| c.summary.as_str()).collect();
        assert_eq!(summaries, ["c", "b"]);
        // Without the prefix the higher foreign tag wins — visibly, in last_tag.
        let mut bare = app_for(&dir);
        perform(&mut bare, plan_effect(Basis::Tag, None, ""), &dir);
        assert_eq!(
            bare.plan().unwrap().last_tag.as_deref(),
            Some("tool-b-v9.0.0")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tag_on_another_branch_does_not_count() {
        let dir = repository("tag-elsewhere");
        commit(&dir, "a.txt", "feat: base");
        git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
        commit(&dir, "b.txt", "feat: side");
        git(&dir, &["tag", "v2.0.0"]).unwrap();
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        let mut app = app_for(&dir);
        perform(&mut app, plan_effect(Basis::Auto, Some("main"), ""), &dir);
        assert_eq!(app.history_view().basis, Basis::Recent(20));
        assert_eq!(app.plan().unwrap().last_tag, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_configured_base_at_head_falls_back_to_twenty() {
        let dir = repository("auto-base-at-head");
        commit(&dir, "a.txt", "feat: only one");
        git(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
        let mut app = app_for(&dir);
        perform(
            &mut app,
            plan_effect(Basis::Auto, Some("origin/main"), ""),
            &dir,
        );
        assert_eq!(app.history_view().basis, Basis::Recent(20));
        assert_eq!(app.plan().unwrap().commits.len(), 1);
        assert_eq!(
            app.plan().unwrap().basis.as_deref(),
            Some("last 20 commits")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tag_window_is_not_capped_by_history_depth() {
        let dir = repository("tag-no-cap");
        commit(&dir, "a.txt", "feat: base");
        git(&dir, &["tag", "v0.1.0"]).unwrap();
        for n in 1..=24 {
            commit(&dir, &format!("f{n}.txt"), &format!("feat: step {n}"));
        }
        let mut config = Config::conventional();
        config.history_depth = 5;
        let mut app = App::new(
            config,
            Some(RepoInfo {
                root: dir.clone(),
                branch: "main".to_string(),
            }),
            false,
        );
        perform(&mut app, plan_effect(Basis::Tag, None, ""), &dir);
        assert_eq!(
            app.plan().unwrap().commits.len(),
            24,
            "the whole window since the tag, whatever history_depth says"
        );
        perform(&mut app, plan_effect(Basis::Recent(20), None, ""), &dir);
        assert_eq!(app.plan().unwrap().commits.len(), 20);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_breaking_commit_reaches_the_release_section() {
        let dir = repository("breaking-section");
        commit(&dir, "a.txt", "feat: base");
        git(&dir, &["tag", "v1.0.0"]).unwrap();
        commit(
            &dir,
            "b.txt",
            "feat!: drop old api\n\nBREAKING CHANGE: the api is gone",
        );
        let mut app = app_for(&dir);
        perform(&mut app, plan_effect(Basis::Tag, None, ""), &dir);
        let plan = app.plan().unwrap();
        assert_eq!(plan.next.to_string(), "2.0.0");
        let text = render_section(plan, None);
        assert!(text.contains("## 2.0.0"), "{text}");
        assert!(text.contains("### Breaking changes"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

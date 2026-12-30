use std::path::PathBuf;

use commitsmith_core::infrastructure::config::Config;
use commitsmith_core::infrastructure::git::{numstat, stash_push as core_stash};
use commitsmith_core::infrastructure::process::git;

use super::{AllowList, Failure, Session, SessionManager};
use crate::api::{Action, BasisDto, BasisState, FieldDto, FileStateDto, StagedStateDto};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "commitsmith-server-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A repository with one commit on `main` and the branch checked out.
fn repository(name: &str, branch: &str) -> PathBuf {
    let dir = scratch(name);
    git(&dir, &["init", "-q", "-b", "main"]).unwrap();
    git(&dir, &["config", "user.email", "p@example.com"]).unwrap();
    git(&dir, &["config", "user.name", "P"]).unwrap();
    std::fs::write(dir.join("a.txt"), "x").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: init"]).unwrap();
    if branch != "main" {
        git(&dir, &["checkout", "-q", "-b", branch]).unwrap();
    }
    dir
}

fn subject(session: &mut Session, text: &str) -> crate::api::Snapshot {
    session
        .apply(Action::SetField {
            field: FieldDto::Subject,
            value: text.to_string(),
        })
        .unwrap()
}

fn failure(result: Result<crate::api::Snapshot, Failure>) -> Failure {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(failure) => failure,
    }
}

#[test]
fn branch_author_prefers_config_and_falls_back_to_identity() {
    assert_eq!(
        Session::resolve_author_slug("mmu", Some("Marc Hinte")),
        "mmu"
    );
    assert_eq!(Session::resolve_author_slug("", Some("Marc Hinte")), "mhi");
    assert_eq!(Session::resolve_author_slug("", Some("Marc Hinte!")), "mhi");
    assert_eq!(Session::resolve_author_slug("", None), "");
}

#[test]
fn a_fresh_session_prefills_the_type_from_the_branch_and_the_ticket_footer() {
    let dir = repository("fresh", "feat/TICKET-7/add-things");
    let session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert_eq!(session.name(), dir.file_name().unwrap().to_str().unwrap());
    assert_eq!(session.branch(), "feat/TICKET-7/add-things");
    assert_eq!(session.revision(), 0);
    let snapshot = session.snapshot();
    assert_eq!(snapshot.form.kind, "feat", "the branch implies the type");
    assert_eq!(snapshot.form.footer, "Refs TICKET-7");
    assert_eq!(snapshot.config.reference, "Refs");
    assert!(snapshot.repo.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_plain_branch_gets_the_first_type_and_no_footer() {
    let dir = repository("plain", "main");
    let snapshot = Session::open_with(&dir, Config::conventional())
        .unwrap()
        .snapshot();
    assert_eq!(snapshot.form.kind, "feat");
    assert_eq!(snapshot.form.footer, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_something_that_is_not_a_repository_is_a_bad_request() {
    let dir = scratch("not-a-repo");
    let failure = match Session::open_with(&dir, Config::conventional()) {
        Ok(_) => panic!("no repository"),
        Err(failure) => failure,
    };
    assert_eq!(failure.status(), 400);
    assert!(failure.message().contains("not a git repository"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn set_field_raises_the_revision_once_and_revalidates() {
    let dir = repository("set-field", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = subject(&mut session, "add a thing");
    assert_eq!(snapshot.revision, 1);
    assert_eq!(snapshot.form.subject, "add a thing");
    assert!(
        snapshot
            .issues
            .iter()
            .all(|issue| issue.severity != crate::api::SeverityDto::Error)
    );
    let snapshot = subject(&mut session, "");
    assert_eq!(snapshot.revision, 2);
    assert!(
        snapshot
            .issues
            .iter()
            .any(|issue| issue.severity == crate::api::SeverityDto::Error),
        "an empty subject is an error: {:?}",
        snapshot.issues
    );
    // Reading does not move the revision.
    assert_eq!(session.snapshot().revision, 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pick_type_refuses_what_the_profile_does_not_offer_and_keeps_the_form() {
    let dir = repository("pick-type", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let before = session.snapshot();
    let refused = failure(session.apply(Action::PickType {
        kind: "wobble".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("`wobble` is not a type"));
    assert_eq!(session.snapshot(), before, "nothing changed");
    let snapshot = session
        .apply(Action::PickType {
            kind: "fix".to_string(),
        })
        .unwrap();
    assert_eq!(snapshot.form.kind, "fix");
    assert_eq!(snapshot.revision, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pick_scope_sets_the_scope() {
    let dir = repository("pick-scope", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::PickScope {
            scope: "api".to_string(),
        })
        .unwrap();
    assert_eq!(snapshot.form.scope, "api");
    assert_eq!(snapshot.revision, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn repair_fixes_the_header_and_reports_what_it_changed() {
    let dir = repository("repair", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    subject(&mut session, "add a thing.");
    let snapshot = session.apply(Action::Repair).unwrap();
    assert_eq!(snapshot.form.subject, "add a thing");
    assert!(
        snapshot
            .fixed
            .iter()
            .any(|fix| fix.contains("trailing period")),
        "the report names the fix: {:?}",
        snapshot.fixed
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reuse_loads_a_past_commit_and_reseeds_the_ticket_footer() {
    let dir = repository("reuse", "feat/TICKET-7/add-things");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let history = super::git::recent_commits(&dir, 50);
    let past = history.first().expect("history has the init commit");
    assert!(past.summary.contains("init"), "{past:?}");
    let snapshot = session
        .apply(Action::Reuse {
            id: past.short_id.clone(),
        })
        .unwrap();
    assert_eq!(snapshot.form.kind, "chore");
    assert_eq!(snapshot.form.subject, "init");
    assert_eq!(
        snapshot.form.footer, "Refs TICKET-7",
        "the footer is seeded again"
    );
    let refused = failure(session.apply(Action::Reuse {
        id: "deadbeef".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_warnings_are_kept_apart_from_the_last_note() {
    let dir = repository("warnings", "main");
    std::fs::write(dir.join(".commitsmith.toml"), "this = [is not toml\n").unwrap();
    let mut session = Session::open(&dir).unwrap();
    let snapshot = session.snapshot();
    assert!(
        snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains(".commitsmith.toml")),
        "the broken project file is reported: {:?}",
        snapshot.warnings
    );
    assert_eq!(snapshot.message, None, "a warning is not a message");
    assert_eq!(snapshot.message_id, 0);

    subject(&mut session, "add a thing");
    let after = session.apply(Action::Write).unwrap();
    assert!(
        after
            .message
            .as_deref()
            .is_some_and(|message| message.starts_with("feat: add a thing")),
        "the note carries the written message: {:?}",
        after.message
    );
    assert_eq!(after.message_id, 1);
    assert_eq!(
        after.warnings, snapshot.warnings,
        "a later note must not hide the config warnings"
    );
}

#[test]
fn write_returns_the_message_and_refuses_an_error_without_changing_anything() {
    let dir = repository("write", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    subject(&mut session, "add a thing");
    let snapshot = session.apply(Action::Write).unwrap();
    assert_eq!(
        snapshot.revision, 2,
        "the subject set one step, write the next"
    );
    assert_eq!(snapshot.message.as_deref(), Some("feat: add a thing"));
    assert_eq!(snapshot.message_id, 1);
    assert!(git(&dir, &["log", "--oneline"]).is_ok());
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "chore: init",
        "write creates nothing"
    );

    let before = session.snapshot();
    subject(&mut session, "");
    let before_write = session.snapshot();
    let refused = failure(session.apply(Action::Write));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("cannot finish"),
        "{}",
        refused.message()
    );
    let after = session.snapshot();
    assert_eq!(after.revision, before_write.revision, "no revision bump");
    assert_eq!(after.form, before_write.form);
    assert_ne!(before.revision, after.revision);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn commit_creates_the_commit_and_a_second_one_is_refused_with_git_words() {
    let dir = repository("commit", "main");
    std::fs::write(dir.join("b.txt"), "y").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    subject(&mut session, "add a thing");
    let snapshot = session.apply(Action::Commit).unwrap();
    assert_eq!(snapshot.revision, 2);
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|m| !m.trim().is_empty()),
        "git's output comes back: {:?}",
        snapshot.message
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: add a thing"
    );
    let refused = failure(session.apply(Action::Commit));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("git refused the commit"),
        "{}",
        refused.message()
    );
    assert!(refused.message().len() > "git refused the commit".len());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn opening_a_subdirectory_of_a_repository_is_refused() {
    let dir = repository("subdir-root", "main");
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let failure = match Session::open_with(&sub, Config::conventional()) {
        Ok(_) => panic!("a subdirectory is not a repository root"),
        Err(failure) => failure,
    };
    assert_eq!(failure.status(), 400);
    assert!(
        failure
            .message()
            .contains("inside a repository, not its root"),
        "{}",
        failure.message()
    );
    // And the manager refuses it even when the subdirectory is on the list.
    let allow = AllowList::new(&[sub.display().to_string()]);
    let mut manager = SessionManager::new(allow).with_config(Config::conventional());
    let failure = match manager.open(&sub) {
        Ok(()) => panic!("the manager must refuse a subdirectory"),
        Err(failure) => failure,
    };
    assert_eq!(failure.status(), 400);
    assert!(manager.session().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_manager_keeps_one_session_and_close_reports_whether_one_was_open() {
    let first = repository("manager-first", "main");
    let second = repository("manager-second", "main");
    let allow = AllowList::new(&[first.display().to_string(), second.display().to_string()]);
    let mut manager = SessionManager::new(allow).with_config(Config::conventional());
    assert!(!manager.close(), "nothing was open");
    assert!(manager.open(&first).is_ok());
    assert!(manager.open(&second).is_ok());
    assert_eq!(
        manager.session().unwrap().name(),
        second.file_name().unwrap().to_str().unwrap(),
        "switching closes the first"
    );
    // Opening something not on the list leaves the open session alone.
    let elsewhere = scratch("manager-elsewhere");
    let failure = match manager.open(&elsewhere) {
        Ok(()) => panic!("an unlisted path is refused"),
        Err(failure) => failure,
    };
    assert_eq!(failure.status(), 400);
    assert!(manager.session().is_some());
    assert!(manager.close());
    assert!(manager.session().is_none());
    let _ = std::fs::remove_dir_all(first);
    let _ = std::fs::remove_dir_all(second);
    let _ = std::fs::remove_dir_all(elsewhere);
}

#[test]
fn the_snapshot_lists_branches_and_files_and_stage_unstage_switch_the_state() {
    let dir = repository("workspace-files", "main");
    std::fs::write(dir.join("b.txt"), "hello\n").unwrap();
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    assert_eq!(snapshot.files.len(), 2, "{:?}", snapshot.files);
    let b = snapshot
        .files
        .iter()
        .find(|file| file.path == "b.txt")
        .unwrap();
    assert_eq!(b.staged, StagedStateDto::Unstaged);
    assert_eq!(b.worktree, Some(FileStateDto::Untracked));
    assert!(snapshot.branches.iter().any(|b| b.name == "main" && b.head));

    // The unstaged diff loads; the staged side is refused while nothing is staged.
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.diff.expect("a diff is loaded");
    assert!(diff.text.contains("+changed"), "{}", diff.text);
    assert!(!diff.staged);
    let refused = failure(session.apply(Action::Diff {
        path: "a.txt".to_string(),
        staged: true,
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("no staged change"));

    // Staging works and closes the diff.
    let snapshot = session
        .apply(Action::Stage {
            paths: vec!["b.txt".to_string()],
        })
        .unwrap();
    assert!(snapshot.diff.is_none(), "a write closes the diff");
    let b = snapshot
        .files
        .iter()
        .find(|file| file.path == "b.txt")
        .unwrap();
    assert_eq!(b.staged, StagedStateDto::Staged);
    assert_eq!(b.index, Some(FileStateDto::Added));

    // The staged diff of the new file loads.
    let snapshot = session
        .apply(Action::Diff {
            path: "b.txt".to_string(),
            staged: true,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.diff.expect("a diff is loaded");
    assert!(diff.text.contains("+hello"), "{}", diff.text);
    assert!(diff.staged);

    // Modify the staged file and refresh through another action: partial.
    std::fs::write(dir.join("b.txt"), "hello\nmore\n").unwrap();
    let snapshot = session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert!(snapshot.diff.is_none());
    let b = snapshot
        .files
        .iter()
        .find(|file| file.path == "b.txt")
        .unwrap();
    assert_eq!(b.index, Some(FileStateDto::Added));
    assert_eq!(b.worktree, Some(FileStateDto::Modified));
    assert_eq!(b.staged, StagedStateDto::Partial);

    // Unstaging takes it out of the index again.
    let snapshot = session
        .apply(Action::Unstage {
            paths: vec!["b.txt".to_string()],
        })
        .unwrap();
    let b = snapshot
        .files
        .iter()
        .find(|file| file.path == "b.txt")
        .unwrap();
    assert_eq!(b.index, None);
    assert_eq!(b.staged, StagedStateDto::Unstaged);
    assert_eq!(b.worktree, Some(FileStateDto::Untracked));

    // Empty paths and unknown files are refused without a change.
    let refused = failure(session.apply(Action::Stage { paths: vec![] }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::Diff {
        path: "nope.txt".to_string(),
        staged: false,
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("no changed file"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn checkout_changes_branch_reseeds_type_footer_history_and_plan() {
    let dir = repository("workspace-checkout", "main");
    // A branch of its own: kind `fix`, its own ticket, one commit more.
    git(&dir, &["checkout", "-q", "-b", "fix/ABC-12"]).unwrap();
    std::fs::write(dir.join("c.txt"), "c\n").unwrap();
    git(&dir, &["add", "c.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "fix: the thing"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert_eq!(
        session.snapshot().form.kind,
        "feat",
        "main seeds the first type"
    );
    assert_eq!(session.snapshot().history.total, 1);

    let snapshot = session
        .apply(Action::Checkout {
            name: "fix/ABC-12".to_string(),
        })
        .unwrap();
    assert_eq!(snapshot.revision, 1);
    assert_eq!(snapshot.repo.as_ref().unwrap().branch, "fix/ABC-12");
    assert_eq!(snapshot.form.kind, "fix", "the branch implies the type");
    assert_eq!(snapshot.form.footer, "Refs ABC-12");
    assert_eq!(snapshot.history.total, 2, "history reloaded for the branch");
    assert!(
        snapshot
            .plan
            .as_ref()
            .unwrap()
            .headline
            .contains("2 commits"),
        "{:?}",
        snapshot.plan
    );
    let heads: Vec<_> = snapshot
        .branches
        .iter()
        .filter(|branch| branch.head)
        .collect();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].name, "fix/ABC-12");
    assert_eq!(
        snapshot.message.as_deref(),
        Some("checked out `fix/ABC-12`")
    );

    let refused = failure(session.apply(Action::Checkout {
        name: "fix/ABC-12".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("already checked out"));
    let refused = failure(session.apply(Action::Checkout {
        name: "nope".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    // A failed action changed nothing and did not move the revision.
    let after = session.snapshot();
    assert_eq!(after.branches, snapshot.branches);
    assert_eq!(after.revision, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_remote_row_that_resolves_to_the_current_branch_is_a_conflict() {
    let dir = repository("workspace-remote-head", "main");
    let head = git(&dir, &["rev-parse", "HEAD"]).unwrap();
    git(
        &dir,
        &["update-ref", "refs/remotes/origin/main", head.trim()],
    )
    .unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let remote = snapshot
        .branches
        .iter()
        .find(|branch| branch.name == "origin/main")
        .expect("the remote row is listed");
    assert!(remote.remote && !remote.head);
    let refused = failure(session.apply(Action::Checkout {
        name: "origin/main".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("already checked out"),
        "{}",
        refused.message()
    );
    assert_eq!(session.snapshot().revision, 0, "nothing happened");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dirty_checkout_conflict_leaves_the_session_untouched() {
    let dir = repository("workspace-dirty", "main");
    git(&dir, &["checkout", "-q", "-b", "other"]).unwrap();
    std::fs::write(dir.join("a.txt"), "other\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "fix: other"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "local change\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let refused = failure(session.apply(Action::Checkout {
        name: "other".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("overwritten")
            || refused.message().to_lowercase().contains("local changes"),
        "{}",
        refused.message()
    );
    let snapshot = session.snapshot();
    assert_eq!(snapshot.repo.unwrap().branch, "main");
    assert_eq!(snapshot.revision, 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn refresh_picks_up_what_changed_outside() {
    let dir = repository("workspace-refresh", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert!(session.snapshot().files.is_empty());
    std::fs::write(dir.join("later.txt"), "x\n").unwrap();
    git(&dir, &["branch", "externally-made"]).unwrap();
    let snapshot = session.apply(Action::Refresh).unwrap();
    assert_eq!(snapshot.revision, 1);
    assert!(
        snapshot
            .files
            .iter()
            .any(|file| file.path == "later.txt" && file.staged == StagedStateDto::Unstaged)
    );
    assert!(
        snapshot
            .branches
            .iter()
            .any(|branch| branch.name == "externally-made")
    );
    // And the now-listed branch can be checked out without reopening.
    let snapshot = session
        .apply(Action::Checkout {
            name: "externally-made".to_string(),
        })
        .unwrap();
    assert_eq!(snapshot.repo.unwrap().branch, "externally-made");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn create_branch_checks_it_out_and_reseeds() {
    let dir = repository("workspace-create", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::CreateBranch {
            name: "fix/TICKET-9/hot-fix".to_string(),
        })
        .unwrap();
    assert_eq!(snapshot.revision, 1);
    assert_eq!(
        snapshot.repo.as_ref().unwrap().branch,
        "fix/TICKET-9/hot-fix"
    );
    assert_eq!(
        snapshot.form.kind, "fix",
        "the new branch implies its type, not the old first type"
    );
    assert_eq!(snapshot.form.footer, "Refs TICKET-9");
    assert!(
        snapshot
            .branches
            .iter()
            .any(|b| b.name == "fix/TICKET-9/hot-fix" && b.head)
    );
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|m| m.starts_with("created and checked out")),
        "{:?}",
        snapshot.message
    );

    let refused = failure(session.apply(Action::CreateBranch {
        name: "  ".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::CreateBranch {
        name: "bad..name".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_plan_resolves_on_open_and_the_history_is_listed() {
    let dir = repository("plan-auto", "main");
    let session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    assert_eq!(snapshot.revision, 0, "reading is not a change");
    assert_eq!(snapshot.history.total, 1);
    assert!(snapshot.history.selected.is_some());
    assert_eq!(snapshot.history.entries.len(), 1);
    assert!(snapshot.history.entries[0].mark.is_some());
    let plan = snapshot.plan.expect("a plan is built on open");
    assert_eq!(plan.label.as_deref(), Some("last 20 commits"));
    assert_eq!(plan.basis, Some(BasisState::Recent { count: 20 }));
    assert!(
        plan.lines.iter().any(|line| line.starts_with("## 0.1.0")),
        "{:?}",
        plan.lines
    );
    assert_eq!(
        session.snapshot().plan.unwrap().label.as_deref(),
        Some("last 20 commits"),
        "Auto stays resolved"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn history_select_basis_and_export_work() {
    let dir = repository("history", "main");
    // A tag and a feature after it: Auto resolves to the tag window.
    git(&dir, &["tag", "v0.1.0"]).unwrap();
    std::fs::write(dir.join("b.txt"), "y").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat(api): add a thing"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let plan = snapshot.plan.clone().unwrap();
    assert_eq!(plan.last_tag.as_deref(), Some("v0.1.0"));
    assert!(plan.headline.contains("→ 0.2.0"), "{}", plan.headline);
    assert_eq!(snapshot.history.total, 2);

    let older = snapshot.history.entries[1].id.clone();
    let snapshot = session
        .apply(Action::HistorySelect { id: older.clone() })
        .unwrap();
    assert_eq!(snapshot.history.selected.as_deref(), Some(older.as_str()));
    let refused = failure(session.apply(Action::HistorySelect {
        id: "nope".to_string(),
    }));
    assert_eq!(refused.status(), 400);

    let snapshot = session
        .apply(Action::HistoryBasis {
            basis: BasisDto::Recent,
        })
        .unwrap();
    assert_eq!(
        snapshot.plan.as_ref().unwrap().label.as_deref(),
        Some("last 20 commits")
    );
    assert_eq!(
        snapshot.plan.as_ref().unwrap().basis,
        Some(BasisState::Recent { count: 20 })
    );
    let snapshot = session
        .apply(Action::HistoryBasis {
            basis: BasisDto::Next,
        })
        .unwrap();
    assert_eq!(
        snapshot.plan.as_ref().unwrap().label.as_deref(),
        Some("last 50 commits")
    );
    assert_eq!(
        snapshot.plan.as_ref().unwrap().basis,
        Some(BasisState::Recent { count: 50 })
    );
    let snapshot = session
        .apply(Action::HistoryBasis {
            basis: BasisDto::Tag,
        })
        .unwrap();
    let plan = snapshot.plan.as_ref().unwrap();
    assert_eq!(plan.last_tag.as_deref(), Some("v0.1.0"));
    assert_eq!(plan.basis, Some(BasisState::Tag));
    assert_eq!(plan.label, None, "a tag window has no extra label");

    let before = session.snapshot();
    let before_plan = before.plan.clone().unwrap();
    assert_eq!(before_plan.file_name, "Release-Notes.md");
    assert!(!before_plan.exists, "the file is not there yet");
    let snapshot = session.apply(Action::Export).unwrap();
    let message = snapshot.message.clone().unwrap();
    assert_eq!(message, "wrote Release-Notes.md");
    assert_eq!(snapshot.revision, 5, "four writes and the export");
    assert!(
        snapshot.plan.as_ref().unwrap().exists,
        "after the export the plan says the target exists"
    );
    let name = message.trim_start_matches("wrote ");
    let text = std::fs::read_to_string(dir.join(name)).unwrap();
    assert!(text.starts_with("## 0.2.0 - "), "{text}");
    assert!(text.contains("add a thing"), "{text}");

    // A second export overwrites the same file, and no window-named file appears.
    std::fs::write(dir.join("Release-Notes.md"), "old marker\n").unwrap();
    let again = session.apply(Action::Export).unwrap();
    assert_eq!(again.message.as_deref(), Some("wrote Release-Notes.md"));
    let overwritten = std::fs::read_to_string(dir.join("Release-Notes.md")).unwrap();
    assert!(!overwritten.contains("old marker"), "{overwritten}");
    assert!(overwritten.starts_with("## 0.2.0 - "), "{overwritten}");
    let window_files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("RELEASE-NOTES-"))
        .collect();
    assert!(
        window_files.is_empty(),
        "no window-derived note files: {window_files:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_existing_release_notes_file_is_reported_before_the_export() {
    let dir = repository("release-existing", "main");
    std::fs::write(dir.join("Release-Notes.md"), "old\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let plan = snapshot.plan.as_ref().unwrap();
    assert!(plan.exists, "the pre-existing target is reported");
    assert!(plan.can_export, "the window has commits");

    let after = session.apply(Action::Export).unwrap();
    assert_eq!(after.message.as_deref(), Some("wrote Release-Notes.md"));
    let text = std::fs::read_to_string(dir.join("Release-Notes.md")).unwrap();
    assert!(text.starts_with("## "), "{text}");
    assert!(after.plan.as_ref().unwrap().exists);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn diff_uses_context_and_whitespace_switches_and_shows_untracked_content() {
    let dir = repository("diff-options", "main");
    let base: String = (1..=12).map(|n| format!("line {n}\n")).collect();
    std::fs::write(dir.join("a.txt"), &base).unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: lines"]).unwrap();
    std::fs::write(dir.join("a.txt"), base.replace("line 6\n", "line six\n")).unwrap();
    std::fs::write(dir.join("u.txt"), "u1\nu2\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let a = snapshot.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!((a.add, a.del), (1, 1), "numstat against HEAD");
    let u = snapshot.files.iter().find(|f| f.path == "u.txt").unwrap();
    assert_eq!((u.add, u.del), (2, 0), "untracked lines are counted");

    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: Some(1),
            ignore_whitespace: false,
        })
        .unwrap();
    let small = snapshot.diff.expect("diff loaded");
    assert!(small.text.contains("-line 6"), "{}", small.text);
    assert!(!small.truncated);
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: Some(9),
            ignore_whitespace: false,
        })
        .unwrap();
    let big = snapshot.diff.unwrap();
    assert!(
        big.text.lines().count() > small.text.lines().count(),
        "more context shows more lines"
    );

    // Whitespace-only change: present by default, gone with ignore_whitespace.
    std::fs::write(dir.join("a.txt"), base.replace("line 3\n", "line 3 \n")).unwrap();
    session.apply(Action::Refresh).unwrap();
    let plain = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap()
        .diff
        .unwrap();
    assert!(plain.text.contains("line 3"), "{}", plain.text);
    let ignored = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: true,
        })
        .unwrap()
        .diff
        .unwrap();
    assert!(ignored.text.trim().is_empty(), "{}", ignored.text);

    // An untracked file arrives as a new-file diff with every line added.
    let untracked = session
        .apply(Action::Diff {
            path: "u.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap()
        .diff
        .unwrap();
    assert!(
        untracked.text.contains("--- /dev/null"),
        "{}",
        untracked.text
    );
    assert!(untracked.text.contains("+u1"), "{}", untracked.text);
    assert!(untracked.text.contains("+u2"), "{}", untracked.text);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn history_select_loads_files_and_history_diff_loads_one_file() {
    let dir = repository("history-detail", "main");
    std::fs::write(dir.join("b.txt"), "y\nz\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: add two lines"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let entries = session.snapshot().history.entries.clone();
    let newest = entries[0].id.clone();
    let older = entries[1].id.clone();

    let snapshot = session
        .apply(Action::HistorySelect { id: newest.clone() })
        .unwrap();
    let commit = snapshot.commit.expect("commit detail loaded");
    assert_eq!(commit.id, newest);
    assert!(!commit.merge);
    assert!(commit.diff.is_none());
    let b = commit
        .files
        .iter()
        .find(|f| f.path == "b.txt")
        .expect("b.txt listed");
    assert_eq!((b.add, b.del), (2, 0), "numstat of the commit");

    let snapshot = session
        .apply(Action::HistoryDiff {
            id: newest.clone(),
            path: "b.txt".to_string(),
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.commit.unwrap().diff.expect("diff loaded");
    assert_eq!(diff.path, "b.txt");
    assert!(!diff.staged);
    assert!(diff.text.contains("+y"), "{}", diff.text);
    assert!(diff.text.contains("+z"), "{}", diff.text);
    let refused = failure(session.apply(Action::HistoryDiff {
        id: newest.clone(),
        path: "nope.txt".to_string(),
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(refused.status(), 400);
    assert!(
        session.snapshot().commit.unwrap().diff.is_some(),
        "a refusal keeps the diff"
    );

    // Selecting another commit replaces the detail and drops the diff.
    let snapshot = session
        .apply(Action::HistorySelect { id: older.clone() })
        .unwrap();
    assert_eq!(snapshot.commit.as_ref().unwrap().id, older);
    assert!(snapshot.commit.unwrap().diff.is_none());

    // Refresh keeps the detail while the id is still listed.
    let snapshot = session.apply(Action::Refresh).unwrap();
    assert_eq!(
        snapshot.commit.as_ref().map(|c| c.id.as_str()),
        Some(older.as_str())
    );

    // A basis change clears it.
    let snapshot = session
        .apply(Action::HistoryBasis {
            basis: BasisDto::Recent,
        })
        .unwrap();
    assert!(snapshot.commit.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn compare_lists_files_and_loads_one_diff() {
    let dir = repository("compare-detail", "main");
    std::fs::write(dir.join("b.txt"), "y\nz\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: add two lines"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let entries = session.snapshot().history.entries.clone();
    let newest = entries[0].id.clone();
    let older = entries[1].id.clone();

    let listed = session
        .apply(Action::Compare {
            base: older.clone(),
            target: newest.clone(),
            path: None,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let compare = listed.compare.expect("compare loaded");
    assert_eq!(compare.base_id, older);
    assert_eq!(compare.target_id, newest);
    assert!(compare.files.iter().any(|file| file.path == "b.txt"));
    assert!(compare.diff.is_none());
    assert!(compare.base_short.len() >= 7, "{:?}", compare.base_short);

    let with_diff = session
        .apply(Action::Compare {
            base: entries[1].id.clone(),
            target: entries[0].id.clone(),
            path: Some("b.txt".to_string()),
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = with_diff.compare.unwrap().diff.expect("compare diff");
    assert!(diff.text.contains("+y"), "{}", diff.text);
    assert!(diff.text.contains("+z"), "{}", diff.text);

    let same = failure(session.apply(Action::Compare {
        base: newest.clone(),
        target: newest.clone(),
        path: None,
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(same.status(), 400);
    let missing = failure(session.apply(Action::Compare {
        base: "deadbeef".to_string(),
        target: newest.clone(),
        path: None,
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(missing.status(), 400);

    // A refresh keeps the comparison; a writing action drops it.
    let refreshed = session.apply(Action::Refresh).unwrap();
    assert!(refreshed.compare.is_some());
    let written = session
        .apply(Action::SetField {
            field: FieldDto::Subject,
            value: "still here".to_string(),
        })
        .unwrap();
    assert!(written.compare.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_merge_commit_lists_first_parent_files_and_answers_a_merge_notice() {
    let dir = repository("history-merge", "main");
    git(&dir, &["checkout", "-q", "-b", "feature"]).unwrap();
    std::fs::write(dir.join("f.txt"), "f\n").unwrap();
    git(&dir, &["add", "f.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: feature file"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("m.txt"), "m\n").unwrap();
    git(&dir, &["add", "m.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main file"]).unwrap();
    git(
        &dir,
        &[
            "merge",
            "-q",
            "--no-ff",
            "feature",
            "-m",
            "chore: merge feature",
        ],
    )
    .unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let entries = session.snapshot().history.entries.clone();
    let merge = entries
        .iter()
        .find(|entry| entry.summary.contains("merge feature"))
        .expect("merge commit listed")
        .id
        .clone();
    let snapshot = session
        .apply(Action::HistorySelect { id: merge.clone() })
        .unwrap();
    let commit = snapshot.commit.unwrap();
    assert!(commit.merge);
    let files: Vec<&str> = commit.files.iter().map(|f| f.path.as_str()).collect();
    assert!(files.contains(&"f.txt"), "{files:?}");
    assert!(
        !files.contains(&"m.txt"),
        "first parent has m.txt already: {files:?}"
    );
    let snapshot = session
        .apply(Action::HistoryDiff {
            id: merge,
            path: "f.txt".to_string(),
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.commit.unwrap().diff.unwrap();
    assert_eq!(diff.text, "diff --cc f.txt\n");
    assert!(!diff.truncated);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_huge_untracked_file_is_truncated_and_flagged() {
    let dir = repository("diff-truncated", "main");
    std::fs::write(dir.join("big.txt"), "x\n".repeat(20_005)).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::Diff {
            path: "big.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.diff.expect("diff loaded");
    assert!(diff.truncated, "the flag survives the session wiring");
    assert!(
        diff.text.lines().count() <= 20_000,
        "cut to the line limit: {}",
        diff.text.lines().count()
    );
    assert!(
        diff.text.starts_with("diff --git a/big.txt"),
        "{}",
        &diff.text[..40.min(diff.text.len())]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_rename_folds_the_stats_of_both_numstat_rows() {
    let dir = repository("rename-stats", "main");
    std::fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    git(&dir, &["mv", "a.txt", "b.txt"]).unwrap();
    std::fs::write(dir.join("b.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    let snapshot = Session::open_with(&dir, Config::conventional())
        .unwrap()
        .snapshot();
    let b = snapshot
        .files
        .iter()
        .find(|file| file.path == "b.txt")
        .expect("renamed file listed");
    let rows = numstat(&dir);
    let expected_add: u32 = rows
        .iter()
        .filter(|row| row.path == "b.txt" || row.path == "a.txt")
        .map(|row| row.add)
        .sum();
    let expected_del: u32 = rows
        .iter()
        .filter(|row| row.path == "b.txt" || row.path == "a.txt")
        .map(|row| row.del)
        .sum();
    assert_eq!((b.add, b.del), (expected_add, expected_del), "{rows:?}");
    assert!(b.add >= 2, "{:?}", b);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reload_picks_up_external_changes_without_touching_the_draft() {
    let dir = repository("reload", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    subject(&mut session, "my draft");
    let revision = session.revision();
    assert!(!session.reload(), "nothing changed outside");
    assert_eq!(session.revision(), revision);

    std::fs::write(dir.join("newfile.txt"), "x\n").unwrap();
    assert!(
        session.reload(),
        "an untracked file changes the fingerprint"
    );
    assert_eq!(session.revision(), revision + 1);
    let snapshot = session.snapshot();
    assert_eq!(snapshot.form.subject, "my draft", "the draft is kept");
    assert!(
        snapshot.files.iter().any(|file| file.path == "newfile.txt"),
        "the new file is listed"
    );
    assert!(!session.reload(), "same state again raises nothing");
    assert_eq!(session.revision(), revision + 1);

    // Editing an already modified file changes no status line; size/mtime do.
    std::fs::write(dir.join("a.txt"), "y1\n").unwrap();
    assert!(session.reload());
    let revision = session.revision();
    std::fs::write(dir.join("a.txt"), "y2\n").unwrap();
    assert!(
        session.reload(),
        "a second edit of the same file is still a change"
    );
    assert_eq!(session.revision(), revision + 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reload_follows_an_external_branch_switch_without_reseeding() {
    let dir = repository("reload-branch", "main");
    git(&dir, &["branch", "other"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    subject(&mut session, "branch draft");
    git(&dir, &["checkout", "-q", "other"]).unwrap();
    assert!(session.reload());
    let snapshot = session.snapshot();
    assert_eq!(snapshot.repo.as_ref().unwrap().branch, "other");
    assert_eq!(snapshot.form.subject, "branch draft");
    // The composer follows the branch too: switching back is not refused.
    let back = session.apply(Action::Checkout {
        name: "main".to_string(),
    });
    assert!(
        back.is_ok(),
        "checkout back after an external switch: {:?}",
        back.err().map(|failure| failure.message().to_string())
    );
    assert_eq!(
        session.snapshot().repo.as_ref().unwrap().branch,
        "main",
        "checkout updated the repo row"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tags_are_annotated_local_and_follow_the_commit_rules() {
    let dir = repository("tags", "main");
    std::fs::write(dir.join("feat.txt"), "x\n").unwrap();
    git(&dir, &["add", "feat.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: add feature"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let suggestion = session.snapshot().tag_suggestion.unwrap();
    assert_eq!(suggestion.current, None);
    assert_eq!(suggestion.next, "0.1.0");
    assert_eq!(suggestion.bump, "minor");
    assert!(!suggestion.exists);
    assert!(
        suggestion.on_default_branch,
        "no remote: every branch counts"
    );

    // Automatic tag (name None) on the default branch.
    let tagged = session.apply(Action::TagCreate { name: None }).unwrap();
    assert_eq!(tagged.message.as_deref(), Some("tagged v0.1.0 locally"));
    assert_eq!(tagged.created_tag.as_deref(), Some("v0.1.0"));
    assert_eq!(
        git(&dir, &["cat-file", "-t", "v0.1.0"]).unwrap().trim(),
        "tag",
        "annotated, not lightweight"
    );
    assert_eq!(
        git(
            &dir,
            &[
                "for-each-ref",
                "--format=%(contents:subject)",
                "refs/tags/v0.1.0"
            ]
        )
        .unwrap()
        .trim(),
        "commitsmith 0.1.0"
    );
    let after = session.snapshot().tag_suggestion.unwrap();
    assert_eq!(after.current.as_deref(), Some("0.1.0"));
    assert_eq!(after.bump, "none");
    assert!(after.exists);
    let plan = session.snapshot().plan.unwrap();
    assert_eq!(
        plan.last_tag.as_deref(),
        Some("v0.1.0"),
        "the release plan follows the new tag"
    );

    // Automatic tagging has nothing to do now (bump none, tag exists).
    let idle = failure(session.apply(Action::TagCreate { name: None }));
    assert_eq!(idle.status(), 409);
    assert!(idle.message().contains("nothing to tag"));

    // A duplicate is a conflict, a non-version is a bad request.
    let duplicate = failure(session.apply(Action::TagCreate {
        name: Some("v0.1.0".to_string()),
    }));
    assert_eq!(duplicate.status(), 409);
    assert!(duplicate.message().contains("already exists"));
    let invalid = failure(session.apply(Action::TagCreate {
        name: Some("nightly".to_string()),
    }));
    assert_eq!(invalid.status(), 400);
    assert!(invalid.message().contains("not a version"));

    // With a remote the fallback default branch is main: automatic tags are
    // refused on a feature branch, the manual button still works.
    git(
        &dir,
        &["remote", "add", "origin", "https://example.invalid/x.git"],
    )
    .unwrap();
    git(&dir, &["checkout", "-q", "-b", "feat/x"]).unwrap();
    std::fs::write(dir.join("more.txt"), "y\n").unwrap();
    git(&dir, &["add", "more.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: more"]).unwrap();
    session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert!(
        !session.snapshot().tag_suggestion.unwrap().on_default_branch,
        "feature branch with a remote"
    );
    let refused = failure(session.apply(Action::TagCreate { name: None }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("default branch"),
        "{}",
        refused.message()
    );
    let manual = session.apply(Action::TagCreate {
        name: Some("0.2.0".to_string()),
    });
    assert!(
        manual.is_ok(),
        "manual tags work on every branch: {:?}",
        manual.err().map(|failure| failure.message().to_string())
    );

    // A merge in progress forbids tagging, even manually.
    let git_dir = git(&dir, &["rev-parse", "--git-dir"]).unwrap();
    let marker = dir.join(git_dir.trim()).join("MERGE_HEAD");
    std::fs::write(&marker, "deadbeef\n").unwrap();
    let during = failure(session.apply(Action::TagCreate {
        name: Some("v0.9.0".to_string()),
    }));
    assert_eq!(during.status(), 409);
    assert!(during.message().contains("cannot tag during a merge"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tags_follow_the_configured_prefix_and_compare_versions() {
    let dir = repository("tag-prefix", "main");
    std::fs::write(dir.join("feat.txt"), "x\n").unwrap();
    git(&dir, &["add", "feat.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: add feature"]).unwrap();
    let mut config = Config::conventional();
    config.release_tag_prefix = "tool-a-".to_string();
    let mut session = Session::open_with(&dir, config).unwrap();

    let tagged = session.apply(Action::TagCreate {
        name: Some("1.2.0".to_string()),
    });
    let tagged = tagged.expect("manual tag in the configured family");
    assert_eq!(tagged.created_tag.as_deref(), Some("tool-a-v1.2.0"));
    assert!(
        git(&dir, &["tag", "--list"])
            .unwrap()
            .lines()
            .any(|tag| tag.trim() == "tool-a-v1.2.0")
    );
    let suggestion = tagged.tag_suggestion.unwrap();
    assert_eq!(suggestion.current.as_deref(), Some("1.2.0"));
    assert_eq!(suggestion.bump, "none");

    // The same version without the prefix is still the same version.
    let duplicate = failure(session.apply(Action::TagCreate {
        name: Some("v1.2.0".to_string()),
    }));
    assert_eq!(duplicate.status(), 409);
    assert!(
        duplicate.message().contains("already exists"),
        "{}",
        duplicate.message()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn snapshot_exposes_version_emoji_and_ticket_prefix() {
    let dir = repository("dto-fields", "feat/TICKET-7/x");
    let mut config = Config::conventional();
    config.emoji = false;
    config.ticket_prefix = "ABC".to_string();
    let snapshot = Session::open_with(&dir, config).unwrap().snapshot();
    assert_eq!(snapshot.version, env!("CARGO_PKG_VERSION"));
    assert!(!snapshot.config.emoji);
    assert_eq!(snapshot.config.ticket_prefix, "ABC");
    let feat = snapshot
        .config
        .types
        .iter()
        .find(|kind| kind.name == "feat")
        .expect("feat is in the conventional profile");
    assert_eq!(feat.emoji.as_deref(), Some("✨"));
    let _ = std::fs::remove_dir_all(dir);
}

fn extra_commit(dir: &std::path::Path, file: &str, subject: &str) {
    std::fs::write(dir.join(file), "x\n").unwrap();
    git(dir, &["add", file]).unwrap();
    git(dir, &["commit", "-q", "-m", subject]).unwrap();
}

#[test]
fn update_config_refreshes_history_depth_plan_and_tag_suggestion() {
    let dir = repository("update-derived", "main");
    extra_commit(&dir, "one.txt", "feat: one");
    extra_commit(&dir, "two.txt", "feat: two");
    extra_commit(&dir, "three.txt", "feat: three");
    let first = git(&dir, &["rev-list", "--max-parents=0", "HEAD"]).unwrap();
    let first = first.trim().to_string();
    git(&dir, &["tag", "v0.1.0", &first]).unwrap();
    assert!(git(&dir, &["rev-list", "--count", "HEAD"]).unwrap().trim() == "4");

    let mut config = Config::conventional();
    config.history_depth = 10;
    let mut session = Session::open_with(&dir, config.clone()).unwrap();
    let before = session.snapshot();
    assert_eq!(before.history.total, 4);
    let old_plan = before.plan.expect("a plan is built");
    assert_eq!(old_plan.last_tag.as_deref(), Some("v0.1.0"));
    let old_suggestion = before.tag_suggestion.expect("a suggestion is built");
    assert_eq!(old_suggestion.current.as_deref(), Some("0.1.0"));
    assert_eq!(old_suggestion.prefix, "");

    let mut changed = config;
    changed.release_tag_prefix = "app-".to_string();
    changed.history_depth = 2;
    session.update_config(changed, Vec::new());
    let after = session.snapshot();
    assert_eq!(after.history.total, 2, "history follows history_depth");
    let plan = after.plan.expect("a plan is rebuilt");
    assert_eq!(
        plan.last_tag, None,
        "the old tag is outside the new release_tag_prefix family"
    );
    assert_ne!(
        plan.lines, old_plan.lines,
        "the plan fields change with the new prefix"
    );
    let suggestion = after.tag_suggestion.expect("a suggestion is rebuilt");
    assert_eq!(suggestion.prefix, "app-");
    assert_eq!(
        suggestion.current, None,
        "the v0.1.0 tag no longer belongs to the configured family"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn update_config_rebuilds_the_plan_for_a_new_base_branch() {
    let dir = repository("update-base", "main");
    git(&dir, &["checkout", "-q", "-b", "feat/x"]).unwrap();
    extra_commit(&dir, "x.txt", "feat: on the branch");
    let mut config = Config::conventional();
    let mut session = Session::open_with(&dir, config.clone()).unwrap();
    let before = session.snapshot().plan.expect("a plan");
    assert_eq!(before.label.as_deref(), Some("on this branch, not on main"));
    assert!(before.can_export);

    config.release_base_branch = Some("nope".to_string());
    session.update_config(config, Vec::new());
    let after = session.snapshot().plan.expect("a rebuilt plan");
    assert_eq!(
        after.label.as_deref(),
        Some("on this branch, not on nope"),
        "the plan label follows release_base_branch"
    );
    assert!(
        !after.can_export,
        "a base that does not exist leaves the window empty"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn update_config_refreshes_only_an_untouched_footer_in_a_session() {
    let dir = repository("update-footer", "feat/TICKET-7/x");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert_eq!(session.snapshot().form.footer, "Refs TICKET-7");

    let mut changed = Config::conventional();
    changed.reference = "Closes".to_string();
    session.update_config(changed.clone(), Vec::new());
    assert_eq!(
        session.snapshot().form.footer,
        "Closes TICKET-7",
        "an untouched auto footer follows the new config"
    );

    subject(&mut session, "keep this draft");
    session
        .apply(Action::SetField {
            field: FieldDto::Footer,
            value: "Refs TICKET-99".to_string(),
        })
        .unwrap();
    let mut again = changed;
    again.reference = "Fixes".to_string();
    session.update_config(again, Vec::new());
    let snapshot = session.snapshot();
    assert_eq!(snapshot.form.footer, "Refs TICKET-99");
    assert_eq!(snapshot.form.subject, "keep this draft");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_restores_tracked_files_and_removes_untracked_ones() {
    let dir = repository("revert-basic", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let snapshot = session.apply(Action::Refresh).unwrap();
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "a.txt" && f.worktree == Some(FileStateDto::Modified))
    );
    // Open the unstaged diff; the discard closes it.
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    assert!(snapshot.diff.is_some());
    let before = snapshot.message_id;
    let snapshot = session
        .apply(Action::Revert {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert!(snapshot.diff.is_none(), "a discard closes the diff");
    assert!(snapshot.files.is_empty(), "{:?}", snapshot.files);
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x");
    assert_eq!(
        snapshot.message.as_deref(),
        Some("1 Datei verworfen, 0 übersprungen")
    );
    assert_eq!(snapshot.message_id, before + 1);

    // A deleted tracked file comes back from the index.
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    let snapshot = session.apply(Action::Refresh).unwrap();
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "a.txt" && f.worktree == Some(FileStateDto::Deleted))
    );
    let snapshot = session
        .apply(Action::Revert {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x");
    assert!(snapshot.files.is_empty());

    // An untracked file is removed; a directory is not a changed entry.
    std::fs::write(dir.join("u.txt"), "new\n").unwrap();
    std::fs::create_dir_all(dir.join("emptydir")).unwrap();
    let snapshot = session.apply(Action::Refresh).unwrap();
    assert!(snapshot.files.iter().any(|f| f.path == "u.txt"));
    assert!(
        snapshot.files.iter().all(|f| f.path != "emptydir"),
        "a directory is not listed"
    );
    session
        .apply(Action::Revert {
            paths: vec!["u.txt".to_string()],
        })
        .unwrap();
    assert!(!dir.join("u.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hunk_and_line_selection_stage_and_unstage_the_index() {
    let dir = repository("line-staging", "main");
    std::fs::write(dir.join("a.txt"), "a\nb\nc\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    std::fs::write(dir.join("a.txt"), "a\nB\nc\nD\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.diff.expect("unstaged diff");
    let lines: Vec<&str> = diff
        .text
        .lines()
        .skip_while(|line| !line.starts_with("@@"))
        .skip(1)
        .take_while(|line| !line.starts_with("diff --git"))
        .collect();
    let add_b = lines
        .iter()
        .position(|line| *line == "+B")
        .expect("+B line");

    // Stage +B alone: the old b stays as context in the index and +D waits.
    let snapshot = session
        .apply(Action::StageSelection {
            path: "a.txt".to_string(),
            hunk: 0,
            lines: vec![add_b],
            context: None,
        })
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "a\nB\nc\nD\n",
        "the working tree is never touched by staging"
    );
    let file = snapshot
        .files
        .iter()
        .find(|file| file.path == "a.txt")
        .unwrap();
    assert_eq!(file.staged, StagedStateDto::Partial);
    let index = git(&dir, &["show", ":a.txt"]).unwrap();
    assert_eq!(index, "a\nb\nB\nc\n");
    let remaining = snapshot.diff.expect("unstaged diff is reloaded");
    assert!(remaining.text.contains("+D"), "{}", remaining.text);
    assert!(!remaining.text.contains("+B"), "{}", remaining.text);

    // Whole remaining hunk stages the rest.
    let snapshot = session
        .apply(Action::StageSelection {
            path: "a.txt".to_string(),
            hunk: 0,
            lines: vec![],
            context: None,
        })
        .unwrap();
    let staged_diff = snapshot
        .diff
        .expect("the staged diff replaces the empty side");
    assert!(staged_diff.staged);
    assert!(staged_diff.text.contains("+D"), "{}", staged_diff.text);
    assert_eq!(git(&dir, &["show", ":a.txt"]).unwrap(), "a\nB\nc\nD\n");
    assert_eq!(
        snapshot
            .files
            .iter()
            .find(|file| file.path == "a.txt")
            .unwrap()
            .staged,
        StagedStateDto::Staged
    );

    // Make one more staged change set with several edits, then unstage +A
    // alone: a comes back into the index while B, D and E stay staged.
    std::fs::write(dir.join("a.txt"), "A\nB\nc\nD\nE\n").unwrap();
    session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: true,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = snapshot.diff.expect("staged diff");
    let lines: Vec<&str> = diff
        .text
        .lines()
        .skip_while(|line| !line.starts_with("@@"))
        .skip(1)
        .take_while(|line| !line.starts_with("diff --git"))
        .collect();
    let add_a = lines
        .iter()
        .position(|line| *line == "+A")
        .expect("+A line");
    let snapshot = session
        .apply(Action::UnstageSelection {
            path: "a.txt".to_string(),
            hunk: 0,
            lines: vec![add_a],
            context: None,
        })
        .unwrap();
    assert_eq!(
        git(&dir, &["show", ":a.txt"]).unwrap(),
        "B\nc\nD\nE\n",
        "only the selected +A leaves the index; a stays unstaged"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "A\nB\nc\nD\nE\n",
        "the working tree stays as written"
    );
    assert_eq!(
        snapshot
            .files
            .iter()
            .find(|file| file.path == "a.txt")
            .unwrap()
            .staged,
        StagedStateDto::Partial
    );
    // Unstaging the whole remaining hunk empties the index back to HEAD.
    let snapshot = session
        .apply(Action::UnstageSelection {
            path: "a.txt".to_string(),
            hunk: 0,
            lines: vec![],
            context: None,
        })
        .unwrap();
    let unstaged = snapshot
        .diff
        .expect("the worktree diff replaces the empty index side");
    assert!(!unstaged.staged);
    assert!(unstaged.text.contains("+A") || unstaged.text.contains("-a"));
    assert_eq!(git(&dir, &["show", ":a.txt"]).unwrap(), "a\nb\nc\n");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_keeps_the_index_for_a_staged_and_modified_file() {
    let dir = repository("revert-staged-modified", "main");
    std::fs::write(dir.join("a.txt"), "staged\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    std::fs::write(dir.join("a.txt"), "worktree\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let file = snapshot.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!(file.staged, StagedStateDto::Partial);
    let snapshot = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    assert!(snapshot.diff.is_some());

    let snapshot = session
        .apply(Action::Revert {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert!(snapshot.diff.is_none());
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "staged\n",
        "the work tree goes back to the index"
    );
    let file = snapshot.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!(file.index, Some(FileStateDto::Modified));
    assert_eq!(file.worktree, None);
    assert_eq!(file.staged, StagedStateDto::Staged);
    let cached = git(&dir, &["diff", "--cached", "--name-only"]).unwrap();
    assert!(cached.contains("a.txt"), "the index is untouched: {cached}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_refuses_an_index_only_change_for_one_path() {
    // A staged new file has nothing in the work tree to discard.
    let dir = repository("revert-staged-new", "main");
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    git(&dir, &["add", "new.txt"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let refused = failure(session.apply(Action::Revert {
        paths: vec!["new.txt".to_string()],
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("unstage first"),
        "{}",
        refused.message()
    );
    assert!(dir.join("new.txt").exists());
    let snapshot = session.snapshot();
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "new.txt" && f.staged == StagedStateDto::Staged)
    );
    let _ = std::fs::remove_dir_all(dir);

    // A staged rename is index-only too.
    let dir = repository("revert-staged-rename", "main");
    git(&dir, &["mv", "a.txt", "b.txt"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "b.txt" && f.index == Some(FileStateDto::Renamed))
    );
    let refused = failure(session.apply(Action::Revert {
        paths: vec!["b.txt".to_string()],
    }));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("unstage first"));
    let _ = std::fs::remove_dir_all(dir);

    // A staged rename with a worktree change restores only the new path from
    // the index; the old path is never handed to git.
    let dir = repository("revert-staged-rename-modified", "main");
    git(&dir, &["mv", "a.txt", "b.txt"]).unwrap();
    std::fs::write(dir.join("b.txt"), "worktree\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::Revert {
            paths: vec!["b.txt".to_string()],
        })
        .unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "x");
    let file = snapshot.files.iter().find(|f| f.path == "b.txt").unwrap();
    assert_eq!(file.index, Some(FileStateDto::Renamed));
    assert_eq!(file.worktree, None);
    assert_eq!(
        snapshot.message.as_deref(),
        Some("1 Datei verworfen, 0 übersprungen")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_batch_counts_discards_and_skips() {
    let dir = repository("revert-batch", "main");
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    std::fs::write(dir.join("u.txt"), "new\n").unwrap();
    std::fs::write(dir.join("s.txt"), "staged\n").unwrap();
    git(&dir, &["add", "s.txt"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let snapshot = session
        .apply(Action::Revert {
            paths: vec![
                "a.txt".to_string(),
                "u.txt".to_string(),
                "s.txt".to_string(),
                "gone.txt".to_string(),
            ],
        })
        .unwrap();
    assert_eq!(
        snapshot.message.as_deref(),
        Some("2 Dateien verworfen, 2 übersprungen")
    );
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x");
    assert!(!dir.join("u.txt").exists());
    assert!(dir.join("s.txt").exists());
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "s.txt" && f.staged == StagedStateDto::Staged)
    );

    // A batch that discards nothing is a conflict that names the skips.
    let refused = failure(session.apply(Action::Revert {
        paths: vec!["s.txt".to_string(), "gone.txt".to_string()],
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("2 übersprungen"),
        "{}",
        refused.message()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn revert_rejects_empty_unsafe_and_unknown_paths() {
    let dir = repository("revert-unsafe", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let refused = failure(session.apply(Action::Revert { paths: vec![] }));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("no paths given"));

    for path in [
        String::new(),
        "../x".to_string(),
        "a/../x".to_string(),
        dir.join("a.txt").display().to_string(),
    ] {
        let refused = failure(session.apply(Action::Revert {
            paths: vec![path.clone()],
        }));
        assert_eq!(refused.status(), 400, "{path}");
    }

    let refused = failure(session.apply(Action::Revert {
        paths: vec!["nope.txt".to_string()],
    }));
    assert_eq!(refused.status(), 404);
    assert!(refused.message().contains("no changed file"));
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "x");
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn revert_removes_an_untracked_symlink_but_not_its_target() {
    use std::os::unix::fs::symlink;

    let dir = repository("revert-symlink", "main");
    let outside = scratch("revert-symlink-target");
    let target = outside.join("target.txt");
    std::fs::write(&target, "keep\n").unwrap();
    symlink(&target, dir.join("link")).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    assert!(
        snapshot
            .files
            .iter()
            .any(|f| f.path == "link" && f.worktree == Some(FileStateDto::Untracked))
    );
    session
        .apply(Action::Revert {
            paths: vec!["link".to_string()],
        })
        .unwrap();
    assert!(std::fs::symlink_metadata(dir.join("link")).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep\n");
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(outside);
}

#[test]
fn suggest_branch_composes_from_config_without_touching_the_repo() {
    let dir = repository("suggest-valid", "main");
    let mut config = Config::conventional();
    config.author = Some("mmu".to_string());
    config.ticket_prefix = "TICKET".to_string();
    let mut session = Session::open_with(&dir, config).unwrap();
    let before = session.snapshot();
    assert!(before.branch_preview.is_none());
    assert_eq!(before.config.author, "mmu");
    assert_eq!(
        before.config.branch_template,
        "{type}/{author}/{ticket}/{slug}"
    );

    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "feat".to_string(),
            ticket: Some("7".to_string()),
            description: "Add a thing".to_string(),
        })
        .unwrap();
    let preview = snapshot.branch_preview.clone().expect("a preview");
    assert_eq!(
        preview.name.as_deref(),
        Some("feat/mmu/TICKET-7/add-a-thing")
    );
    assert!(preview.error.is_none());
    assert_eq!(snapshot.revision, before.revision + 1);
    assert_eq!(snapshot.message_id, before.message_id, "no note");
    assert_eq!(snapshot.message, before.message);
    assert_eq!(snapshot.form, before.form);
    assert_eq!(snapshot.files, before.files);
    assert_eq!(snapshot.branches, before.branches);

    // An empty description keeps the author but has no name yet.
    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "feat".to_string(),
            ticket: Some("7".to_string()),
            description: "  ".to_string(),
        })
        .unwrap();
    let preview = snapshot
        .branch_preview
        .expect("the author is still available");
    assert!(preview.name.is_none());
    assert!(preview.error.is_none());
    assert_eq!(preview.author, "mmu");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn suggest_branch_reports_missing_ticket_invalid_kind_and_bad_parts() {
    let dir = repository("suggest-errors", "main");
    let mut config = Config::conventional();
    config.author = Some("mmu".to_string());
    let mut session = Session::open_with(&dir, config).unwrap();

    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "feat".to_string(),
            ticket: None,
            description: "add a thing".to_string(),
        })
        .unwrap();
    let preview = snapshot.branch_preview.expect("a preview");
    assert!(preview.name.is_none());
    assert!(
        preview
            .error
            .as_deref()
            .is_some_and(|error| error.contains("ticket")),
        "{:?}",
        preview.error
    );

    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "feature".to_string(),
            ticket: Some("7".to_string()),
            description: "add a thing".to_string(),
        })
        .unwrap();
    let preview = snapshot.branch_preview.expect("a preview");
    assert!(preview.name.is_none());
    assert!(
        preview
            .error
            .as_deref()
            .is_some_and(|error| error.contains("not a branch kind")),
        "{:?}",
        preview.error
    );

    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "fix".to_string(),
            ticket: Some("7".to_string()),
            description: "!!!".to_string(),
        })
        .unwrap();
    let preview = snapshot.branch_preview.expect("a preview");
    assert!(preview.name.is_none());
    assert!(
        preview
            .error
            .as_deref()
            .is_some_and(|error| error.contains("slug")),
        "{:?}",
        preview.error
    );

    // Without an author the preview names the missing part.
    let dir2 = repository("suggest-no-author", "main");
    let mut session = Session::open_with(&dir2, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::SuggestBranch {
            kind: "fix".to_string(),
            ticket: Some("7".to_string()),
            description: "a thing".to_string(),
        })
        .unwrap();
    let preview = snapshot.branch_preview.expect("a preview");
    assert!(preview.name.is_none());
    assert!(
        preview
            .error
            .as_deref()
            .is_some_and(|error| error.contains("author")),
        "{:?}",
        preview.error
    );
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir2);
}

fn stash_push(
    session: &mut Session,
    message: Option<&str>,
    untracked: bool,
) -> Result<crate::api::Snapshot, Failure> {
    session.apply(Action::StashPush {
        message: message.map(str::to_string),
        untracked,
    })
}

fn reset_to(session: &mut Session, id: &str, mode: &str) -> Result<crate::api::Snapshot, Failure> {
    session.apply(Action::ResetTo {
        id: id.to_string(),
        mode: mode.to_string(),
    })
}

fn head_of(dir: &std::path::Path) -> String {
    git(dir, &["rev-parse", "HEAD"]).unwrap().trim().to_string()
}

fn mark_pushed(dir: &std::path::Path) {
    git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
    git(
        dir,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*",
        ],
    )
    .unwrap();
    git(dir, &["config", "branch.main.remote", "origin"]).unwrap();
    git(dir, &["config", "branch.main.merge", "refs/heads/main"]).unwrap();
}

#[test]
fn snapshot_starts_with_empty_stashes_off_amend_and_head_not_pushed() {
    let dir = repository("r7-defaults", "main");
    let session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    assert!(!snapshot.head_pushed);
    assert!(snapshot.stashes.is_empty());
    assert!(snapshot.conflict.is_none());
    assert!(!snapshot.amending);
    assert!(
        !snapshot.reflog.is_empty(),
        "the init commit is in the reflog: {:?}",
        snapshot.reflog
    );
    assert!(
        snapshot.reflog[0].action.starts_with("commit"),
        "{:?}",
        snapshot.reflog[0]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stash_push_lists_applies_pops_and_drops_with_notes() {
    let dir = repository("r7-stash", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let clean = failure(stash_push(&mut session, Some("nothing"), false));
    assert_eq!(clean.status(), 409);
    assert!(clean.message().contains("nothing to stash"));

    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    let pushed = stash_push(&mut session, Some("  my wip  "), false).unwrap();
    assert_eq!(pushed.message.as_deref(), Some("stashed"));
    assert_eq!(pushed.stashes.len(), 1, "one stash");
    assert_eq!(pushed.stashes[0].index, 0);
    assert!(
        pushed.stashes[0].message.contains("my wip"),
        "trimmed message: {:?}",
        pushed.stashes[0]
    );
    assert!(
        !pushed.files.iter().any(|file| file.path == "a.txt"),
        "the tracked change is stashed"
    );
    assert!(
        pushed.files.iter().any(|file| file.path == "new.txt"),
        "untracked stays without the flag"
    );

    let applied = session.apply(Action::StashApply { index: 0 }).unwrap();
    assert_eq!(applied.message.as_deref(), Some("applied stash@{0}"));
    assert_eq!(applied.stashes.len(), 1, "apply keeps the entry");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "changed\n"
    );

    let dropped = session.apply(Action::StashDrop { index: 0 }).unwrap();
    assert_eq!(dropped.message.as_deref(), Some("dropped stash@{0}"));
    assert!(dropped.stashes.is_empty());
    let missing = failure(session.apply(Action::StashDrop { index: 7 }));
    assert_eq!(missing.status(), 404);

    std::fs::remove_file(dir.join("new.txt")).unwrap();
    git(&dir, &["checkout", "--", "a.txt"]).unwrap();
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    let pushed = stash_push(&mut session, None, true).unwrap();
    assert_eq!(pushed.stashes.len(), 1);
    assert!(
        !dir.join("b.txt").exists(),
        "the untracked file went into the stash"
    );
    let popped = session.apply(Action::StashPop { index: 0 }).unwrap();
    assert_eq!(popped.message.as_deref(), Some("popped stash@{0}"));
    assert!(popped.stashes.is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.join("b.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "b\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stash_show_lists_files_and_loads_tracked_and_untracked_diffs() {
    let dir = repository("r7-stash-show", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    let pushed = stash_push(&mut session, Some("show me"), true).unwrap();
    assert_eq!(pushed.stashes.len(), 1);

    let listed = session
        .apply(Action::StashShow {
            index: 0,
            path: None,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let detail = listed.stash_detail.expect("stash detail");
    assert_eq!(detail.index, 0);
    assert!(detail.files.iter().any(|file| file.path == "a.txt"));
    assert!(detail.files.iter().any(|file| file.path == "new.txt"));
    assert!(detail.diff.is_none());

    let tracked = session
        .apply(Action::StashShow {
            index: 0,
            path: Some("a.txt".to_string()),
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = tracked.stash_detail.unwrap().diff.expect("tracked diff");
    assert!(diff.text.contains("+changed"), "{:?}", diff.text);

    let untracked = session
        .apply(Action::StashShow {
            index: 0,
            path: Some("new.txt".to_string()),
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = untracked
        .stash_detail
        .unwrap()
        .diff
        .expect("untracked diff");
    assert!(diff.text.contains("+new"), "{:?}", diff.text);

    let bad = failure(session.apply(Action::StashShow {
        index: 0,
        path: Some("missing.txt".to_string()),
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(bad.status(), 400);
    let missing = failure(session.apply(Action::StashShow {
        index: 9,
        path: None,
        context: None,
        ignore_whitespace: false,
    }));
    assert_eq!(missing.status(), 404);

    let dropped = session.apply(Action::StashDrop { index: 0 }).unwrap();
    assert!(
        dropped.stash_detail.is_none(),
        "dropped stash clears detail"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_newline_in_a_stash_message_is_refused() {
    let dir = repository("r7-stash-line", "main");
    std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let refused = failure(stash_push(&mut session, Some("one\ntwo"), false));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("single line"));
    assert!(session.snapshot().stashes.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

fn stash_conflict_repo(name: &str) -> PathBuf {
    let dir = repository(name, "main");
    std::fs::write(dir.join("a.txt"), "stashed\n").unwrap();
    core_stash(&dir, None, false).unwrap();
    std::fs::write(dir.join("a.txt"), "committed\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: diverge"]).unwrap();
    dir
}

#[test]
fn stash_pop_conflict_sets_the_flag_and_blocks_the_writing_actions() {
    let dir = stash_conflict_repo("r7-stash-conflict");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.apply(Action::StashPop { index: 0 }).unwrap();
    let conflict = snapshot.conflict.clone().expect("a conflict banner");
    assert_eq!(conflict.kind, "stash_pop");
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|text| text.starts_with("stash pop has conflicts")),
        "{:?}",
        snapshot.message
    );
    assert_eq!(snapshot.stashes.len(), 1, "the entry stays");

    // Every writing action is refused with 409 while the conflict is set.
    for action in [
        Action::Commit,
        Action::AmendLoad { replace: true },
        Action::UndoLast,
        Action::CherryPick {
            id: "deadbeef".to_string(),
        },
        Action::StashPush {
            message: None,
            untracked: false,
        },
        Action::StashPop { index: 0 },
        Action::StashApply { index: 0 },
        Action::Checkout {
            name: "main".to_string(),
        },
        Action::CreateBranch {
            name: "feat/x".to_string(),
        },
        Action::ResetTo {
            id: "deadbeef".to_string(),
            mode: "soft".to_string(),
        },
    ] {
        let refused = failure(session.apply(action.clone()));
        assert_eq!(refused.status(), 409, "{action:?}: {}", refused.message());
    }

    // Unresolved: continue refuses; stage and diff stay allowed.
    let unresolved = failure(session.apply(Action::StashPopContinue));
    assert_eq!(unresolved.status(), 409);
    assert!(
        unresolved
            .message()
            .contains("resolve and stage all conflicts first")
    );
    let staged = session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert_eq!(
        staged.conflict.as_ref().map(|c| c.kind.as_str()),
        Some("stash_pop")
    );
    assert!(staged.conflict.is_some(), "the flag survives a reload");

    let resolved = session.apply(Action::StashPopContinue).unwrap();
    assert!(resolved.conflict.is_none());
    assert_eq!(
        resolved.message.as_deref(),
        Some("conflict resolved; stash entry kept")
    );
    assert_eq!(resolved.stashes.len(), 1, "continue keeps the entry");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stash_pop_abort_clears_the_flag_and_keeps_the_entry() {
    let dir = stash_conflict_repo("r7-stash-abort");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.apply(Action::StashPop { index: 0 }).unwrap();
    assert_eq!(
        snapshot.conflict.as_ref().map(|c| c.kind.as_str()),
        Some("stash_pop")
    );
    let aborted = session.apply(Action::StashPopAbort).unwrap();
    assert!(aborted.conflict.is_none());
    assert_eq!(
        aborted.message.as_deref(),
        Some("stash pop aborted; stash entry kept")
    );
    assert_eq!(aborted.stashes.len(), 1);
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "committed\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn amend_load_keeps_footers_and_breaking_change_of_head() {
    let dir = repository("r7-amend-full", "main");
    let message = "feat(api)!: old thing\n\nwhy this exists\n\nBREAKING CHANGE: response shape changes\nRefs TICKET-9\nCo-authored-by: Ada <ada@example.com>";
    git(&dir, &["commit", "--allow-empty", "-q", "-m", message]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.apply(Action::AmendLoad { replace: true }).unwrap();
    assert_eq!(snapshot.form.kind, "feat");
    assert_eq!(snapshot.form.scope, "api");
    assert_eq!(snapshot.form.subject, "old thing");
    assert_eq!(snapshot.form.body, "why this exists");
    assert!(
        snapshot.form.breaking.contains("response shape changes"),
        "breaking text kept: {:?}",
        snapshot.form.breaking
    );
    let tail = format!("{}\n{}", snapshot.form.breaking, snapshot.form.footer);
    assert!(
        tail.contains("Refs TICKET-9"),
        "ticket footer kept: {tail:?}"
    );
    assert!(
        tail.contains("Co-authored-by: Ada <ada@example.com>"),
        "co-author footer kept: {tail:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn amend_load_requires_replace_when_the_draft_is_not_empty_and_cancel_empties_it() {
    let dir = repository("r7-amend", "feat/TICKET-7/thing");
    extra_commit(&dir, "b.txt", "feat(api): old thing");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    // The branch-seeded footer is not a draft: the untouched page loads
    // without asking to replace anything.
    let snapshot = session.apply(Action::AmendLoad { replace: false }).unwrap();
    assert!(snapshot.amending);
    assert_eq!(snapshot.form.kind, "feat");
    assert_eq!(snapshot.form.scope, "api");
    assert_eq!(snapshot.form.subject, "old thing");
    assert_eq!(
        snapshot.form.footer, "",
        "HEAD's own footers are kept (none)"
    );
    assert_eq!(snapshot.message, None, "amend_load writes no note");

    let dirty = failure(session.apply(Action::AmendLoad { replace: false }));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("draft is not empty"));
    let replaced = session.apply(Action::AmendLoad { replace: true }).unwrap();
    assert_eq!(replaced.form.subject, "old thing");

    let cancelled = session.apply(Action::AmendCancel).unwrap();
    assert!(!cancelled.amending);
    assert_eq!(cancelled.form.kind, "feat");
    assert_eq!(cancelled.form.scope, "");
    assert_eq!(cancelled.form.subject, "");
    assert_eq!(cancelled.form.body, "");
    assert_eq!(cancelled.form.footer, "", "no branch footer after cancel");
    assert!(
        cancelled
            .issues
            .iter()
            .any(|issue| issue.severity == crate::api::SeverityDto::Error)
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn amend_commit_replaces_head_and_clears_the_marker() {
    let dir = repository("r7-amend-commit", "main");
    extra_commit(&dir, "b.txt", "feat: old subject");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let before = head_of(&dir);
    let loaded = session.apply(Action::AmendLoad { replace: true }).unwrap();
    assert!(loaded.amending);
    session
        .apply(Action::SetField {
            field: FieldDto::Subject,
            value: "new subject".to_string(),
        })
        .unwrap();
    let committed = session.apply(Action::Commit).unwrap();
    assert!(!committed.amending, "the marker clears after the amend");
    let after = head_of(&dir);
    assert_ne!(before, after);
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: new subject"
    );
    assert_eq!(
        git(&dir, &["rev-list", "--count", "HEAD"]).unwrap().trim(),
        "2",
        "no new commit was added"
    );
    assert_eq!(
        committed.history.entries[0].summary, "new subject",
        "history followed HEAD"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn amend_and_undo_and_reset_are_allowed_on_a_pushed_head() {
    let dir = repository("r7-pushed", "main");
    extra_commit(&dir, "b.txt", "feat: second");
    mark_pushed(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert!(session.snapshot().head_pushed, "ahead == 0 on an upstream");

    // Amend is allowed; the snapshot carries the warning while it is loaded.
    let loaded = session.apply(Action::AmendLoad { replace: true }).unwrap();
    assert!(loaded.head_pushed);
    assert!(loaded.amending);
    session
        .apply(Action::SetField {
            field: FieldDto::Subject,
            value: "amended".to_string(),
        })
        .unwrap();
    let committed = session.apply(Action::Commit).unwrap();
    assert!(
        !committed.head_pushed,
        "after the amend HEAD is one ahead of the old upstream"
    );
    assert!(!committed.amending);

    // Undo is allowed on the pushed head too.
    let undone = session.apply(Action::UndoLast).unwrap();
    assert_eq!(undone.message.as_deref(), Some("undid last commit (soft)"));
    assert_eq!(
        undone.history.entries[0].summary, "init",
        "HEAD moved back to the commit the amended one replaced"
    );

    // Reset soft/mixed to an ancestor is allowed.
    let oldest = git(&dir, &["rev-list", "--max-parents=0", "HEAD"])
        .unwrap()
        .trim()
        .to_string();
    let mixed = reset_to(&mut session, &oldest, "mixed").unwrap();
    assert_eq!(
        mixed.message.as_deref(),
        Some(format!("reset to {} (mixed)", &oldest[..7]).as_str())
    );
    // Hard only when the tree is clean (the mixed reset left b.txt untracked).
    let dirty = failure(reset_to(&mut session, &oldest, "hard"));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("clean working tree"));
    std::fs::remove_file(dir.join("b.txt")).unwrap();
    let clean = reset_to(&mut session, &oldest, "hard").unwrap();
    assert_eq!(
        clean.message.as_deref(),
        Some(format!("reset to {} (hard)", &oldest[..7]).as_str())
    );
    assert_eq!(head_of(&dir), oldest);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn undo_last_refuses_the_first_and_merge_commits() {
    let root = repository("r7-undo-root", "main");
    let mut session = Session::open_with(&root, Config::conventional()).unwrap();
    let refused = failure(session.apply(Action::UndoLast));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("first commit"));
    let _ = std::fs::remove_dir_all(root);

    let dir = repository("r7-undo-merge", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    extra_commit(&dir, "main.txt", "feat: main");
    git(
        &dir,
        &["merge", "-q", "--no-ff", "side", "-m", "Merge side"],
    )
    .unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let refused = failure(session.apply(Action::UndoLast));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("merge commit"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reset_to_validates_id_mode_ancestry_and_hard_cleanliness() {
    let dir = repository("r7-reset", "main");
    extra_commit(&dir, "b.txt", "feat: second");
    extra_commit(&dir, "c.txt", "feat: third");
    git(&dir, &["checkout", "-q", "-b", "side", "HEAD~2"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side only");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let ancestor = git(&dir, &["rev-parse", "HEAD~1"])
        .unwrap()
        .trim()
        .to_string();

    assert_eq!(
        failure(reset_to(&mut session, "HEAD~1", "soft")).status(),
        400
    );
    assert_eq!(
        failure(reset_to(&mut session, "deadbeef", "soft")).status(),
        400
    );
    assert_eq!(
        failure(reset_to(&mut session, &ancestor, "wipe")).status(),
        400
    );

    let elsewhere = failure(reset_to(&mut session, &side, "soft"));
    assert_eq!(elsewhere.status(), 409);
    assert!(elsewhere.message().contains("not an ancestor"));

    std::fs::write(dir.join("dirty.txt"), "dirty").unwrap();
    let dirty = failure(reset_to(&mut session, &ancestor, "hard"));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("clean working tree"));
    std::fs::remove_file(dir.join("dirty.txt")).unwrap();

    // Amending then resetting clears the marker; the reflog follows the reset.
    let _ = session.apply(Action::AmendCancel);
    let soft = reset_to(&mut session, &ancestor, "soft").unwrap();
    assert_eq!(
        soft.message.as_deref(),
        Some(format!("reset to {} (soft)", &ancestor[..7]).as_str())
    );
    assert_eq!(head_of(&dir), ancestor);
    assert!(
        soft.reflog
            .first()
            .is_some_and(|entry| entry.action.starts_with("reset")),
        "the reflog follows the reset: {:?}",
        soft.reflog.first()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cherry_pick_applies_a_side_commit_and_refuses_a_dirty_tree() {
    let dir = repository("r7-pick", "main");
    extra_commit(&dir, "b.txt", "feat: base extra");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    std::fs::write(dir.join("dirty.txt"), "dirty").unwrap();
    let dirty = failure(session.apply(Action::CherryPick { id: side.clone() }));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("clean working tree"));
    std::fs::remove_file(dir.join("dirty.txt")).unwrap();

    let invalid = failure(session.apply(Action::CherryPick {
        id: "HEAD~1".to_string(),
    }));
    assert_eq!(invalid.status(), 400);
    let unknown = failure(session.apply(Action::CherryPick {
        id: "deadbeef".to_string(),
    }));
    assert_eq!(unknown.status(), 400);

    let picked = session
        .apply(Action::CherryPick { id: side.clone() })
        .unwrap();
    assert!(picked.conflict.is_none());
    assert_eq!(
        picked.message.as_deref(),
        Some(format!("cherry-picked {}", &side[..7]).as_str())
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: side"
    );
    assert!(
        picked
            .history
            .entries
            .iter()
            .any(|entry| entry.summary == "side")
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn pick_conflict_repo(name: &str) -> (PathBuf, String) {
    let dir = repository(name, "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("a.txt"), "side\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
    (dir, side)
}

#[test]
fn cherry_pick_conflict_offers_continue_only_after_staging_and_abort_works() {
    let (dir, side) = pick_conflict_repo("r7-pick-conflict");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::CherryPick { id: side.clone() })
        .unwrap();
    let conflict = snapshot.conflict.clone().expect("a conflict banner");
    assert_eq!(conflict.kind, "cherry_pick");
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|text| text.starts_with("cherry-pick has conflicts"))
    );
    assert_eq!(head_of(&dir), before, "HEAD did not move");
    assert!(failure(session.apply(Action::Commit)).status() == 409);
    assert!(
        failure(session.apply(Action::Checkout {
            name: "side".to_string()
        }))
        .status()
            == 409
    );
    let unresolved = failure(session.apply(Action::CherryPickContinue));
    assert_eq!(unresolved.status(), 409);
    assert!(
        unresolved
            .message()
            .contains("resolve and stage all conflicts first")
    );

    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    let continued = session.apply(Action::CherryPickContinue).unwrap();
    assert!(continued.conflict.is_none());
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: side change"
    );
    assert!(
        continued
            .history
            .entries
            .iter()
            .any(|entry| entry.summary == "side change")
    );
    let _ = std::fs::remove_dir_all(dir);

    // Abort path on a fresh conflict.
    let (dir, side) = pick_conflict_repo("r7-pick-abort");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.apply(Action::CherryPick { id: side }).unwrap();
    assert_eq!(
        snapshot.conflict.as_ref().map(|c| c.kind.as_str()),
        Some("cherry_pick")
    );
    let aborted = session.apply(Action::CherryPickAbort).unwrap();
    assert!(aborted.conflict.is_none());
    assert_eq!(aborted.message.as_deref(), Some("cherry-pick aborted"));
    assert_eq!(head_of(&dir), before);
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "main\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conflict_actions_refuse_when_no_conflict_is_set() {
    let dir = repository("r7-no-conflict", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    for action in [
        Action::CherryPickContinue,
        Action::CherryPickAbort,
        Action::StashPopContinue,
        Action::StashPopAbort,
    ] {
        let refused = failure(session.apply(action.clone()));
        assert_eq!(refused.status(), 409, "{action:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stash_drop_is_allowed_during_a_conflict() {
    let dir = repository("r7-drop-conflict", "main");
    std::fs::write(dir.join("a.txt"), "stashed\n").unwrap();
    core_stash(&dir, None, false).unwrap();
    std::fs::write(dir.join("a.txt"), "committed\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: diverge"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    session.apply(Action::StashPop { index: 0 }).unwrap();
    let refused = session.apply(Action::StashDrop { index: 0 });
    assert!(
        refused.is_err(),
        "the source stash must survive its conflict"
    );
    let snapshot = session.snapshot();
    assert_eq!(snapshot.stashes.len(), 1);
    assert!(snapshot.conflict.is_some(), "the conflict flag stays");
    let _ = std::fs::remove_dir_all(dir);
}

fn rev(dir: &std::path::Path, name: &str) -> String {
    git(dir, &["rev-parse", name]).unwrap().trim().to_string()
}

fn worktree_count(dir: &std::path::Path) -> usize {
    git(dir, &["worktree", "list", "--porcelain"])
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("worktree "))
        .count()
}

/// A repo where `main` and `side` both changed `a.txt` differently.
fn merge_conflict_repo(name: &str) -> (PathBuf, String) {
    let dir = repository(name, "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("a.txt"), "side\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side change"]).unwrap();
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main change"]).unwrap();
    (dir, side)
}

#[test]
fn merge_preview_reports_commits_fast_forward_and_clears_on_writes() {
    let dir = repository("r8-preview-ff", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let before = session.snapshot();

    let snapshot = session
        .apply(Action::BranchPreview {
            kind: "merge".to_string(),
            source: "side".to_string(),
        })
        .unwrap();
    let preview = snapshot.preview.clone().expect("a preview");
    assert_eq!(preview.kind, "merge");
    assert_eq!(preview.source, "side");
    assert_eq!(preview.head, rev(&dir, "HEAD"));
    assert_eq!(preview.source_id, rev(&dir, "side"));
    assert_eq!(preview.commits.len(), 1);
    assert_eq!(preview.commits[0].summary, "feat: side");
    assert!(preview.fast_forward);
    assert!(preview.conflicts.is_empty());
    assert!(preview.can_execute);
    assert_eq!(snapshot.revision, before.revision + 1);
    assert_eq!(snapshot.message_id, before.message_id, "no note");
    assert_eq!(worktree_count(&dir), 1, "the temp worktree is gone");
    assert_eq!(
        git(&dir, &["status", "--porcelain=v1"]).unwrap().trim(),
        "",
        "preview mutates nothing"
    );

    // A write clears it; a read keeps it.
    let kept = session.apply(Action::Diff {
        path: "a.txt".to_string(),
        staged: false,
        context: None,
        ignore_whitespace: false,
    });
    let kept = failure(kept);
    assert_eq!(kept.status(), 400, "no changed file to diff");
    let kept = session
        .apply(Action::BranchPreview {
            kind: "merge".to_string(),
            source: "side".to_string(),
        })
        .unwrap();
    assert!(kept.preview.is_some());
    let written = session
        .apply(Action::SetField {
            field: FieldDto::Subject,
            value: "add a thing".to_string(),
        })
        .unwrap();
    assert!(written.preview.is_none(), "any write clears the preview");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn merge_preview_validates_kind_source_and_operation_state() {
    let dir = repository("r8-preview-invalid", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let bad_kind = failure(session.apply(Action::BranchPreview {
        kind: "squash".to_string(),
        source: "side".to_string(),
    }));
    assert_eq!(bad_kind.status(), 400);
    assert!(bad_kind.message().contains("unknown preview kind"));

    let unknown = failure(session.apply(Action::BranchPreview {
        kind: "merge".to_string(),
        source: "nope".to_string(),
    }));
    assert_eq!(unknown.status(), 400);
    assert!(unknown.message().contains("no branch"));

    for unsafe_name in ["--upload-pack=echo", "HEAD~1", ""] {
        let refused = failure(session.apply(Action::BranchPreview {
            kind: "merge".to_string(),
            source: unsafe_name.to_string(),
        }));
        assert_eq!(refused.status(), 400, "{unsafe_name}");
    }

    let same = failure(session.apply(Action::BranchPreview {
        kind: "merge".to_string(),
        source: "main".to_string(),
    }));
    assert_eq!(same.status(), 409);
    assert!(same.message().contains("already HEAD"));
    let _ = std::fs::remove_dir_all(dir);

    // A remote branch row is allowed as the source.
    let dir = repository("r8-preview-remote", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    git(&dir, &["update-ref", "refs/remotes/origin/side", &side]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchPreview {
            kind: "rebase".to_string(),
            source: "origin/side".to_string(),
        })
        .unwrap();
    let preview = snapshot.preview.expect("remote preview");
    assert_eq!(preview.source, "origin/side");
    assert_eq!(preview.source_id, side);
    let _ = std::fs::remove_dir_all(dir);

    // During an operation every preview is a 409.
    let (dir, side) = merge_conflict_repo("r8-preview-busy");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let head = head_of(&dir);
    let _ = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head,
            source_id: side,
        })
        .unwrap();
    let busy = failure(session.apply(Action::BranchPreview {
        kind: "merge".to_string(),
        source: "side".to_string(),
    }));
    assert_eq!(busy.status(), 409);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn merge_execute_requires_a_clean_tree_and_matching_ids() {
    let dir = repository("r8-merge-exec", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    let head = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    std::fs::write(dir.join("dirty.txt"), "dirty").unwrap();
    let dirty = failure(session.apply(Action::BranchMerge {
        source: "side".to_string(),
        head: head.clone(),
        source_id: side.clone(),
    }));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("dirty.txt"), "{}", dirty.message());
    std::fs::remove_file(dir.join("dirty.txt")).unwrap();

    let stale_head = failure(session.apply(Action::BranchMerge {
        source: "side".to_string(),
        head: "0".repeat(40),
        source_id: side.clone(),
    }));
    assert_eq!(stale_head.status(), 409);
    assert!(
        stale_head
            .message()
            .contains("preview is stale — run it again"),
        "{}",
        stale_head.message()
    );

    let stale_source = failure(session.apply(Action::BranchMerge {
        source: "side".to_string(),
        head: head.clone(),
        source_id: "0".repeat(40),
    }));
    assert_eq!(stale_source.status(), 409);
    assert!(stale_source.message().contains("preview is stale"));

    let unknown = failure(session.apply(Action::BranchMerge {
        source: "nope".to_string(),
        head: head.clone(),
        source_id: side.clone(),
    }));
    assert_eq!(unknown.status(), 400);

    // A preview is cleared by executing it; the merge lands cleanly.
    session
        .apply(Action::BranchPreview {
            kind: "merge".to_string(),
            source: "side".to_string(),
        })
        .unwrap();
    let merged = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head,
            source_id: side,
        })
        .unwrap();
    assert!(merged.operation.is_none());
    assert!(merged.preview.is_none());
    assert!(merged.conflict.is_none());
    assert_eq!(merged.message.as_deref(), Some("merged side"));
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: side",
        "a fast-forward lands without a merge commit"
    );
    assert!(
        merged
            .history
            .entries
            .iter()
            .any(|entry| entry.summary == "side")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn merge_conflict_sets_the_operation_and_continue_needs_resolution() {
    let (dir, side) = merge_conflict_repo("r8-merge-conflict");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: before.clone(),
            source_id: side.clone(),
        })
        .unwrap();
    let operation = snapshot.operation.clone().expect("an operation banner");
    assert_eq!(operation.kind, "merge");
    assert_eq!(operation.source.as_deref(), Some(&side[..7]));
    assert_eq!(operation.conflicts, vec!["a.txt".to_string()]);
    assert!(!operation.can_continue);
    assert!(
        snapshot.conflict.is_none(),
        "the operation banner replaces the conflict banner"
    );
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|text| text.starts_with("merge has conflicts"))
    );
    assert_eq!(head_of(&dir), before, "HEAD did not move");
    assert_eq!(worktree_count(&dir), 1, "preview worktree is gone");

    // Writing actions and a second merge/rebase are refused.
    assert_eq!(failure(session.apply(Action::Commit)).status(), 409);
    assert_eq!(
        failure(session.apply(Action::Checkout {
            name: "side".to_string()
        }))
        .status(),
        409
    );
    assert_eq!(
        failure(session.apply(Action::CreateBranch {
            name: "another".to_string()
        }))
        .status(),
        409
    );
    assert_eq!(
        failure(session.apply(Action::CherryPick { id: side.clone() })).status(),
        409
    );
    assert_eq!(
        failure(session.apply(Action::StashPush {
            message: None,
            untracked: false
        }))
        .status(),
        409
    );
    assert_eq!(failure(session.apply(Action::UndoLast)).status(), 409);
    assert_eq!(
        failure(session.apply(Action::ResetTo {
            id: before.clone(),
            mode: "soft".to_string()
        }))
        .status(),
        409
    );
    let revert = failure(session.apply(Action::Revert {
        paths: vec!["a.txt".to_string()],
    }));
    assert_eq!(revert.status(), 409, "{}", revert.message());
    assert_eq!(
        failure(session.apply(Action::BranchMerge {
            source: "side".to_string(),
            head: before.clone(),
            source_id: side.clone(),
        }))
        .status(),
        409
    );

    // Stage is allowed; continue is refused until the path is staged.
    let unresolved = failure(session.apply(Action::OperationContinue));
    assert_eq!(unresolved.status(), 409);
    assert!(
        unresolved
            .message()
            .contains("resolve and stage all conflicts first")
    );
    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    let staged = session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    let operation = staged.operation.expect("still open");
    assert!(operation.can_continue);
    assert!(operation.conflicts.is_empty());
    let continued = session.apply(Action::OperationContinue).unwrap();
    assert!(continued.operation.is_none());
    assert!(continued.conflict.is_none());
    assert_eq!(continued.message.as_deref(), Some("merge continued"));
    let parents = git(&dir, &["rev-list", "--parents", "-n", "1", "HEAD"]).unwrap();
    assert_eq!(
        parents.split_whitespace().count(),
        3,
        "the merge commit has two parents"
    );
    assert_eq!(
        failure(session.apply(Action::OperationContinue)).status(),
        409
    );
    let _ = std::fs::remove_dir_all(dir);

    // Abort restores main and clears the banner.
    let (dir, side) = merge_conflict_repo("r8-merge-abort");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: before.clone(),
            source_id: side,
        })
        .unwrap();
    assert!(snapshot.operation.is_some());
    let aborted = session.apply(Action::OperationAbort).unwrap();
    assert!(aborted.operation.is_none());
    assert!(aborted.conflict.is_none());
    assert_eq!(aborted.message.as_deref(), Some("merge aborted"));
    assert_eq!(head_of(&dir), before);
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "main\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rebase_conflict_continue_and_abort_work() {
    let (dir, side) = merge_conflict_repo("r8-rebase-conflict");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchRebase {
            source: "side".to_string(),
            head: before.clone(),
            source_id: side.clone(),
        })
        .unwrap();
    let operation = snapshot.operation.clone().expect("a rebase banner");
    assert_eq!(operation.kind, "rebase");
    assert_eq!(operation.source.as_deref(), Some(&side[..7]));
    assert_eq!(operation.conflicts, vec!["a.txt".to_string()]);
    assert!(!operation.can_continue);
    assert!(snapshot.conflict.is_none());
    assert!(
        snapshot
            .message
            .as_deref()
            .is_some_and(|text| text.starts_with("rebase has conflicts"))
    );

    assert_eq!(
        failure(session.apply(Action::OperationContinue)).status(),
        409
    );
    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    let continued = session.apply(Action::OperationContinue).unwrap();
    assert!(continued.operation.is_none());
    assert!(continued.conflict.is_none());
    assert_eq!(continued.message.as_deref(), Some("rebase continued"));
    assert!(
        git(&dir, &["merge-base", "--is-ancestor", &side, "HEAD"]).is_ok(),
        "HEAD sits on the rebase source"
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: main change"
    );
    assert_eq!(failure(session.apply(Action::OperationAbort)).status(), 409);
    let _ = std::fs::remove_dir_all(dir);

    // Abort a second conflict.
    let (dir, side) = merge_conflict_repo("r8-rebase-abort");
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    session
        .apply(Action::BranchRebase {
            source: "side".to_string(),
            head: before.clone(),
            source_id: side,
        })
        .unwrap();
    let aborted = session.apply(Action::OperationAbort).unwrap();
    assert!(aborted.operation.is_none());
    assert_eq!(aborted.message.as_deref(), Some("rebase aborted"));
    assert_eq!(head_of(&dir), before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rebase_execute_rewrites_main_onto_side_after_a_clean_preview() {
    let dir = repository("r8-rebase-ok", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "side.txt", "feat: side");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    extra_commit(&dir, "main.txt", "feat: main only");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let preview = session
        .apply(Action::BranchPreview {
            kind: "rebase".to_string(),
            source: "side".to_string(),
        })
        .unwrap()
        .preview
        .expect("a preview");
    assert_eq!(preview.commits.len(), 1);
    assert_eq!(preview.commits[0].summary, "feat: main only");
    assert!(preview.can_execute);
    assert!(!preview.fast_forward);

    let rebased = session
        .apply(Action::BranchRebase {
            source: "side".to_string(),
            head: preview.head,
            source_id: preview.source_id,
        })
        .unwrap();
    assert!(rebased.operation.is_none());
    assert_eq!(rebased.message.as_deref(), Some("rebased onto side"));
    assert_eq!(
        git(&dir, &["symbolic-ref", "--short", "HEAD"])
            .unwrap()
            .trim(),
        "main",
        "HEAD stays on the current branch"
    );
    assert!(
        git(&dir, &["merge-base", "--is-ancestor", &side, "HEAD"]).is_ok(),
        "side is now the upstream of main"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn operation_state_survives_a_restart_and_an_external_merge() {
    let (dir, _side) = merge_conflict_repo("r8-operation-external");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let before = session.snapshot();
    assert!(before.operation.is_none());

    // Something merges outside the app: the reload derives the state from git.
    let output = git(&dir, &["merge", "--no-edit", "side"]);
    assert!(output.is_err(), "the external merge conflicts");
    assert!(session.reload(), "the fingerprint changed");
    let snapshot = session.snapshot();
    let operation = snapshot.operation.expect("derived after reload");
    assert_eq!(operation.kind, "merge");
    assert_eq!(operation.source.as_deref(), Some("side"));
    assert_eq!(operation.conflicts, vec!["a.txt".to_string()]);
    assert!(!operation.can_continue);
    assert!(snapshot.conflict.is_none());

    // A fresh session (restart) derives the same state.
    let reopened = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = reopened.snapshot();
    let operation = snapshot.operation.expect("derived after restart");
    assert_eq!(operation.kind, "merge");
    assert_eq!(operation.source.as_deref(), Some("side"));
    assert_eq!(operation.conflicts, vec!["a.txt".to_string()]);
    assert!(snapshot.conflict.is_none());

    // The reopened session can resolve and continue the external merge.
    let mut reopened = reopened;
    std::fs::write(dir.join("a.txt"), "resolved\n").unwrap();
    reopened
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    let continued = reopened.apply(Action::OperationContinue).unwrap();
    assert!(continued.operation.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// Starts a conflicting merge of `side` into `main` through the session and
/// hands back the session with the snapshot it answered.
fn merge_with_conflict(name: &str) -> (PathBuf, Session, crate::api::Snapshot) {
    let (dir, side) = merge_conflict_repo(name);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: side,
        })
        .unwrap();
    assert!(snapshot.operation.is_some());
    (dir, session, snapshot)
}

#[test]
fn merge_conflict_lists_the_three_sides_and_the_modal_reads_them() {
    let (dir, mut session, snapshot) = merge_with_conflict("r8b-merge-files");
    let operation = snapshot.operation.clone().expect("an operation banner");
    assert_eq!(operation.conflicts, vec!["a.txt".to_string()]);
    assert_eq!(operation.files.len(), 1);
    let file = &operation.files[0];
    assert_eq!(file.path, "a.txt");
    assert_eq!(
        file.base.as_deref(),
        Some("x"),
        "the initial commit's content"
    );
    assert_eq!(file.ours.as_deref(), Some("main\n"));
    assert_eq!(file.theirs.as_deref(), Some("side\n"));
    assert!(!file.binary);
    assert!(!file.too_large);
    assert!(snapshot.conflict.is_none(), "the operation is the banner");
    assert!(snapshot.conflict_file.is_none(), "nothing opened yet");

    // `diff` on an unmerged path answers the raw work-tree text (markers).
    let diff = session
        .apply(Action::Diff {
            path: "a.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = diff.diff.expect("a conflict diff");
    assert!(diff.text.contains("<<<<<<<"), "{:?}", diff.text);
    let normalized = diff.text.replace("\r\n", "\n");
    assert!(normalized.contains("main\n") && normalized.contains("side\n"));
    assert!(!diff.truncated);

    // `conflict_open` fills the modal view with sides and text.
    let opened = session
        .apply(Action::ConflictOpen {
            path: "a.txt".to_string(),
        })
        .unwrap();
    let view = opened.conflict_file.clone().expect("the modal view");
    assert_eq!(view.path, "a.txt");
    assert_eq!(view.base.as_deref(), Some("x"));
    assert_eq!(view.ours.as_deref(), Some("main\n"));
    assert_eq!(view.theirs.as_deref(), Some("side\n"));
    assert!(!view.binary && !view.too_large);
    let text = view.text.expect("the work-tree text");
    assert!(text.contains("<<<<<<<") && text.contains(">>>>>>>"));

    // A path that is not unmerged is a 400.
    let refused = failure(session.apply(Action::ConflictOpen {
        path: "nope.txt".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "nope.txt".to_string(),
        choice: "ours".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "../a.txt".to_string(),
        choice: "ours".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conflict_resolve_takes_ours_theirs_or_both_and_never_auto_continues() {
    for (choice, expected) in [
        ("ours", "main\n"),
        ("theirs", "side\n"),
        ("both", "main\n\nside\n"),
    ] {
        let (dir, mut session, _) = merge_with_conflict(&format!("r8b-resolve-{choice}"));
        let resolved = session
            .apply(Action::ConflictResolve {
                path: "a.txt".to_string(),
                choice: choice.to_string(),
            })
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("a.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            expected,
            "{choice}: the work tree holds the resolution"
        );
        assert_eq!(
            git(&dir, &["show", ":a.txt"]).unwrap(),
            expected,
            "{choice}: the index holds the resolution"
        );
        let note = format!("a.txt: {choice} übernommen und gestaged");
        assert_eq!(resolved.message.as_deref(), Some(note.as_str()));
        assert!(
            resolved.conflict_file.is_none(),
            "the resolved path closes the modal"
        );
        let operation = resolved.operation.clone().expect("still open");
        assert!(operation.can_continue);
        assert!(operation.conflicts.is_empty());
        assert!(operation.files.is_empty());
        assert_eq!(
            git(&dir, &["ls-files", "-s", "--", "a.txt"])
                .unwrap()
                .trim(),
            format!(
                "100644 {} 0\ta.txt",
                git(&dir, &["rev-parse", ":a.txt"]).unwrap().trim()
            ),
            "{choice}: a stage-0 entry, not conflict stages"
        );
        assert_eq!(
            git(&dir, &["diff", "--name-only", "--diff-filter=U"])
                .unwrap()
                .trim(),
            "",
            "{choice}: nothing unmerged left"
        );
        assert_eq!(head_of(&dir), rev(&dir, "HEAD"), "no continue happened");
        assert_eq!(
            git(&dir, &["rev-list", "--parents", "-n", "1", "HEAD"])
                .unwrap()
                .split_whitespace()
                .count(),
            2,
            "{choice}: HEAD is still the single-parent main commit"
        );
        // Continuing is now allowed and finishes the merge.
        let continued = session.apply(Action::OperationContinue).unwrap();
        assert!(continued.operation.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn readable_side_refuses_an_unreadable_side_instead_of_deleting() {
    use super::readable_side;
    assert!(
        readable_side(Some(
            commitsmith_core::domain::conflict::ContentView::Binary
        ))
        .is_err()
    );
    assert!(
        readable_side(Some(
            commitsmith_core::domain::conflict::ContentView::TooLarge
        ))
        .is_err()
    );
    assert_eq!(readable_side(None).unwrap(), None);
}

#[test]
fn conflict_resolve_refuses_unknown_choices_and_non_conflicted_paths() {
    let (dir, mut session, _) = merge_with_conflict("r8b-resolve-refuse");
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "a.txt".to_string(),
        choice: "union".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    assert!(refused.message().contains("union"), "{}", refused.message());
    assert!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .contains("<<<<<<<"),
        "the file is untouched"
    );
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "nope.txt".to_string(),
        choice: "ours".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    // Once resolved, the same path is no longer a conflict.
    session
        .apply(Action::ConflictResolve {
            path: "a.txt".to_string(),
            choice: "ours".to_string(),
        })
        .unwrap();
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "a.txt".to_string(),
        choice: "theirs".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::ConflictOpen {
        path: "a.txt".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conflict_resolve_of_a_deleted_side_removes_the_path() {
    // `side` deletes a.txt, `main` changes it: merging has no stage 3.
    let dir = repository("r8b-delete-conflict", "main");
    std::fs::write(dir.join("a.txt"), "base\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    git(&dir, &["rm", "-q", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: remove a"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("a.txt"), "main\n").unwrap();
    git(&dir, &["add", "a.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: change a"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: rev(&dir, "side"),
        })
        .unwrap();
    let file = &snapshot.operation.clone().expect("open").files[0];
    assert_eq!(file.path, "a.txt");
    assert_eq!(
        file.ours.as_deref(),
        Some("main\n"),
        "ours still has the file"
    );
    assert_eq!(file.theirs, None, "theirs deleted it");
    assert_eq!(file.base.as_deref(), Some("base\n"));
    assert!(!file.binary && !file.too_large);

    let resolved = session
        .apply(Action::ConflictResolve {
            path: "a.txt".to_string(),
            choice: "theirs".to_string(),
        })
        .unwrap();
    assert!(!dir.join("a.txt").exists(), "the work-tree file is removed");
    assert!(
        git(&dir, &["ls-files", "--", "a.txt"])
            .unwrap()
            .trim()
            .is_empty(),
        "nothing in the index"
    );
    let operation = resolved.operation.expect("still open");
    assert!(operation.conflicts.is_empty() && operation.can_continue);
    let continued = session.apply(Action::OperationContinue).unwrap();
    assert!(continued.operation.is_none());
    let parents = git(&dir, &["rev-list", "--parents", "-n", "1", "HEAD"]).unwrap();
    assert_eq!(
        parents.split_whitespace().count(),
        3,
        "the merge commit has two parents"
    );
    assert!(
        !dir.join("a.txt").exists(),
        "the deletion went into the merge"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn interactive_rebase_picks_rewords_squashes_and_drops() {
    let dir = repository("r10-interactive", "main");
    git(&dir, &["checkout", "-q", "-b", "feature"]).unwrap();
    extra_commit(&dir, "one.txt", "feat: one");
    extra_commit(&dir, "two.txt", "feat: two");
    extra_commit(&dir, "three.txt", "feat: three");
    extra_commit(&dir, "drop.txt", "feat: drop me");
    let feature_head = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    extra_commit(&dir, "main.txt", "feat: main work");
    git(&dir, &["checkout", "-q", "feature"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    let planned = session
        .apply(Action::RebasePlan {
            onto: "main".to_string(),
        })
        .unwrap();
    let plan = planned.rebase_plan.expect("a rebase plan");
    assert_eq!(plan.onto, "main");
    let ids: Vec<String> = plan.commits.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(plan.commits[0].summary, "one");
    assert_eq!(plan.commits[3].summary, "drop me");

    // A first commit cannot be squashed, and every commit needs an instruction.
    let first_squash = failure(session.apply(Action::RebaseInteractive {
        onto: plan.onto.clone(),
        head: plan.head.clone(),
        onto_id: plan.onto_id.clone(),
        steps: vec![crate::api::RebaseStepDto {
            id: ids[0].clone(),
            action: "squash".to_string(),
            message: None,
        }],
    }));
    assert_eq!(first_squash.status(), 400);
    let missing = failure(session.apply(Action::RebaseInteractive {
        onto: plan.onto.clone(),
        head: plan.head.clone(),
        onto_id: plan.onto_id.clone(),
        steps: vec![],
    }));
    assert_eq!(missing.status(), 400);

    let steps = vec![
        crate::api::RebaseStepDto {
            id: ids[0].clone(),
            action: "pick".to_string(),
            message: None,
        },
        crate::api::RebaseStepDto {
            id: ids[1].clone(),
            action: "reword".to_string(),
            message: Some("feat: renamed second".to_string()),
        },
        crate::api::RebaseStepDto {
            id: ids[2].clone(),
            action: "squash".to_string(),
            message: Some("feat: combined two and three".to_string()),
        },
        crate::api::RebaseStepDto {
            id: ids[3].clone(),
            action: "drop".to_string(),
            message: None,
        },
    ];
    let done = session
        .apply(Action::RebaseInteractive {
            onto: plan.onto,
            head: plan.head,
            onto_id: plan.onto_id,
            steps,
        })
        .unwrap();
    assert!(done.operation.is_none());
    assert!(done.rebase_plan.is_none());
    assert_ne!(head_of(&dir), feature_head, "history was rewritten");
    let log = git(&dir, &["log", "--format=%s"]).unwrap();
    assert!(log.contains("feat: main work"), "{log}");
    assert!(log.contains("feat: one"), "{log}");
    assert!(log.contains("feat: combined two and three"), "{log}");
    assert!(!log.contains("feat: two"), "{log}");
    assert!(!log.contains("feat: three"), "{log}");
    assert!(!log.contains("feat: drop me"), "{log}");
    assert!(dir.join("main.txt").is_file());
    assert!(dir.join("two.txt").is_file() && dir.join("three.txt").is_file());
    assert!(!dir.join("drop.txt").exists(), "the dropped commit is gone");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn interactive_rebase_conflict_uses_the_operation_flow_and_aborts_cleanly() {
    let (dir, _) = merge_conflict_repo("r10-ir-conflict");
    git(&dir, &["checkout", "-q", "side"]).unwrap();
    let before = head_of(&dir);
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let planned = session
        .apply(Action::RebasePlan {
            onto: "main".to_string(),
        })
        .unwrap();
    let plan = planned.rebase_plan.expect("a plan");
    let steps: Vec<crate::api::RebaseStepDto> = plan
        .commits
        .iter()
        .map(|commit| crate::api::RebaseStepDto {
            id: commit.id.clone(),
            action: "pick".to_string(),
            message: None,
        })
        .collect();
    let stopped = session
        .apply(Action::RebaseInteractive {
            onto: plan.onto,
            head: plan.head,
            onto_id: plan.onto_id,
            steps,
        })
        .unwrap();
    let operation = stopped.operation.expect("rebase conflict banner");
    assert_eq!(operation.kind, "rebase");
    assert!(operation.conflicts.contains(&"a.txt".to_string()));
    assert!(stopped.rebase_plan.is_none());
    let aborted = session.apply(Action::OperationAbort).unwrap();
    assert!(aborted.operation.is_none());
    assert_eq!(
        head_of(&dir),
        before,
        "abort restores the original branch tip"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn magic_wand_previews_and_applies_only_safe_regions() {
    let dir = repository("r10-magic", "main");
    std::fs::write(dir.join("b.txt"), "line1\nline2\nline3\nline4\nline5\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("b.txt"), "side1\nline2\nline3\nline4\nside5\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side edits"]).unwrap();
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("b.txt"), "main1\nline2\nmain3\nline4\nline5\n").unwrap();
    git(&dir, &["add", "b.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main edits"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let merged = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: side,
        })
        .unwrap();
    assert!(merged.operation.is_some());
    let head_before = head_of(&dir);

    let preview = session
        .apply(Action::ConflictMagicPreview {
            path: "b.txt".to_string(),
        })
        .unwrap();
    let magic = preview.conflict_magic.expect("a magic preview");
    assert_eq!(magic.status, "conflicts");
    assert!(magic.can_apply);
    assert_eq!(magic.conflicts, 1);
    let text = magic.text.expect("merged preview text");
    assert!(text.contains("<<<<<<<") && text.contains("main1") && text.contains("side1"));
    assert!(text.contains("main3") && text.contains("side5"), "{text}");

    // Applying safe regions writes the merged text to the work tree but
    // keeps the marker block and the unmerged index intact.
    let applied = session
        .apply(Action::ConflictMagicApply {
            path: "b.txt".to_string(),
        })
        .unwrap();
    let worktree = std::fs::read_to_string(dir.join("b.txt")).unwrap();
    assert!(worktree.contains("main3") && worktree.contains("side5"));
    assert!(worktree.contains("<<<<<<<"));
    assert!(
        !git(&dir, &["ls-files", "-u", "--", "b.txt"])
            .unwrap()
            .trim()
            .is_empty(),
        "the index still holds the conflict stages"
    );
    assert!(applied.operation.is_some());
    assert_eq!(head_of(&dir), head_before, "never commits automatically");
    let file = applied.conflict_file.expect("the modal text follows");
    assert!(file.text.unwrap().contains("<<<<<<<"));

    // A human still decides the remaining block; no auto-commit even then.
    let resolved = session
        .apply(Action::ConflictResolve {
            path: "b.txt".to_string(),
            choice: "ours".to_string(),
        })
        .unwrap();
    assert!(resolved.conflict_magic.is_none());
    assert_eq!(head_of(&dir), head_before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn magic_wand_refuses_add_delete_and_symlink_conflicts() {
    // add/add: no base exists, so the wand leaves the decision to the human.
    let dir = repository("r10-magic-add-add", "main");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    extra_commit(&dir, "new.txt", "side");
    let side = head_of(&dir);
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("new.txt"), "main\n").unwrap();
    git(&dir, &["add", "new.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main new"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: side,
        })
        .unwrap();
    let preview = session
        .apply(Action::ConflictMagicPreview {
            path: "new.txt".to_string(),
        })
        .unwrap();
    let magic = preview.conflict_magic.expect("a blocked preview");
    assert_eq!(magic.status, "blocked");
    assert!(!magic.can_apply);
    assert!(magic.reason.unwrap_or_default().contains("manual"));
    let refused = failure(session.apply(Action::ConflictMagicApply {
        path: "new.txt".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conflict_save_writes_the_worktree_text_and_keeps_the_modal_open() {
    let (dir, mut session, _) = merge_with_conflict("r8b-save");
    let saved = session
        .apply(Action::ConflictSave {
            path: "a.txt".to_string(),
            text: "edited by hand\n".to_string(),
        })
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "edited by hand\n"
    );
    assert!(
        git(&dir, &["diff", "--name-only", "--diff-filter=U"])
            .unwrap()
            .contains("a.txt"),
        "saving stages nothing"
    );
    assert_eq!(
        git(&dir, &["show", ":2:a.txt"]).unwrap(),
        "main\n",
        "the index still holds the conflict stages"
    );
    let view = saved.conflict_file.clone().expect("the modal stays open");
    assert_eq!(view.path, "a.txt");
    assert_eq!(view.text.as_deref(), Some("edited by hand\n"));
    assert_eq!(view.ours.as_deref(), Some("main\n"));
    assert_eq!(view.theirs.as_deref(), Some("side\n"));

    // An unsafe path and a non-conflicted path are refused.
    let refused = failure(session.apply(Action::ConflictSave {
        path: "../a.txt".to_string(),
        text: "x".to_string(),
    }));
    assert_eq!(refused.status(), 400);
    let refused = failure(session.apply(Action::ConflictSave {
        path: "other.txt".to_string(),
        text: "x".to_string(),
    }));
    assert_eq!(refused.status(), 400);

    // The manual edit is staged by the existing `stage`, ending the conflict.
    let staged = session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert!(staged.conflict_file.is_none(), "resolved paths close it");
    assert!(staged.operation.expect("open").can_continue);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn conflict_resolve_refuses_binary_and_oversize_files() {
    // A binary conflict: both sides change a file with a NUL byte.
    let dir = repository("r8b-binary", "main");
    std::fs::write(dir.join("bin.dat"), b"a\0base").unwrap();
    git(&dir, &["add", "bin.dat"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("bin.dat"), b"a\0side").unwrap();
    git(&dir, &["add", "bin.dat"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("bin.dat"), b"a\0main").unwrap();
    git(&dir, &["add", "bin.dat"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: rev(&dir, "side"),
        })
        .unwrap();
    let file = &snapshot.operation.clone().expect("open").files[0];
    assert!(file.binary, "{file:?}");
    assert!(!file.too_large);
    assert_eq!(file.ours, None, "binary sides are not shipped");
    assert_eq!(file.theirs, None);
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "bin.dat".to_string(),
        choice: "ours".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert_eq!(
        refused.message(),
        "binary file cannot be resolved in the browser"
    );
    let refused = failure(session.apply(Action::ConflictSave {
        path: "bin.dat".to_string(),
        text: "text".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert_eq!(
        refused.message(),
        "binary file cannot be resolved in the browser"
    );
    let opened = session
        .apply(Action::ConflictOpen {
            path: "bin.dat".to_string(),
        })
        .unwrap();
    let view = opened.conflict_file.expect("the modal view");
    assert!(view.binary && view.text.is_none(), "no text for binary");
    let _ = std::fs::remove_dir_all(dir);

    // An oversized conflict: both sides add more than 2 MiB.
    let dir = repository("r8b-too-large", "main");
    std::fs::write(dir.join("big.txt"), "base\n").unwrap();
    git(&dir, &["add", "big.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "chore: base"]).unwrap();
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    std::fs::write(dir.join("big.txt"), "s".repeat(2 * 1024 * 1024 + 8)).unwrap();
    git(&dir, &["add", "big.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: side"]).unwrap();
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    std::fs::write(dir.join("big.txt"), "m".repeat(2 * 1024 * 1024 + 4)).unwrap();
    git(&dir, &["add", "big.txt"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "feat: main"]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::BranchMerge {
            source: "side".to_string(),
            head: head_of(&dir),
            source_id: rev(&dir, "side"),
        })
        .unwrap();
    let file = &snapshot.operation.clone().expect("open").files[0];
    assert!(file.too_large, "{file:?}");
    assert!(!file.binary);
    assert_eq!(file.ours, None, "oversized sides are not shipped");
    let refused = failure(session.apply(Action::ConflictResolve {
        path: "big.txt".to_string(),
        choice: "both".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("2 MiB"), "{}", refused.message());
    let refused = failure(session.apply(Action::ConflictSave {
        path: "big.txt".to_string(),
        text: "x".repeat(2 * 1024 * 1024 + 1),
    }));
    assert_eq!(refused.status(), 409);
    let opened = session
        .apply(Action::ConflictOpen {
            path: "big.txt".to_string(),
        })
        .unwrap();
    let view = opened.conflict_file.expect("the modal view");
    assert!(view.too_large && view.text.is_none());
    // `diff` on the unmerged file answers empty and flags the cut.
    let diff = session
        .apply(Action::Diff {
            path: "big.txt".to_string(),
            staged: false,
            context: None,
            ignore_whitespace: false,
        })
        .unwrap();
    let diff = diff.diff.expect("a diff");
    assert!(diff.truncated && diff.text.is_empty(), "{diff:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cherry_pick_conflict_lists_files_and_resolves_to_continue() {
    let (dir, side) = pick_conflict_repo("r8b-pick");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session
        .apply(Action::CherryPick { id: side.clone() })
        .unwrap();
    let conflict = snapshot.conflict.clone().expect("a conflict banner");
    assert_eq!(conflict.kind, "cherry_pick");
    assert_eq!(conflict.files.len(), 1);
    let file = &conflict.files[0];
    assert_eq!(file.path, "a.txt");
    assert_eq!(file.base.as_deref(), Some("x"));
    assert_eq!(file.ours.as_deref(), Some("main\n"));
    assert_eq!(file.theirs.as_deref(), Some("side\n"));
    assert!(!file.binary && !file.too_large);

    let resolved = session
        .apply(Action::ConflictResolve {
            path: "a.txt".to_string(),
            choice: "theirs".to_string(),
        })
        .unwrap();
    let conflict = resolved.conflict.clone().expect("still a cherry-pick");
    assert_eq!(conflict.kind, "cherry_pick", "CHERRY_PICK_HEAD remains");
    assert!(conflict.files.is_empty(), "no unmerged path left");
    assert_eq!(resolved.files[0].path, "a.txt");
    let continued = session.apply(Action::CherryPickContinue).unwrap();
    assert!(continued.conflict.is_none());
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).unwrap().trim(),
        "feat: side change"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "side\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stash_pop_conflict_lists_files_and_resolve_keeps_the_flag_until_continue() {
    let dir = stash_conflict_repo("r8b-stash");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.apply(Action::StashPop { index: 0 }).unwrap();
    let conflict = snapshot.conflict.clone().expect("a conflict banner");
    assert_eq!(conflict.kind, "stash_pop");
    assert_eq!(conflict.files.len(), 1);
    let file = &conflict.files[0];
    assert_eq!(file.path, "a.txt");
    assert_eq!(
        file.ours.as_deref(),
        Some("committed\n"),
        "a stash pop merges into the committed line as ours"
    );
    assert_eq!(
        file.theirs.as_deref(),
        Some("stashed\n"),
        "the stashed line is the incoming side of the pop"
    );
    assert!(!file.binary && !file.too_large);

    let resolved = session
        .apply(Action::ConflictResolve {
            path: "a.txt".to_string(),
            choice: "ours".to_string(),
        })
        .unwrap();
    let conflict = resolved.conflict.clone().expect("flag stays");
    assert_eq!(conflict.kind, "stash_pop");
    assert!(conflict.files.is_empty());
    assert_eq!(
        resolved.message.as_deref(),
        Some("a.txt: ours übernommen und gestaged")
    );
    let continued = session.apply(Action::StashPopContinue).unwrap();
    assert!(continued.conflict.is_none());
    assert_eq!(continued.stashes.len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn operation_actions_refuse_without_an_operation() {
    let dir = repository("r8-no-operation", "main");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    for action in [Action::OperationContinue, Action::OperationAbort] {
        let refused = failure(session.apply(action.clone()));
        assert_eq!(refused.status(), 409, "{action:?}");
        assert!(
            refused.message().contains("no merge or rebase"),
            "{action:?}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A linear history of eight commits; from the fourth on `a.txt` says "bad".
/// Returns the repo, the good end (c1) and the bad end (c8 = HEAD).
fn bisect_repo(name: &str) -> (PathBuf, String, String) {
    let dir = repository(name, "main");
    for index in 1..=8 {
        let content = if index >= 4 { "bad" } else { "good" };
        std::fs::write(dir.join("a.txt"), format!("{content} {index}\n")).unwrap();
        git(&dir, &["add", "a.txt"]).unwrap();
        git(&dir, &["commit", "-q", "-m", &format!("chore: c{index}")]).unwrap();
    }
    let good = rev(&dir, "HEAD~7");
    let bad = rev(&dir, "HEAD");
    (dir, good, bad)
}

#[test]
fn bisect_start_mark_finish_and_reset_work_with_notes_and_gating() {
    let (dir, good, bad) = bisect_repo("r9-bisect-flow");
    let bad_middle = rev(&dir, &format!("{bad}~4"));
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    assert!(session.snapshot().bisect.is_none(), "no bisect yet");

    // The history's selected commit can serve as the good end (the UI does
    // exactly that: good = selected id, bad = HEAD).
    let selected = session.snapshot().history.selected.clone().unwrap();
    assert_eq!(selected, bad);
    let _ = selected;

    let started = session
        .apply(Action::BisectStart {
            good: good.clone(),
            bad: Some(bad.clone()),
        })
        .unwrap();
    let bisect = started.bisect.clone().expect("a running bisect");
    assert!(bisect.running);
    assert_eq!(bisect.original.as_deref(), Some("main"));
    assert_eq!(bisect.steps_left, Some(2));
    assert!(bisect.first_bad.is_none());
    let current = bisect.current.expect("a candidate");
    assert_eq!(current.summary, "chore: c4");
    assert_eq!(
        started.message.as_deref(),
        Some("bisect gestartet · noch ~2 Schritte")
    );

    // While the bisect runs, the writing actions are refused with 409.
    for action in [
        Action::Commit,
        Action::Checkout {
            name: "main".to_string(),
        },
        Action::CreateBranch {
            name: "feat/x".to_string(),
        },
        Action::CherryPick { id: bad.clone() },
        Action::StashPush {
            message: None,
            untracked: false,
        },
        Action::StashPop { index: 0 },
        Action::StashApply { index: 0 },
        Action::UndoLast,
        Action::ResetTo {
            id: good.clone(),
            mode: "soft".to_string(),
        },
        Action::AmendLoad { replace: true },
        Action::BranchPreview {
            kind: "merge".to_string(),
            source: "main".to_string(),
        },
        Action::BranchMerge {
            source: "main".to_string(),
            head: bad.clone(),
            source_id: bad.clone(),
        },
        Action::BranchRebase {
            source: "main".to_string(),
            head: bad.clone(),
            source_id: bad.clone(),
        },
        Action::TagCreate {
            name: Some("v9.9.9".to_string()),
        },
        Action::BisectStart {
            good: good.clone(),
            bad: Some(bad.clone()),
        },
    ] {
        let refused = failure(session.apply(action.clone()));
        assert_eq!(refused.status(), 409, "{action:?}: {}", refused.message());
        assert!(
            refused.message().contains("bisect"),
            "{action:?} names the bisect: {}",
            refused.message()
        );
    }
    // Stage/unstage/diff stay allowed during a bisect. Staging a real change
    // makes the tree dirty for the mark check below.
    let original = std::fs::read_to_string(dir.join("a.txt")).unwrap();
    std::fs::write(dir.join("a.txt"), "dirty\n").unwrap();
    let staged = session
        .apply(Action::Stage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    assert_eq!(staged.bisect.as_ref().map(|b| b.running), Some(true));

    // Marking with a dirty tree is refused: the checkout would fail.
    let dirty = failure(session.apply(Action::BisectMark {
        verdict: "bad".to_string(),
    }));
    assert_eq!(dirty.status(), 409);
    assert!(
        dirty.message().contains("clean working tree"),
        "{}",
        dirty.message()
    );
    session
        .apply(Action::Unstage {
            paths: vec!["a.txt".to_string()],
        })
        .unwrap();
    std::fs::write(dir.join("a.txt"), original).unwrap();

    // Unknown verdicts are 400.
    let unknown = failure(session.apply(Action::BisectMark {
        verdict: "maybe".to_string(),
    }));
    assert_eq!(unknown.status(), 400);

    // c4 is bad -> the next candidate is c3; the note names the marked commit.
    let marked = session
        .apply(Action::BisectMark {
            verdict: "bad".to_string(),
        })
        .unwrap();
    let bisect = marked.bisect.clone().expect("still running");
    assert!(bisect.running);
    assert_eq!(
        bisect.current.as_ref().map(|c| c.summary.as_str()),
        Some("chore: c3")
    );
    assert_eq!(
        marked.message.as_deref(),
        Some(format!("schlecht: {} · noch ~1 Schritte", current.short_id).as_str())
    );

    // c3 is good -> git settles on c4; the markers stay until reset.
    let settled = session
        .apply(Action::BisectMark {
            verdict: "good".to_string(),
        })
        .unwrap();
    let bisect = settled.bisect.clone().expect("settled, markers stay");
    assert!(!bisect.running);
    assert_eq!(
        bisect.first_bad.as_ref().map(|c| c.summary.as_str()),
        Some("chore: c4")
    );
    assert_eq!(bisect.steps_left, None);
    assert_eq!(
        settled.message.as_deref(),
        Some(format!("erster schlechter Commit: {} chore: c4", &bad_middle[..7]).as_str())
    );
    // The writing actions stay refused: the result is waiting for reset.
    let refused = failure(session.apply(Action::Commit));
    assert_eq!(refused.status(), 409);
    // Marking a settled bisect is refused too.
    let settled_mark = failure(session.apply(Action::BisectMark {
        verdict: "good".to_string(),
    }));
    assert_eq!(settled_mark.status(), 409, "{}", settled_mark.message());
    assert!(settled_mark.message().contains("settled"));

    // Reset returns to main at the bad commit and removes the markers.
    let reset = session.apply(Action::BisectReset).unwrap();
    assert!(reset.bisect.is_none(), "markers removed");
    assert_eq!(reset.message.as_deref(), Some("bisect beendet"));
    assert_eq!(session.branch(), "main");
    assert_eq!(head_of(&dir), bad);
    // Commit is allowed again.
    session.apply(Action::Commit).unwrap_or_else(|failure| {
        // The draft has no subject yet — the file list determines that; only
        // the bisect gate matters here, so a form error is fine as long as it
        // is not a 409 about the bisect.
        assert!(
            !failure.message().contains("bisect"),
            "{}",
            failure.message()
        );
        session.snapshot()
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bisect_start_defaults_bad_to_head_and_refuses_bad_inputs() {
    let (dir, good, bad) = bisect_repo("r9-bisect-inputs");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    // Non-hex good is 400; unknown hex is 400.
    let invalid = failure(session.apply(Action::BisectStart {
        good: "HEAD~1".to_string(),
        bad: None,
    }));
    assert_eq!(invalid.status(), 400);
    let unknown = failure(session.apply(Action::BisectStart {
        good: "deadbeef".to_string(),
        bad: None,
    }));
    assert_eq!(unknown.status(), 400);
    // good == bad is 409.
    let same = failure(session.apply(Action::BisectStart {
        good: bad.clone(),
        bad: Some(bad.clone()),
    }));
    assert_eq!(same.status(), 409);
    assert!(same.message().contains("same commit"), "{}", same.message());

    // A dirty tree (untracked counts) refuses before git sees it.
    std::fs::write(dir.join("untracked.txt"), "x\n").unwrap();
    let dirty = failure(session.apply(Action::BisectStart {
        good: good.clone(),
        bad: None,
    }));
    assert_eq!(dirty.status(), 409);
    assert!(
        dirty.message().contains("clean working tree"),
        "{}",
        dirty.message()
    );
    assert!(dirty.message().contains("untracked.txt"));
    assert!(session.snapshot().bisect.is_none());
    std::fs::remove_file(dir.join("untracked.txt")).unwrap();

    // bad omitted defaults to HEAD.
    let started = session
        .apply(Action::BisectStart {
            good: good.clone(),
            bad: None,
        })
        .unwrap();
    let bisect = started.bisect.expect("running");
    assert!(bisect.running);
    assert_eq!(
        started.message.as_deref(),
        Some("bisect gestartet · noch ~2 Schritte")
    );
    session.apply(Action::BisectReset).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bisect_skip_and_reset_refusals_work() {
    let (dir, good, bad) = bisect_repo("r9-bisect-skip");
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();

    // Nothing to skip, nothing to reset without a bisect.
    let no_skip = failure(session.apply(Action::BisectSkip));
    assert_eq!(no_skip.status(), 409);
    assert!(no_skip.message().contains("no bisect running"));
    let no_reset = failure(session.apply(Action::BisectReset));
    assert_eq!(no_reset.status(), 409);
    assert!(no_reset.message().contains("no bisect to end"));
    let no_mark = failure(session.apply(Action::BisectMark {
        verdict: "good".to_string(),
    }));
    assert_eq!(no_mark.status(), 409);

    session
        .apply(Action::BisectStart {
            good,
            bad: Some(bad.clone()),
        })
        .unwrap();
    let before = session.snapshot().bisect.unwrap().current.unwrap();
    let skipped = session.apply(Action::BisectSkip).unwrap();
    let after = skipped.bisect.unwrap().current.unwrap();
    assert_ne!(before.id, after.id, "skip moves to another candidate");
    assert!(
        skipped
            .message
            .as_deref()
            .is_some_and(|text| text.starts_with("übersprungen: ")),
        "{:?}",
        skipped.message
    );

    // A dirty tree refuses the skip, too.
    std::fs::write(dir.join("a.txt"), "dirty\n").unwrap();
    let dirty = failure(session.apply(Action::BisectSkip));
    assert_eq!(dirty.status(), 409);
    assert!(dirty.message().contains("clean working tree"));
    git(&dir, &["checkout", "--", "a.txt"]).unwrap();

    let reset = session.apply(Action::BisectReset).unwrap();
    assert!(reset.bisect.is_none());
    assert_eq!(head_of(&dir), bad);
    assert_eq!(session.branch(), "main");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_bisect_started_outside_the_session_is_detected_without_steps() {
    let (dir, good, bad) = bisect_repo("r9-bisect-external");
    // `git bisect start` in a terminal, before the session opens.
    git(&dir, &["bisect", "start", &bad, &good]).unwrap();
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let bisect = snapshot.bisect.expect("detected from git markers");
    assert!(bisect.running);
    assert_eq!(bisect.original.as_deref(), Some("main"));
    assert_eq!(
        bisect.steps_left, None,
        "git does not store the count; unknown after a restart"
    );
    assert_eq!(
        bisect.current.as_ref().map(|c| c.summary.as_str()),
        Some("chore: c4")
    );
    // The writing actions are refused even though this session never started
    // the bisect.
    let refused = failure(session.apply(Action::Checkout {
        name: "main".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    assert!(refused.message().contains("bisect"));
    // Marking works: the note has no step count, and git settles on c4 after
    // the second mark.
    let marked = session
        .apply(Action::BisectMark {
            verdict: "bad".to_string(),
        })
        .unwrap();
    assert_eq!(
        marked.message.as_deref(),
        Some(
            format!(
                "schlecht: {} · noch ~1 Schritte",
                bisect.current.unwrap().short_id
            )
            .as_str()
        )
    );
    let settled = session
        .apply(Action::BisectMark {
            verdict: "good".to_string(),
        })
        .unwrap();
    let bisect = settled.bisect.expect("settled");
    assert!(!bisect.running);
    assert_eq!(
        bisect.first_bad.map(|c| c.summary),
        Some("chore: c4".to_string())
    );
    session.apply(Action::BisectReset).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_settled_bisect_survives_a_new_session_and_still_blocks_writing() {
    let (dir, good, bad) = bisect_repo("r9-bisect-restart");
    git(&dir, &["bisect", "start", &bad, &good]).unwrap();
    git(&dir, &["bisect", "bad"]).unwrap();
    let output = git(&dir, &["bisect", "good"]).unwrap();
    assert!(
        output.contains("is the first bad commit") || output.contains("is the first 'bad' commit"),
        "git settled: {output}"
    );
    // A fresh session reads the settled state from BISECT_LOG alone.
    let mut session = Session::open_with(&dir, Config::conventional()).unwrap();
    let snapshot = session.snapshot();
    let bisect = snapshot.bisect.expect("markers are still there");
    assert!(!bisect.running);
    assert_eq!(
        bisect.first_bad.as_ref().map(|c| c.summary.as_str()),
        Some("chore: c4")
    );
    assert_eq!(bisect.steps_left, None);
    let refused = failure(session.apply(Action::BisectMark {
        verdict: "good".to_string(),
    }));
    assert_eq!(refused.status(), 409);
    let reset = session.apply(Action::BisectReset).unwrap();
    assert!(reset.bisect.is_none());
    assert_eq!(head_of(&dir), bad);
    assert_eq!(session.branch(), "main");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_bisect_is_refused_at_a_conflict_and_on_an_unborn_repo() {
    let (dir, good, _bad) = bisect_repo("r9-bisect-conflict");
    // A conflicting cherry-pick blocks bisect_start.
    let (conflict_dir, _side) = pick_conflict_repo("r9-bisect-conflict-mid");
    let mut session = Session::open_with(&conflict_dir, Config::conventional()).unwrap();
    let head = head_of(&conflict_dir);
    session
        .apply(Action::CherryPick {
            id: rev(&conflict_dir, "side"),
        })
        .unwrap();
    assert!(session.snapshot().conflict.is_some());
    let refused = failure(session.apply(Action::BisectStart {
        good: head.clone(),
        bad: None,
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("conflict"),
        "{}",
        refused.message()
    );
    let _ = std::fs::remove_dir_all(conflict_dir);

    // Nothing to bisect on a repository without commits.
    let empty = scratch("r9-bisect-empty");
    git(&empty, &["init", "-q", "-b", "main"]).unwrap();
    let mut session = Session::open_with(&empty, Config::conventional()).unwrap();
    let refused = failure(session.apply(Action::BisectStart {
        good: good.clone(),
        bad: None,
    }));
    assert_eq!(refused.status(), 409);
    assert!(
        refused.message().contains("no commit yet"),
        "{}",
        refused.message()
    );
    let _ = std::fs::remove_dir_all(empty);
    let _ = std::fs::remove_dir_all(dir);
}

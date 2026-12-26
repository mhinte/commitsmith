use std::path::PathBuf;

use super::input::{Code, Key, Modifiers};
use super::repo::RepoInfo;
use super::{App, Effect, Field, Focus, Section};
use crate::infrastructure::config::Config;

fn app() -> App {
    App::new(Config::conventional(), None, false)
}

fn app_in_branch(branch: &str) -> App {
    App::new(
        Config::conventional(),
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: branch.to_string(),
        }),
        false,
    )
}

fn press(app: &mut App, code: Code) {
    app.handle_key(Key::new(code, Modifiers::NONE));
}

/// The finishing key: Ctrl+C creates the message (commit or write).
fn press_ctrl(app: &mut App, c: char) {
    app.handle_key(Key::new(Code::Char(c), Modifiers::CONTROL));
}

#[test]
fn it_starts_in_commit_with_the_sidebar_focused() {
    let app = app();
    assert_eq!(app.section(), Section::Commit);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit());
    assert_eq!(app.value(Field::Type), "feat");
}

#[test]
fn the_sidebar_arrows_move_the_section() {
    let mut app = app();
    press(&mut app, Code::Up);
    assert_eq!(app.section(), Section::Commit, "clamped at the top");
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::Branches);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::History, "clamped at the bottom");
}

#[test]
fn enter_opens_the_first_stop_of_the_commit_section() {
    let mut app = app();
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    assert_eq!(app.section(), Section::Commit);
}

#[test]
fn tab_walks_every_stop_and_wraps() {
    let mut app = app();
    // The sidebar does not open with Tab; Enter does.
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Sidebar, "tab is inert on the sidebar");
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    let expected = [
        Focus::Field(Field::Scope),
        Focus::Field(Field::Subject),
        Focus::Field(Field::Body),
        Focus::Field(Field::Footer),
        Focus::Field(Field::Breaking),
        Focus::Reuse,
        Focus::Field(Field::Type),
    ];
    for stop in expected {
        press(&mut app, Code::Tab);
        assert_eq!(app.focus(), stop);
    }
}

#[test]
fn shift_tab_walks_the_stops_backwards() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Reuse, "the last stop comes first");
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Field(Field::Breaking));
}

#[test]
fn enter_on_history_opens_the_log_and_tab_walks_the_stops() {
    let mut app = app();
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::History);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Log);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Details);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Log, "tab stays inside the section");
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Log, "esc steps back inside the section");
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar, "a second esc is the way out");
}

#[test]
fn esc_returns_to_the_sidebar_before_it_quits() {
    let mut app = app();
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit(), "the first esc only leaves the field");
    press(&mut app, Code::Esc);
    assert!(app.should_quit());
}

#[test]
fn plain_digits_are_ignored() {
    let mut app = app();
    press(&mut app, Code::Char('2'));
    assert_eq!(app.section(), Section::Commit);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Char('3'));
    assert_eq!(app.section(), Section::Commit);
}

#[test]
fn it_keeps_the_repo_it_was_given() {
    let repo = RepoInfo {
        root: PathBuf::from("/tmp/example"),
        branch: "main".to_string(),
    };
    let app = App::new(Config::conventional(), Some(repo), false);
    assert_eq!(app.repo().map(|r| r.branch.as_str()), Some("main"));
    assert_eq!(
        app.config().types().len(),
        Config::conventional().types().len()
    );
}

#[test]
fn the_fields_have_their_order_labels_and_multiline_flags() {
    let labels: Vec<&str> = Field::ALL.iter().map(|field| field.label()).collect();
    assert_eq!(
        labels,
        ["type", "scope", "subject", "body", "footer", "breaking"]
    );
    let multiline: Vec<&str> = Field::ALL
        .iter()
        .filter(|field| field.multiline())
        .map(|field| field.label())
        .collect();
    assert_eq!(multiline, ["body", "footer", "breaking"]);
}

#[test]
fn a_field_can_be_found_by_the_name_an_issue_uses() {
    assert_eq!(Field::from_name("subject"), Some(Field::Subject));
    assert_eq!(Field::from_name("footer"), Some(Field::Footer));
    assert_eq!(Field::from_name("header"), None);
}

#[test]
fn a_new_app_validates_the_empty_form() {
    let app = app();
    assert!(app.outcome().is_none());
    let errors: Vec<&str> = app
        .issues()
        .iter()
        .filter(|issue| issue.severity == crate::domain::validate::Severity::Error)
        .map(|issue| issue.field)
        .collect();
    assert!(errors.contains(&"subject"), "issues: {:?}", app.issues());
    assert_eq!(app.value(Field::Footer), "", "no branch, no footer");
}

#[test]
fn the_branch_decides_type_and_footer() {
    let app = app_in_branch("feature/ABC-12");
    assert_eq!(app.value(Field::Type), "feat");
    assert_eq!(app.value(Field::Footer), "Refs ABC-12");
}

#[test]
fn a_branch_without_a_ticket_leaves_the_footer_empty() {
    let app = app_in_branch("main");
    assert_eq!(app.value(Field::Footer), "");
    assert_eq!(app.value(Field::Type), "feat");
}

#[test]
fn the_footer_is_either_the_co_author_or_the_ticket() {
    let mut config = Config::conventional();
    config.user = Some("Marc Hinte".to_string());
    config.prefix = Some("himar".to_string());
    let repo = || {
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: "feature/ABC-12".to_string(),
        })
    };
    let with_co_author = App::new(config.clone(), repo(), false);
    assert_eq!(
        with_co_author.value(Field::Footer),
        "Co-authored-by: himar",
        "no ticket line next to the co-author"
    );
    config.co_author = false;
    let without_co_author = App::new(config, repo(), false);
    assert_eq!(without_co_author.value(Field::Footer), "Refs ABC-12");
}

#[test]
fn typing_a_subject_revalidates() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    for c in "add the thing".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.value(Field::Subject), "add the thing");
    assert!(
        app.issues().iter().all(|issue| issue.field != "subject"),
        "issues: {:?}",
        app.issues()
    );
}

#[test]
fn typing_lands_in_the_focused_field() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    for c in "api".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
    assert_eq!(app.value(Field::Scope), "api");
    assert_eq!(app.value(Field::Subject), "");
}

#[test]
fn typing_in_the_type_field_changes_nothing() {
    let mut app = app();
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    for c in "xyz".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.value(Field::Type), "feat");
}

#[test]
fn left_right_cycle_the_type_but_move_the_cursor_in_text() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Right);
    assert_ne!(app.value(Field::Type), "feat");
    press(&mut app, Code::Left);
    assert_eq!(app.value(Field::Type), "feat");

    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    for c in "abc".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Left);
    assert_eq!(app.cursor(Field::Subject), 2);
    press(&mut app, Code::Home);
    assert_eq!(app.cursor(Field::Subject), 0);
    press(&mut app, Code::End);
    assert_eq!(app.cursor(Field::Subject), 3);
}

#[test]
fn enter_moves_on_in_single_line_fields_and_breaks_lines_in_multiline() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Body));
    for c in "one".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    for c in "two".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.focus(), Focus::Field(Field::Body));
    assert_eq!(app.value(Field::Body), "one\ntwo");
}

#[test]
fn arrows_move_between_fields_outside_multiline() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Down);
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
    press(&mut app, Code::Up);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    press(&mut app, Code::Up);
    assert_eq!(
        app.focus(),
        Focus::Field(Field::Type),
        "up in the first field does not walk into the sidebar"
    );
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
}

#[test]
fn backspace_and_delete_edit_at_the_cursor() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    for c in "abc".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Backspace);
    assert_eq!(app.value(Field::Subject), "ab");
    press(&mut app, Code::Home);
    press(&mut app, Code::Delete);
    assert_eq!(app.value(Field::Subject), "b");
}

#[test]
fn ctrl_and_alt_chars_are_ignored() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    app.handle_key(Key::new(Code::Char('x'), Modifiers::CONTROL));
    app.handle_key(Key::new(Code::Char('y'), Modifiers::ALT));
    assert_eq!(app.value(Field::Subject), "");
}

#[test]
fn emptying_the_footer_seeds_it_again() {
    let mut app = app_in_branch("feature/ABC-12");
    assert_eq!(app.value(Field::Footer), "Refs ABC-12");
    press(&mut app, Code::Enter);
    for _ in 0..4 {
        press(&mut app, Code::Tab);
    }
    assert_eq!(app.focus(), Focus::Field(Field::Footer));
    press(&mut app, Code::End);
    for _ in 0.."Refs ABC-12".len() {
        press(&mut app, Code::Backspace);
    }
    assert_eq!(
        app.value(Field::Footer),
        "Refs ABC-12",
        "the branch seeds again"
    );
}

#[test]
fn a_typed_footer_is_not_overwritten() {
    let mut app = app_in_branch("feature/ABC-12");
    press(&mut app, Code::Enter);
    for _ in 0..4 {
        press(&mut app, Code::Tab);
    }
    press(&mut app, Code::End);
    for c in " and more".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.value(Field::Footer), "Refs ABC-12 and more");
}

fn past(
    kind: Option<&str>,
    scope: Option<&str>,
    summary: &str,
) -> crate::domain::history::PastCommit {
    crate::domain::history::PastCommit {
        short_id: "abc1234".to_string(),
        id: "abc1234deadbeef".to_string(),
        author: "P".to_string(),
        date: "2026-12-26".to_string(),
        summary: summary.to_string(),
        kind: kind.map(str::to_string),
        scope: scope.map(str::to_string),
        ..crate::domain::history::PastCommit::default()
    }
}

fn app_with_history(history: Vec<crate::domain::history::PastCommit>) -> App {
    let mut app = app();
    app.set_history(history);
    app
}

fn app_with_scopes(scopes: &[&str]) -> App {
    let mut config = Config::conventional();
    config.scopes = scopes.iter().map(|scope| (*scope).to_string()).collect();
    App::new(config, None, false)
}

/// Walks from the sidebar to `target` with Tab.
fn walk_to(app: &mut App, target: Focus) {
    // Enter opens the section from the sidebar; Tab only walks inside it.
    if app.focus() == Focus::Sidebar && target != Focus::Sidebar {
        press(app, Code::Enter);
        if app.focus() == target {
            return;
        }
    }
    for _ in 0..12 {
        press(app, Code::Tab);
        if app.focus() == target {
            return;
        }
    }
    panic!("did not reach {target:?}, stopped at {:?}", app.focus());
}

fn open_type_picker(app: &mut App) {
    press(app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    press(app, Code::Enter);
}

#[test]
fn enter_on_type_opens_the_picker() {
    let mut app = app();
    open_type_picker(&mut app);
    let overlay = app.overlay().expect("the picker is open");
    assert_eq!(overlay.title(), "type");
    assert_eq!(overlay.selected(), 0, "the marker sits on the current type");
    assert_eq!(overlay.len(), app.config().types().len());
}

#[test]
fn picking_a_type_sets_it_and_moves_on() {
    let mut app = app();
    let names = app.config().type_names();
    open_type_picker(&mut app);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Type), names[1]);
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
    assert!(app.overlay().is_none());
}

#[test]
fn digits_pick_directly_in_the_picker() {
    let mut app = app();
    let names = app.config().type_names();
    open_type_picker(&mut app);
    press(&mut app, Code::Char('2'));
    assert_eq!(app.value(Field::Type), names[1]);
    assert!(app.overlay().is_none());
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
}

#[test]
fn esc_closes_the_overlay_and_keeps_the_focus() {
    let mut app = app();
    open_type_picker(&mut app);
    press(&mut app, Code::Esc);
    assert!(app.overlay().is_none());
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    assert!(!app.should_quit());
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit());
}

#[test]
fn tab_does_nothing_while_an_overlay_is_open() {
    let mut app = app();
    open_type_picker(&mut app);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Field(Field::Type));
    assert!(app.overlay().is_some());
}

#[test]
fn the_overlay_selection_clamps_at_both_ends() {
    let mut app = app();
    let last = app.config().types().len() - 1;
    open_type_picker(&mut app);
    press(&mut app, Code::Up);
    assert_eq!(app.overlay().unwrap().selected(), 0);
    for _ in 0..last + 5 {
        press(&mut app, Code::Down);
    }
    assert_eq!(app.overlay().unwrap().selected(), last);
}

#[test]
fn scope_picker_opens_only_with_configured_scopes() {
    let mut plain = app();
    walk_to(&mut plain, Focus::Field(Field::Scope));
    press(&mut plain, Code::Enter);
    assert!(plain.overlay().is_none());
    assert_eq!(plain.focus(), Focus::Field(Field::Subject));

    let mut with_scopes = app_with_scopes(&["api", "ui"]);
    walk_to(&mut with_scopes, Focus::Field(Field::Scope));
    press(&mut with_scopes, Code::Enter);
    assert_eq!(with_scopes.overlay().unwrap().title(), "scope");
    press(&mut with_scopes, Code::Down);
    press(&mut with_scopes, Code::Enter);
    assert_eq!(with_scopes.value(Field::Scope), "ui");
    assert_eq!(with_scopes.focus(), Focus::Field(Field::Subject));
}

#[test]
fn enter_on_reuse_lists_the_history_and_fills_the_form() {
    let mut app = app_with_history(vec![past(Some("fix"), Some("api"), "repair the route")]);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    assert_eq!(app.overlay().unwrap().title(), "reuse");
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Type), "fix");
    assert_eq!(app.value(Field::Scope), "api");
    assert_eq!(app.value(Field::Subject), "repair the route");
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    assert!(app.overlay().is_none());
}

#[test]
fn reusing_a_plain_commit_keeps_the_first_type_and_the_subject() {
    let mut app = app_with_history(vec![past(None, None, "wip")]);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Type), "feat", "the first type takes over");
    assert_eq!(app.value(Field::Scope), "");
    assert_eq!(app.value(Field::Subject), "wip");
    assert!(
        !app.issues().iter().any(|issue| issue.field == "type"
            && issue.severity == crate::domain::validate::Severity::Error),
        "no type error any more: {:?}",
        app.issues()
    );
}

#[test]
fn reusing_a_commit_with_a_foreign_type_falls_back_to_the_first() {
    let mut app = app_with_history(vec![past(Some("wip"), None, "scratch")]);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Type), "feat");
    assert_eq!(app.value(Field::Subject), "scratch");
}

#[test]
fn reuse_reseeds_the_footer_and_clears_breaking() {
    let mut app = app_in_branch("feature/ABC-12");
    app.set_history(vec![past(Some("feat"), Some("api"), "speed it up")]);
    walk_to(&mut app, Focus::Field(Field::Breaking));
    for c in "hooks changed".chars() {
        press(&mut app, Code::Char(c));
    }
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Breaking), "");
    assert_eq!(app.value(Field::Footer), "Refs ABC-12");
}

#[test]
fn an_empty_history_says_so_instead_of_freezing() {
    let mut app = app();
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    assert!(app.overlay().is_none());
    assert_eq!(app.focus(), Focus::Reuse);
    assert_eq!(
        app.message(),
        Some("no git repository to reuse commits from"),
        "the key answers instead of doing nothing"
    );
    // And the row is no dead end: arrows move on, and stop at the ends.
    press(&mut app, Code::Up);
    assert_eq!(app.focus(), Focus::Field(Field::Breaking));
    press(&mut app, Code::Down);
    assert_eq!(app.focus(), Focus::Reuse);
    press(&mut app, Code::Down);
    assert_eq!(
        app.focus(),
        Focus::Reuse,
        "down on the last station stays there"
    );
}

#[test]
fn the_overlay_rows_carry_numbers_emoji_and_labels() {
    use crate::application::overlay::Overlay;
    let items = Config::conventional().types().to_vec();
    let with_emoji = Overlay::Type {
        items: items.clone(),
        selected: 0,
    }
    .rows(true, 40);
    assert!(with_emoji[0].starts_with("1 "), "{:?}", with_emoji[0]);
    assert!(with_emoji[0].contains("feat"));
    assert!(with_emoji[0].contains('✨'), "{:?}", with_emoji[0]);
    let plain = Overlay::Type { items, selected: 0 }.rows(false, 40);
    assert!(!plain[0].contains('✨'));
    assert!(plain[0].contains("a new feature"));

    let scopes = Overlay::Scope {
        items: vec!["api".to_string(), "ui".to_string()],
        selected: 0,
    }
    .rows(true, 40);
    assert_eq!(scopes, ["1 api", "2 ui"]);

    let reuse = Overlay::Reuse {
        commits: vec![past(Some("feat"), Some("api"), "speed it up")],
        selected: 0,
    }
    .rows(false, 60);
    assert!(reuse[0].contains("abc1234"), "{:?}", reuse[0]);
    assert!(reuse[0].contains("feat(api)"), "{:?}", reuse[0]);
    assert!(reuse[0].contains("speed it up"), "{:?}", reuse[0]);
}

fn type_subject(app: &mut App, text: &str) {
    walk_to(app, Focus::Field(Field::Subject));
    for c in text.chars() {
        press(app, Code::Char(c));
    }
}

#[test]
fn committing_with_errors_stays_open_and_focuses_the_first_error() {
    let mut app = app();
    press_ctrl(&mut app, 'c');
    assert!(app.outcome().is_none());
    assert!(!app.should_quit());
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
}

#[test]
fn warnings_do_not_block() {
    let mut app = app();
    type_subject(&mut app, "Add the thing");
    press_ctrl(&mut app, 'c');
    assert_eq!(
        app.outcome(),
        Some(&super::Outcome::Write("feat: Add the thing".to_string()))
    );
    assert!(app.should_quit());
}

#[test]
fn a_clean_commit_sets_the_outcome_and_quits() {
    let mut app = app();
    type_subject(&mut app, "add the thing");
    press_ctrl(&mut app, 'c');
    assert_eq!(
        app.outcome(),
        Some(&super::Outcome::Write("feat: add the thing".to_string()))
    );
    assert!(app.should_quit());
}

#[test]
fn with_commit_mode_the_outcome_commits() {
    let mut app = App::new(Config::conventional(), None, true);
    type_subject(&mut app, "add the thing");
    press_ctrl(&mut app, 'c');
    assert_eq!(
        app.outcome(),
        Some(&super::Outcome::Commit("feat: add the thing".to_string()))
    );
}

#[test]
fn the_trailing_period_is_repaired_on_commit() {
    let mut app = app();
    type_subject(&mut app, "add the thing.");
    press_ctrl(&mut app, 'c');
    assert_eq!(
        app.outcome(),
        Some(&super::Outcome::Write("feat: add the thing".to_string()))
    );
    assert!(
        app.fixes().iter().any(|fix| fix.contains("period")),
        "fixes: {:?}",
        app.fixes()
    );
}

#[test]
fn fixes_are_cleared_by_the_next_edit() {
    let mut app = app();
    type_subject(&mut app, &format!("{}.", "x".repeat(80)));
    press_ctrl(&mut app, 'c');
    assert!(app.outcome().is_none(), "80 characters are still an error");
    assert!(!app.should_quit());
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    assert!(!app.fixes().is_empty(), "the repair reports the period");
    press(&mut app, Code::Backspace);
    assert!(app.fixes().is_empty());
}

#[test]
fn a_second_attempt_does_not_show_fixes_from_the_first() {
    let mut app = app();
    type_subject(&mut app, &format!("{}.", "x".repeat(80)));
    press_ctrl(&mut app, 'c');
    assert!(!app.fixes().is_empty());
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    press_ctrl(&mut app, 'c');
    assert!(
        app.fixes().is_empty(),
        "nothing was repaired this time: {:?}",
        app.fixes()
    );
}

// --- slice 3: branches, staging, diff ------------------------------------------------

use crate::domain::workspace::{BranchInfo, BranchOverview, ChangedFile, FileState};

fn local(name: &str, is_head: bool) -> BranchInfo {
    BranchInfo {
        name: name.to_string(),
        is_head,
        is_remote: false,
        upstream: None,
    }
}

fn remote(name: &str) -> BranchInfo {
    BranchInfo {
        name: name.to_string(),
        is_head: false,
        is_remote: true,
        upstream: None,
    }
}

fn dirty(path: &str, index: Option<FileState>, worktree: Option<FileState>) -> ChangedFile {
    ChangedFile::new(path, index, worktree)
}

fn moved() -> ChangedFile {
    ChangedFile::new("new.txt", Some(FileState::Renamed), None).with_origin("old.txt")
}

fn drain(app: &mut App) -> Vec<Effect> {
    let mut effects = Vec::new();
    while let Some(effect) = app.take_effect() {
        effects.push(effect);
    }
    effects
}

fn app_in_branches(branches: Vec<BranchInfo>, files: Vec<ChangedFile>) -> App {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches,
        sync: vec![("main".to_string(), 2, 1)],
    });
    app.set_files(files);
    press(&mut app, Code::Down);
    drain(&mut app);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Branches);
    app
}

#[test]
fn ctrl_c_finishes_from_the_sidebar_and_from_any_field() {
    let mut on_sidebar = app();
    type_subject(&mut on_sidebar, "add the thing");
    press(&mut on_sidebar, Code::Esc);
    assert_eq!(on_sidebar.focus(), Focus::Sidebar);
    press_ctrl(&mut on_sidebar, 'c');
    assert_eq!(
        on_sidebar.outcome(),
        Some(&super::Outcome::Write("feat: add the thing".to_string())),
        "Ctrl+C on the sidebar of the commit section finishes"
    );
    assert!(on_sidebar.should_quit());

    let mut in_field = app();
    type_subject(&mut in_field, "add the thing");
    assert!(matches!(in_field.focus(), Focus::Field(_)));
    press_ctrl(&mut in_field, 'c');
    assert!(in_field.outcome().is_some(), "Ctrl+C works in the field");
}

#[test]
fn the_branch_section_keeps_tab_inside_and_esc_leads_out() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    press(&mut app, Code::Tab);
    assert_eq!(
        app.focus(),
        Focus::Branches,
        "the wrap stays in the section"
    );
    app.set_diff("a.txt", false, "l1\nl2");
    assert_eq!(app.focus(), Focus::Diff);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Branches);
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Diff);
    app.close_diff();
    assert_eq!(app.focus(), Focus::Files);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Branches);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
}

#[test]
fn moving_the_selection_keeps_it_inside_the_list() {
    let mut app = app_in_branches(vec![local("main", true), local("feature", false)], vec![]);
    press(&mut app, Code::Up);
    assert_eq!(app.branches().selected, 0);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.branches().selected, 1);
}

#[test]
fn a_reload_keeps_the_selected_path() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("a.txt", None, Some(FileState::Modified)),
            dirty("b.txt", None, Some(FileState::Modified)),
            dirty("c.txt", None, Some(FileState::Modified)),
        ],
    );
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    press(&mut app, Code::Down);
    assert_eq!(app.staging().selected, 1);
    app.set_files(vec![
        dirty("x.txt", None, Some(FileState::Modified)),
        dirty("b.txt", None, Some(FileState::Modified)),
    ]);
    assert_eq!(
        app.staging().selected().map(|file| file.path.as_str()),
        Some("b.txt")
    );
}

#[test]
fn selecting_the_branches_section_asks_for_a_refresh() {
    let mut app = app();
    drain(&mut app);
    press(&mut app, Code::Down);
    assert_eq!(drain(&mut app), vec![Effect::Refresh]);
}

#[test]
fn set_branch_reseeds_the_form() {
    let mut app = App::new(
        Config::conventional(),
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: "main".to_string(),
        }),
        false,
    );
    assert_eq!(app.repo().unwrap().branch, "main");
    assert_eq!(app.value(Field::Footer), "");
    app.set_branch("feature/ABC-12".to_string());
    assert_eq!(app.repo().unwrap().branch, "feature/ABC-12");
    assert_eq!(app.value(Field::Type), "feat");
    assert_eq!(app.value(Field::Footer), "Refs ABC-12");
}

#[test]
fn branch_rows_mark_the_head_and_show_ahead_behind() {
    let mut main = local("main", true);
    main.upstream = Some("origin/main".to_string());
    let app = app_in_branches(
        vec![main, local("feature", false), remote("origin/main")],
        vec![],
    );
    assert_eq!(
        app.branch_rows(),
        ["● main ↑2↓1", "  feature", "  origin/main"],
        "no upstream, no dash; remotes carry no sync label"
    );
    assert_eq!(
        app.branch_states(),
        [
            super::BranchState::Head,
            super::BranchState::Local,
            super::BranchState::Remote,
        ]
    );
}

#[test]
fn the_branch_list_puts_the_head_on_top_and_starts_there() {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches: vec![
            local("feature", false),
            local("zzz", false),
            local("main", true),
            remote("origin/main"),
        ],
        sync: vec![],
    });
    assert_eq!(
        app.branch_rows(),
        ["● main", "  feature", "  zzz", "  origin/main"]
    );
    assert_eq!(
        app.branches().selected().map(|branch| branch.name.as_str()),
        Some("main"),
        "a fresh list starts on the head branch"
    );
}

#[test]
fn a_reload_keeps_the_selected_branch() {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches: vec![local("main", true), local("feature", false)],
        sync: vec![],
    });
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Down);
    assert_eq!(
        app.branches().selected().map(|branch| branch.name.as_str()),
        Some("feature")
    );
    app.set_branches(BranchOverview {
        branches: vec![
            local("main", true),
            local("feature", false),
            local("later", false),
        ],
        sync: vec![],
    });
    assert_eq!(
        app.branches().selected().map(|branch| branch.name.as_str()),
        Some("feature")
    );
}

#[test]
fn the_sidebar_hints_enter_for_the_branches_section() {
    let mut app = app();
    press(&mut app, Code::Down);
    assert!(app.key_hints().contains(&("Enter", "open")));
}

#[test]
fn file_rows_show_state_and_rename() {
    let app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("a.txt", None, Some(FileState::Modified)),
            moved(),
            dirty("new.txt", None, Some(FileState::Untracked)),
            dirty("staged.txt", Some(FileState::Added), None),
        ],
    );
    assert_eq!(
        app.file_rows(),
        [
            " M a.txt",
            "R  old.txt → new.txt",
            "?? new.txt",
            "A  staged.txt"
        ]
    );
}

#[test]
fn enter_on_a_local_branch_checks_it_out() {
    let mut app = app_in_branches(vec![local("main", true), local("feature", false)], vec![]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::Checkout("feature".to_string())]
    );
}

#[test]
fn enter_on_the_head_does_nothing() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Enter);
    assert!(drain(&mut app).is_empty());
}

#[test]
fn enter_on_a_remote_branch_checks_out_its_short_name() {
    let mut app = app_in_branches(vec![local("main", true), remote("origin/feature")], vec![]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::Checkout("feature".to_string())]
    );
}

#[test]
fn space_stages_what_is_unstaged_and_unstages_what_is_staged() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("a.txt", None, Some(FileState::Modified)),
            dirty("staged.txt", Some(FileState::Added), None),
        ],
    );
    press(&mut app, Code::Tab);
    press(&mut app, Code::Char(' '));
    assert_eq!(
        drain(&mut app),
        vec![Effect::Stage(vec!["a.txt".to_string()])]
    );
    press(&mut app, Code::Down);
    press(&mut app, Code::Char(' '));
    assert_eq!(
        drain(&mut app),
        vec![Effect::Unstage(vec!["staged.txt".to_string()])],
        "a staged file goes back out of the index"
    );
}

#[test]
fn moving_the_files_selection_reloads_an_open_diff_without_stealing_focus() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("a.txt", None, Some(FileState::Modified)),
            dirty("b.txt", None, Some(FileState::Modified)),
        ],
    );
    press(&mut app, Code::Tab);
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::LoadDiff {
            path: "a.txt".to_string(),
            staged: false
        }]
    );
    app.set_diff("a.txt", false, "+a");
    assert_eq!(app.focus(), Focus::Diff);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Branches);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    press(&mut app, Code::Down);
    assert_eq!(
        drain(&mut app),
        vec![Effect::LoadDiff {
            path: "b.txt".to_string(),
            staged: false
        }],
        "the diff follows the selection"
    );
    app.set_diff("b.txt", false, "+b");
    assert_eq!(
        app.focus(),
        Focus::Files,
        "reloading a diff keeps the keyboard in the list"
    );
    assert_eq!(app.diff().unwrap().path, "b.txt");
}

#[test]
fn space_stages_both_sides_of_a_move() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![ChangedFile::new("new.txt", None, Some(FileState::Deleted)).with_origin("old.txt")],
    );
    press(&mut app, Code::Tab);
    press(&mut app, Code::Char(' '));
    assert_eq!(
        drain(&mut app),
        vec![Effect::Stage(vec![
            "old.txt".to_string(),
            "new.txt".to_string()
        ])]
    );
}

#[test]
fn r_is_not_bound_because_space_toggles() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("staged.txt", Some(FileState::Added), None),
            dirty("plain.txt", None, Some(FileState::Modified)),
        ],
    );
    press(&mut app, Code::Tab);
    press(&mut app, Code::Char('r'));
    assert!(
        drain(&mut app).is_empty(),
        "one key per action: space toggles, r does nothing"
    );
}

#[test]
fn v_opens_the_diff_for_the_selected_file() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![
            dirty("staged.txt", Some(FileState::Added), None),
            dirty("plain.txt", None, Some(FileState::Modified)),
        ],
    );
    press(&mut app, Code::Tab);
    press(&mut app, Code::Char('v'));
    assert_eq!(
        drain(&mut app),
        vec![Effect::LoadDiff {
            path: "staged.txt".to_string(),
            staged: true
        }]
    );
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::LoadDiff {
            path: "plain.txt".to_string(),
            staged: false
        }]
    );
}

#[test]
fn the_diff_scrolls_and_clamps() {
    let mut app = app_in_branches(vec![local("main", true)], vec![moved()]);
    app.set_diff("a.txt", false, "l1\nl2\nl3");
    app.viewport_mut().diff = 1;
    assert_eq!(app.diff().unwrap().offset, 0);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.diff().unwrap().offset, 2);
    press(&mut app, Code::Down);
    assert_eq!(app.diff().unwrap().offset, 2, "clamped at the last line");
    press(&mut app, Code::PageUp);
    assert_eq!(app.diff().unwrap().offset, 0);
    press(&mut app, Code::Up);
    assert_eq!(app.diff().unwrap().offset, 0);
}

#[test]
fn esc_closes_the_diff_before_it_leaves_the_section() {
    let mut app = app_in_branches(vec![local("main", true)], vec![moved()]);
    app.set_diff("a.txt", false, "l1");
    press(&mut app, Code::Esc);
    assert!(app.diff().is_none());
    assert_eq!(app.focus(), Focus::Files);
    assert!(!app.should_quit());
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Esc);
    assert!(app.should_quit());
}

#[test]
fn v_closes_the_diff_from_inside() {
    let mut app = app_in_branches(vec![local("main", true)], vec![moved()]);
    app.set_diff("a.txt", false, "l1");
    press(&mut app, Code::Char('v'));
    assert!(app.diff().is_none());
    assert_eq!(app.focus(), Focus::Files);
}

#[test]
fn a_new_key_clears_the_message() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    app.set_message("nothing to commit");
    assert_eq!(app.message(), Some("nothing to commit"));
    press(&mut app, Code::Tab);
    assert_eq!(app.message(), None);
}

#[test]
fn n_opens_the_new_branch_field() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    let field = app.new_branch().expect("the field is open");
    assert_eq!(field.text, "");
    assert_eq!(field.cursor, 0);
    assert_eq!(field.ticket, "", "no ticket yet");
    assert_eq!(field.prefix(), "feat", "the first conventional type");
    assert_eq!(
        field.focus_field(),
        super::BranchField::Name,
        "typing starts in the description"
    );
}

#[test]
fn tab_cycles_the_branch_type_and_enter_slugs_the_description() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    // Name -> Type; the type line takes the arrows, not the text.
    press(&mut app, Code::Tab);
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Type
    );
    press(&mut app, Code::Right);
    press(&mut app, Code::Right);
    assert_eq!(app.new_branch().unwrap().prefix(), "hotfix");
    // Type -> Ticket -> Name
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Name
    );
    for c in "Fix the Parser Crash".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch(
            "hotfix/fix-the-parser-crash".to_string()
        )]
    );
}

#[test]
fn a_ticket_enters_the_branch_name_and_the_slug_keeps_working() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Tab); // Name -> Type
    press(&mut app, Code::Tab); // Type -> Ticket
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Ticket
    );
    for c in "1234".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(
        app.new_branch().unwrap().lead("TICKET"),
        "feat/TICKET-1234/",
        "the bare number gets the configured prefix"
    );
    press(&mut app, Code::Tab); // Ticket -> Name
    for c in "Add login page".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch(
            "feat/TICKET-1234/add-login-page".to_string()
        )]
    );
}

#[test]
fn a_bad_ticket_keeps_the_popup_open_with_the_reason() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    for c in "a thing".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Tab); // Name -> Type
    press(&mut app, Code::Tab); // Type -> Ticket
    for c in "12 34".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert!(drain(&mut app).is_empty(), "nothing was created");
    assert!(app.new_branch().is_some(), "the popup stays open");
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Ticket,
        "the keyboard goes back to the ticket line"
    );
    assert!(
        app.message()
            .is_some_and(|m| m.starts_with("`12 34` is not a ticket")),
        "message was {:?}",
        app.message()
    );
}

#[test]
fn enter_on_the_ticket_line_without_a_description_lands_in_the_name() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Tab); // Name -> Type
    press(&mut app, Code::Tab); // Type -> Ticket
    for c in "1234".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert!(drain(&mut app).is_empty());
    assert_eq!(
        app.message(),
        Some("write a description for the branch name")
    );
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Name,
        "typing the description now goes to the name line"
    );
    for c in "add login".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch(
            "feat/TICKET-1234/add-login".to_string()
        )]
    );
}

#[test]
fn enter_on_the_type_line_without_a_description_lands_in_the_name() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Tab); // Name -> Type
    press(&mut app, Code::Enter);
    assert!(drain(&mut app).is_empty());
    assert_eq!(
        app.new_branch().unwrap().focus_field(),
        super::BranchField::Name
    );
    for c in "x".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch("feat/x".to_string())]
    );
}

#[test]
fn an_empty_description_creates_no_branch_and_says_so() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Enter);
    assert!(drain(&mut app).is_empty(), "nothing to create");
    assert!(app.new_branch().is_some(), "the popup stays open");
    assert_eq!(
        app.message(),
        Some("write a description for the branch name")
    );
}

#[test]
fn typing_and_backspace_edit_the_name() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    for c in "feat/x".chars() {
        press(&mut app, Code::Char(c));
    }
    assert_eq!(app.new_branch().unwrap().text, "feat/x");
    press(&mut app, Code::Backspace);
    assert_eq!(app.new_branch().unwrap().text, "feat/");
    press(&mut app, Code::Left);
    press(&mut app, Code::Char('y'));
    assert_eq!(app.new_branch().unwrap().text, "featy/");
    press(&mut app, Code::Delete);
    assert_eq!(app.new_branch().unwrap().text, "featy");
    press(&mut app, Code::Home);
    assert_eq!(app.new_branch().unwrap().cursor, 0);
}

#[test]
fn enter_creates_the_branch_and_closes_the_field() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    for c in "x".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert!(app.new_branch().is_none());
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch("feat/x".to_string())]
    );
}

#[test]
fn an_empty_name_creates_nothing() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Enter);
    assert!(app.new_branch().is_some(), "the field stays open");
    assert!(drain(&mut app).is_empty());
    for c in "   ".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert!(app.new_branch().is_some());
    assert!(drain(&mut app).is_empty());
}

#[test]
fn esc_closes_the_field_and_keeps_the_focus() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    for c in "feat/x".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Esc);
    assert!(app.new_branch().is_none());
    assert_eq!(app.focus(), Focus::Branches);
    assert!(!app.should_quit());
}

// --- slice 4: history, release -------------------------------------------------------

use crate::application::history::Basis;
use crate::domain::history::PastCommit;
use crate::domain::release::ReleasePlan;
use crate::domain::validate::Severity;

fn log_entry(
    n: u32,
    summary: &str,
    kind: Option<&str>,
    merge: bool,
) -> crate::domain::history::PastCommit {
    let id = format!("{n:07x}deadbeef");
    crate::domain::history::PastCommit {
        short_id: id[..7].to_string(),
        id,
        author: "Marc".to_string(),
        date: "2026-12-26".to_string(),
        summary: summary.to_string(),
        body: String::new(),
        kind: kind.map(str::to_string),
        scope: None,
        breaking: false,
        files: Vec::new(),
        merge,
    }
}

fn app_in_history(commits: Vec<PastCommit>) -> App {
    let mut app = app();
    app.set_history(commits);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    drain(&mut app);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Log);
    app
}

#[test]
fn the_history_section_asks_for_a_plan_for_its_basis() {
    let mut plain = app();
    press(&mut plain, Code::Down);
    press(&mut plain, Code::Down);
    let effects = drain(&mut plain);
    assert_eq!(
        effects.last(),
        Some(&Effect::Plan {
            basis: Basis::Auto,
            base: None,
            tag_prefix: String::new(),
            note: false
        })
    );
    let mut with_main = app();
    with_main.set_branches(BranchOverview {
        branches: vec![local("main", true)],
        sync: vec![],
    });
    press(&mut with_main, Code::Down);
    press(&mut with_main, Code::Down);
    let effects = drain(&mut with_main);
    assert_eq!(
        effects.last(),
        Some(&Effect::Plan {
            basis: Basis::Auto,
            base: Some("main".to_string()),
            tag_prefix: String::new(),
            note: false
        })
    );
}

#[test]
fn log_rows_mark_and_name_each_commit() {
    let app = app_in_history(vec![
        log_entry(1, "add a thing", Some("feat"), false),
        log_entry(2, "x", Some("wip"), false),
        log_entry(3, "Merge branch 'side'", None, true),
    ]);
    let rows = app.log_rows();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].starts_with("✓ 0000001 feat"), "{rows:?}");
    let kind: String = rows[0].chars().skip(10).take(9).collect();
    assert_eq!(kind, "feat     ", "the kind column is padded");
    assert!(
        rows[1].contains("wip") && rows[1].ends_with(" x"),
        "{rows:?}"
    );
    assert!(rows[2].contains(" merge "), "{rows:?}");
}

#[test]
fn log_rows_are_built_once_and_reused() {
    let app = app_in_history(vec![
        log_entry(1, "add a thing", Some("feat"), false),
        log_entry(2, "repair it", Some("fix"), false),
    ]);
    assert!(
        std::ptr::eq(app.log_rows(), app.log_rows()),
        "the rows are a cached slice, not rebuilt per call"
    );
    assert_eq!(app.log_rows().len(), app.history().len());
}

#[test]
fn e_is_inert_outside_the_log() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Details);
    press(&mut app, Code::Char('e'));
    assert!(drain(&mut app).is_empty(), "e does nothing in details");
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Char('e'));
    assert!(drain(&mut app).is_empty(), "e does nothing in release");
    press(&mut app, Code::Esc);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Char('e'));
    assert!(drain(&mut app).is_empty(), "e does nothing in the sidebar");
}

#[test]
fn a_merge_commit_is_never_red() {
    let app = app_in_history(vec![log_entry(1, "Merge branch 'side'", None, true)]);
    let commit = &app.history()[0];
    assert_eq!(app.log_mark(commit), Severity::Info);
    assert!(app.log_issues(commit).is_empty());
    assert!(app.log_rows()[0].starts_with('✓'));
    // A plain non-conventional commit, by contrast, is marked.
    let app = app_in_history(vec![log_entry(2, "add the thing.", None, false)]);
    assert_ne!(app.log_mark(&app.history()[0]), Severity::Info);
}

#[test]
fn detail_lines_show_header_body_author_and_findings() {
    let mut commit = log_entry(1, "add a thing", Some("feat"), false);
    commit.body = "walk once instead of twice".to_string();
    let app = app_in_history(vec![commit]);
    let lines = app.detail_lines();
    assert_eq!(lines[0], "feat: add a thing");
    assert!(
        lines
            .iter()
            .any(|line| line == "walk once instead of twice"),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line == "Marc · 2026-12-26"),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.starts_with("✓ would pass")),
        "{lines:?}"
    );
}

#[test]
fn a_bad_commit_names_the_finding_in_the_details() {
    let long = "x".repeat(80);
    let commit = log_entry(1, &long, Some("feat"), false);
    let app = app_in_history(vec![commit]);
    let lines = app.detail_lines();
    assert!(lines.iter().any(|line| line.starts_with('✗')), "{lines:?}");
}

#[test]
fn release_lines_start_with_the_headline() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    let plan = ReleasePlan::build(None, vec![log_entry(1, "add a thing", Some("feat"), false)]);
    let headline = plan.headline();
    app.set_plan(plan, None, true);
    assert_eq!(app.message(), Some(headline.as_str()));
    let lines = app.release_lines();
    assert_eq!(lines[0], headline);
    assert!(
        lines.iter().any(|line| line == "- add a thing"),
        "{lines:?}"
    );
}

#[test]
fn b_cycles_the_basis_and_asks_for_a_new_plan() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    press(&mut app, Code::Char('b'));
    assert_eq!(app.history_view().basis, Basis::Tag);
    assert_eq!(
        drain(&mut app),
        vec![Effect::Plan {
            basis: Basis::Tag,
            base: None,
            tag_prefix: String::new(),
            note: true
        }]
    );
    press(&mut app, Code::Char('b'));
    assert_eq!(app.history_view().basis, Basis::Branch);
    press(&mut app, Code::Char('b'));
    assert_eq!(app.history_view().basis, Basis::Recent(20));
    press(&mut app, Code::Char('b'));
    assert_eq!(app.history_view().basis, Basis::Recent(50));
    press(&mut app, Code::Char('b'));
    assert_eq!(app.history_view().basis, Basis::Tag);
}

#[test]
fn e_exports_the_named_window() {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches: vec![local("main", true)],
        sync: vec![],
    });
    app.set_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    app.set_plan(
        ReleasePlan::build(
            Some("v0.1.0"),
            vec![log_entry(1, "add a thing", Some("feat"), false)],
        ),
        Some(Basis::Branch),
        false,
    );
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    drain(&mut app);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Char('e'));
    assert_eq!(
        drain(&mut app),
        vec![Effect::Export {
            name: "RELEASE-NOTES-BRANCH-MAIN.md".to_string()
        }]
    );
}

#[test]
fn e_without_a_plan_leaves_a_message() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    press(&mut app, Code::Char('e'));
    assert!(drain(&mut app).is_empty());
    assert_eq!(app.message(), Some("nothing to export yet"));
}

#[test]
fn the_release_pane_scrolls_and_clamps() {
    let commits: Vec<PastCommit> = (1..=4)
        .map(|n| log_entry(n, &format!("change {n}"), Some("feat"), false))
        .collect();
    let mut app = app_in_history(commits.clone());
    app.set_plan(ReleasePlan::build(None, commits), None, false);
    app.viewport_mut().release = 5;
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.history_view().scroll, 2);
    press(&mut app, Code::PageDown);
    let max = app.release_lines().len() - 5;
    assert_eq!(
        app.history_view().scroll,
        max,
        "clamped so the last page is full"
    );
    for _ in 0..20 {
        press(&mut app, Code::Up);
    }
    assert_eq!(app.history_view().scroll, 0);
}

#[test]
fn esc_walks_release_log_sidebar_quit() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Details);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Log);
    assert!(!app.should_quit());
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Esc);
    assert!(app.should_quit());
}

#[test]
fn home_and_end_jump_in_the_log() {
    let mut app = app_in_history(vec![
        log_entry(1, "one", Some("feat"), false),
        log_entry(2, "two", Some("feat"), false),
        log_entry(3, "three", Some("feat"), false),
    ]);
    press(&mut app, Code::End);
    assert_eq!(app.history_view().selected, 2);
    press(&mut app, Code::Home);
    assert_eq!(app.history_view().selected, 0);
    press(&mut app, Code::Up);
    assert_eq!(app.history_view().selected, 0, "clamped at the top");
    press(&mut app, Code::PageDown);
    assert_eq!(app.history_view().selected, 2, "clamped at the bottom");
}

#[test]
fn a_new_plan_resets_the_scroll() {
    let commits: Vec<PastCommit> = (1..=4)
        .map(|n| log_entry(n, &format!("change {n}"), Some("feat"), false))
        .collect();
    let mut app = app_in_history(commits.clone());
    app.set_plan(ReleasePlan::build(None, commits.clone()), None, false);
    app.viewport_mut().release = 4;
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.history_view().scroll, 2);
    app.set_plan(ReleasePlan::build(None, commits), None, true);
    assert_eq!(app.history_view().scroll, 0);
}

#[test]
fn the_footer_names_the_history_keys() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    let hints = app.key_hints();
    assert!(hints.contains(&("b", "basis")));
    assert!(hints.contains(&("e", "export")));
    press(&mut app, Code::Tab);
    assert!(app.key_hints().contains(&("↑↓", "scroll")));
}

// --- the one scroll contract ---------------------------------------------------------

fn many_files(count: u32) -> Vec<ChangedFile> {
    (1..=count)
        .map(|n| dirty(&format!("f{n}.txt"), None, Some(FileState::Modified)))
        .collect()
}

#[test]
fn a_list_window_moves_only_when_the_selection_leaves_it() {
    let mut app = app_in_branches(vec![local("main", true)], many_files(10));
    app.viewport_mut().files = 3;
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.staging().offset, 0, "still inside the window");
    press(&mut app, Code::Down);
    assert_eq!(
        app.staging().offset,
        1,
        "one past the bottom scrolls one line"
    );
    press(&mut app, Code::Up);
    assert_eq!(app.staging().offset, 1, "back inside: the view stays");
    press(&mut app, Code::Up);
    press(&mut app, Code::Up);
    assert_eq!(
        app.staging().offset,
        0,
        "above the top it scrolls to the selection"
    );
}

#[test]
fn home_and_end_work_in_the_files_list() {
    let mut app = app_in_branches(vec![local("main", true)], many_files(10));
    app.viewport_mut().files = 3;
    press(&mut app, Code::Tab);
    press(&mut app, Code::End);
    assert_eq!(app.staging().selected, 9);
    assert_eq!(app.staging().offset, 7, "the last page is full");
    press(&mut app, Code::Home);
    assert_eq!(app.staging().selected, 0);
    assert_eq!(app.staging().offset, 0);
    press(&mut app, Code::PageDown);
    assert_eq!(app.staging().selected, 9, "ten lines, clamped at the end");
}

#[test]
fn the_details_pane_scrolls_like_the_release_pane() {
    let mut commit = log_entry(1, "add a thing", Some("feat"), false);
    commit.body = (1..=20)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut app = app_in_history(vec![commit]);
    app.viewport_mut().details = 4;
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Details);
    press(&mut app, Code::End);
    let total = app.detail_lines().len();
    assert_eq!(app.history_view().details, total - 4);
    press(&mut app, Code::Down);
    assert_eq!(app.history_view().details, total - 4, "no blank tail");
    press(&mut app, Code::Home);
    assert_eq!(app.history_view().details, 0);
}

#[test]
fn a_new_selection_puts_the_details_back_to_the_top() {
    let mut first = log_entry(1, "add a thing", Some("feat"), false);
    first.body = (1..=20)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut app = app_in_history(vec![first, log_entry(2, "next", Some("feat"), false)]);
    app.viewport_mut().details = 4;
    press(&mut app, Code::End);
    assert_eq!(app.history_view().selected, 1);
    press(&mut app, Code::Tab);
    press(&mut app, Code::End);
    assert_eq!(app.history_view().details, app.detail_lines().len() - 4);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Log);
    press(&mut app, Code::Home);
    assert_eq!(app.history_view().selected, 0);
    assert_eq!(app.history_view().details, 0);
}

#[test]
fn the_details_pane_says_when_the_body_is_cut() {
    let mut commit = log_entry(1, "add a thing", Some("feat"), false);
    commit.body = (1..=20)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let app = app_in_history(vec![commit]);
    let lines = app.detail_lines();
    assert!(
        lines.iter().any(|line| line == "… 8 more lines"),
        "{lines:?}"
    );
}

#[test]
fn e_refuses_an_empty_plan() {
    let mut app = app_in_history(vec![log_entry(1, "add a thing", Some("feat"), false)]);
    app.set_plan(ReleasePlan::build(Some("v0.1.0"), vec![]), None, false);
    press(&mut app, Code::Char('e'));
    assert!(drain(&mut app).is_empty());
    assert_eq!(
        app.message(),
        Some("nothing to export · nothing new in this window")
    );
    assert!(
        app.release_lines()
            .iter()
            .any(|line| line == "nothing new in this window"),
        "{:?}",
        app.release_lines()
    );
}

fn hide_files(app: &mut App, hidden: bool) {
    let mut viewport = app.viewport();
    viewport.files_hidden = hidden;
    *app.viewport_mut() = viewport;
}

#[test]
fn tab_skips_panes_a_small_frame_hid() {
    let mut app = app_in_branches(
        vec![local("main", true)],
        vec![dirty("a.txt", None, Some(FileState::Modified))],
    );
    hide_files(&mut app, true);
    press(&mut app, Code::Tab);
    assert_eq!(
        app.focus(),
        Focus::Branches,
        "the files pane is hidden, so the wrap stays here"
    );
    hide_files(&mut app, false);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    hide_files(&mut app, true);
    press(&mut app, Code::Down);
    assert_eq!(
        app.focus(),
        Focus::Branches,
        "a hidden pane does not keep the keyboard"
    );
}

#[test]
fn history_without_room_keeps_the_focus_in_the_log() {
    let mut app = app();
    app.set_history(vec![past(Some("feat"), None, "one")]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Log);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Details);
    let mut viewport = app.viewport();
    viewport.history_split_hidden = true;
    *app.viewport_mut() = viewport;
    press(&mut app, Code::Down);
    assert_eq!(
        app.focus(),
        Focus::Log,
        "the details pane vanished, so the focus falls back to the log"
    );
}

#[test]
fn the_description_is_slugged_even_with_a_slash() {
    let mut app = app_in_branches(vec![local("main", true)], vec![]);
    press(&mut app, Code::Char('n'));
    for c in "foo/bar Baz".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    assert_eq!(
        drain(&mut app),
        vec![Effect::CreateBranch("feat/foo-bar-baz".to_string())],
        "the type comes from the type line, the description is always a slug"
    );
}

#[test]
fn the_new_branch_type_comes_from_the_current_branch() {
    let mut app = app_in_branch("fix/ABC-1");
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Branches);
    press(&mut app, Code::Char('n'));
    assert_eq!(
        app.new_branch().unwrap().prefix(),
        "fix",
        "the branch being fixed suggests the type"
    );
}

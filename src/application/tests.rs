use std::path::PathBuf;

use super::input::{Code, Key, Modifiers};
use super::repo::RepoInfo;
use super::{App, Field, Focus, Section};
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
    let expected = [
        Focus::Field(Field::Type),
        Focus::Field(Field::Scope),
        Focus::Field(Field::Subject),
        Focus::Field(Field::Body),
        Focus::Field(Field::Footer),
        Focus::Field(Field::Breaking),
        Focus::Reuse,
        Focus::Checks,
        Focus::Sidebar,
    ];
    for stop in expected {
        press(&mut app, Code::Tab);
        assert_eq!(app.focus(), stop);
    }
}

#[test]
fn shift_tab_walks_the_stops_backwards() {
    let mut app = app();
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Checks, "the sidebar is the first stop");
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Reuse);
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Field(Field::Breaking));
}

#[test]
fn the_empty_sections_keep_the_sidebar_as_their_only_stop() {
    let mut app = app();
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::Branches);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::History);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Sidebar);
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
    press(&mut app, Code::Tab);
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
    assert_eq!(app.focus(), Focus::Sidebar, "up from the first field");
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
fn reusing_a_plain_commit_empties_type_and_keeps_subject() {
    let mut app = app_with_history(vec![past(None, None, "wip")]);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Enter);
    assert_eq!(app.value(Field::Type), "");
    assert_eq!(app.value(Field::Scope), "");
    assert_eq!(app.value(Field::Subject), "wip");
    assert!(
        app.issues().iter().any(|issue| issue.field == "type"
            && issue.severity == crate::domain::validate::Severity::Error),
        "the checks ask for a type: {:?}",
        app.issues()
    );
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
fn an_empty_history_opens_no_overlay() {
    let mut app = app();
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    assert!(app.overlay().is_none());
    assert_eq!(app.focus(), Focus::Reuse);
}

#[test]
fn the_overlay_rows_carry_numbers_emoji_and_labels() {
    use super::overlay::Overlay;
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
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
    assert!(app.outcome().is_none());
    assert!(!app.should_quit());
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
}

#[test]
fn warnings_do_not_block() {
    let mut app = app();
    type_subject(&mut app, "Add the thing");
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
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
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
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
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
    assert_eq!(
        app.outcome(),
        Some(&super::Outcome::Commit("feat: add the thing".to_string()))
    );
}

#[test]
fn the_trailing_period_is_repaired_on_commit() {
    let mut app = app();
    type_subject(&mut app, "add the thing.");
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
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
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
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
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
    assert!(!app.fixes().is_empty());
    assert_eq!(app.focus(), Focus::Field(Field::Subject));
    walk_to(&mut app, Focus::Checks);
    press(&mut app, Code::Enter);
    assert!(
        app.fixes().is_empty(),
        "nothing was repaired this time: {:?}",
        app.fixes()
    );
}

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

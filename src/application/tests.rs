use std::path::PathBuf;

use super::input::{Code, Key, Modifiers};
use super::repo::RepoInfo;
use super::{App, Focus, Section};
use crate::infrastructure::config::Config;

fn app() -> App {
    App::new(Config::conventional(), None)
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
fn enter_leaves_the_sidebar_for_the_content() {
    let mut app = app();
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Content);
    assert_eq!(app.section(), Section::Commit);
}

#[test]
fn tab_and_back_tab_toggle_the_focus() {
    let mut app = app();
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Content);
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::BackTab);
    assert_eq!(app.focus(), Focus::Content);
}

#[test]
fn esc_returns_to_the_sidebar_before_it_quits() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Esc);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit(), "the first esc only leaves the content");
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
    let app = App::new(Config::conventional(), Some(repo));
    assert_eq!(app.repo().map(|r| r.branch.as_str()), Some("main"));
    assert_eq!(
        app.config().types().len(),
        Config::conventional().types().len()
    );
}

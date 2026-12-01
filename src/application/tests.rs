//! The application's tests.
//!
//! Out of `mod.rs` so the module itself reads as the state and its rules, not as
//! 1.400 lines of assertions.

#![allow(clippy::too_many_lines)]

use super::*;
use crate::application::test_support::RecordingGit;

fn app_on_the_branch_tab(git: RecordingGit) -> App {
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    app
}

fn staging_app() -> (App, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let git = RecordingGit::new(&["main"], "main");
    git.files
        .borrow_mut()
        .push(crate::domain::ports::ChangedFile::new(
            "a.txt",
            None,
            Some(crate::domain::ports::FileState::Modified),
        ));
    let log = git.calls();
    let mut app = App::with_config(
        crate::infrastructure::config_toml::Config::conventional(),
        Vec::new(),
    );
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    (app, log)
}

#[test]
fn space_stages_and_v_shows_the_diff() {
    let (mut app, log) = staging_app();
    // The files live on tab 2 now; Tab puts the keyboard on them.
    app.tab = tabs::Tab::Branches;
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char(' '));
    assert!(log.borrow().iter().any(|call| call == "stage a.txt"));
    // The footer names the file; the status only says what happened.
    assert_eq!(app.status, "staged");

    press(&mut app, KeyCode::Char('v'));
    assert!(app.branches.files.show_diff);
    assert!(app.branches.files.diff.contains("diff --git"));
}

#[test]
fn the_arrows_move_through_the_branch_list() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main", "feature"], "main"));
    assert_eq!(app.branches.list.selected, 0, "HEAD stays on top");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.branches.list.selected, 1);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.branches.list.selected, 1, "the list ends here");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.branches.list.selected, 0);
    press(&mut app, KeyCode::End);
    assert_eq!(app.branches.list.selected, 1);
    press(&mut app, KeyCode::Home);
    assert_eq!(app.branches.list.selected, 0);
}

#[test]
fn j_and_k_no_longer_move_the_branch_list() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main", "feature"], "main"));
    type_text(&mut app, "jk");
    assert_eq!(
        app.branches.list.selected, 0,
        "letters are not navigation here"
    );
}

#[test]
fn enter_checks_out_the_selected_branch() {
    let git = RecordingGit::new(&["main", "feature"], "main");
    let mut app = app_on_the_branch_tab(git);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "checked out feature");
    assert_eq!(app.repo.line, "feature · 0 staged");
    assert!(
        app.branches.list.current().unwrap().is_head,
        "list reloaded"
    );
}

#[test]
fn deleting_a_branch_takes_a_second_press() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main", "feature"], "main"));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('d'));
    assert!(
        app.branches.list.confirming.is_none(),
        "plain d is not advertised"
    );
    ctrl(&mut app, 'd');
    assert_eq!(
        app.branches.list.confirming.as_deref(),
        Some("feature"),
        "the first press only asks"
    );
    assert!(app.status.contains("press Ctrl+D again"), "{}", app.status);
    assert_eq!(app.branches.list.len(), 2, "nothing deleted yet");

    ctrl(&mut app, 'd');
    assert_eq!(app.branches.list.len(), 1, "the second press deletes");
    assert_eq!(app.status, "deleted feature");
    assert!(app.branches.list.confirming.is_none());
}

#[test]
fn ctrl_c_and_ctrl_q_do_not_quit_outside_the_composer() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main"], "main"));
    ctrl(&mut app, 'c');
    ctrl(&mut app, 'q');
    assert!(!app.should_quit);

    app.tab = tabs::Tab::History;
    ctrl(&mut app, 'c');
    ctrl(&mut app, 'q');
    assert!(!app.should_quit);
}

#[test]
fn esc_closes_one_layer_per_press_on_tab_three() {
    // Tab 3 had no path for Esc at all: the filter line handled it, and
    // afterwards the key fell into nothing.
    let git = RecordingGit::new(&["main"], "main");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past("aaaaaaa1111111", "feat", None, "first", "")]);

    // 1. a typed filter in the line, not yet applied
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "feat");
    press(&mut app, KeyCode::Esc);
    assert!(app.release.log.input.is_none(), "the line closes");
    assert!(!app.should_quit, "and the program stays");

    // 2. apply a filter, then Esc clears it
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "feat");
    press(&mut app, KeyCode::Enter);
    assert!(!app.release.log.filter.is_empty(), "filter applied");
    press(&mut app, KeyCode::Esc);
    assert!(app.release.log.filter.is_empty(), "the filter is cleared");
    assert!(!app.should_quit);

    // 3. nothing left to close: Esc leaves
    press(&mut app, KeyCode::Esc);
    assert!(app.should_quit, "the last Esc quits");
}

#[test]
fn esc_closes_the_diff_before_it_leaves_the_pane() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main"], "main"));
    app.branches.panel = Panel::Diff;
    app.branches.files.show_diff = true;
    press(&mut app, KeyCode::Esc);
    assert!(!app.branches.files.show_diff, "the diff closes first");
    assert_eq!(app.branches.panel, Panel::Files);
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.branches.panel,
        Panel::Branches,
        "then the pane steps back"
    );
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Esc);
    assert!(app.should_quit, "only then does Esc leave");
}

#[test]
fn esc_cancels_the_deletion_instead_of_quitting() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main", "feature"], "main"));
    press(&mut app, KeyCode::Down);
    ctrl(&mut app, 'd');
    press(&mut app, KeyCode::Esc);
    assert!(!app.should_quit, "Esc only cancels the pending deletion");
    assert!(app.branches.list.confirming.is_none());
    assert_eq!(app.branches.list.len(), 2);

    press(&mut app, KeyCode::Esc);
    assert!(app.should_quit, "a second Esc leaves");
}

#[test]
fn the_checked_out_branch_cannot_be_deleted() {
    let git = RecordingGit::new(&["main", "feature"], "main");
    let mut app = app_on_the_branch_tab(git);
    ctrl(&mut app, 'd');
    assert!(app.status.contains("is checked out"), "{}", app.status);
    assert_eq!(app.branches.list.len(), 2);
}

#[test]
fn a_merge_conflict_is_reported_and_the_app_stays_usable() {
    let mut git = RecordingGit::new(&["main", "feature"], "main");
    git.merge_fails = true;
    let mut app = app_on_the_branch_tab(git);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('m'));
    assert!(!app.status.is_empty());
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.branches.list.selected, 0, "still navigable");
}

#[test]
fn the_actions_go_through_the_repository_port() {
    let git = RecordingGit::new(&["main", "feature"], "main");
    let log = git.calls();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    // `feature` is checked out now, so the next row is `main`; merging it
    // into the current branch is the normal direction.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('m'));
    // Reads have their own lane, so the log is the actions and nothing else.
    let actions: Vec<String> = log.borrow().clone();
    assert_eq!(
        actions,
        ["checkout feature", "merge main"],
        "git must be told about both, in that order"
    );
}

fn wizard_app(git: RecordingGit) -> App {
    let mut app = App::with_config(
        crate::infrastructure::config_toml::Config::conventional(),
        Vec::new(),
    );
    app.config.author = Some("hima".to_string());
    app.config.ticket_prefix = "TICKET".to_string();
    app.config.branch_template = "{type}/{author}/{ticket}/{slug}".to_string();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    app
}

#[test]
fn n_opens_the_wizard_and_esc_closes_it_again() {
    let mut app = wizard_app(RecordingGit::new(&["main"], "main"));
    press(&mut app, KeyCode::Char('n'));
    assert!(app.branches.wizard.open);
    press(&mut app, KeyCode::Esc);
    assert!(!app.branches.wizard.open, "Esc closes the wizard");
    assert!(!app.should_quit, "and does not leave the program");
}

#[test]
fn enter_creates_the_branch_and_checks_it_out() {
    let git = RecordingGit::new(&["main"], "main");
    let log = git.calls();
    let mut app = wizard_app(git);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab); // ticket
    press(&mut app, KeyCode::Tab); // description
    type_text(&mut app, "Add a thing");
    press(&mut app, KeyCode::Enter);

    assert_eq!(app.status, "created and checked out feat/hima/add-a-thing");
    assert!(!app.branches.wizard.open, "the wizard closes on success");
    // Reads have their own lane, so the log is the actions and nothing else.
    let actions: Vec<String> = log.borrow().clone();
    assert_eq!(
        actions,
        [
            "create feat/hima/add-a-thing",
            "checkout feat/hima/add-a-thing"
        ]
    );
}

#[test]
fn a_ticket_lands_in_the_name() {
    let git = RecordingGit::new(&["main"], "main");
    let log = git.calls();
    let mut app = wizard_app(git);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "1234");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add a thing");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.status,
        "created and checked out feat/hima/TICKET-1234/add-a-thing"
    );
    assert!(
        log.borrow()
            .iter()
            .any(|call| call == "create feat/hima/TICKET-1234/add-a-thing"),
        "{:?}",
        log.borrow()
    );
}

#[test]
fn a_duplicate_branch_keeps_the_wizard_open() {
    let mut git = RecordingGit::new(&["main"], "main");
    git.create_fails = true;
    let mut app = wizard_app(git);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "thing");
    press(&mut app, KeyCode::Enter);

    assert!(
        app.branches.wizard.open,
        "the user can correct and try again"
    );
    assert!(app.branches.wizard.error.is_some());
    assert!(app.status.contains("already exists"), "{}", app.status);
}

#[test]
fn the_wizard_takes_the_keys_away_from_the_list() {
    let mut app = wizard_app(RecordingGit::new(&["main", "feature"], "main"));
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.branches.list.selected, 0, "j does not move the list");
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.branches.wizard.description, "j");
    // `j` is text, not navigation — in the wizard and outside it.
}

fn wizard_on_description(git: RecordingGit) -> App {
    let mut app = wizard_app(git);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    app
}

#[test]
fn arrows_in_the_wizard_move_through_the_text() {
    let mut app = wizard_on_description(RecordingGit::new(&["main"], "main"));
    type_text(&mut app, "abc");
    let field = app.branches.wizard.field;
    press(&mut app, KeyCode::Left);
    assert_eq!(app.branches.wizard.field, field, "left stays in the field");
    assert_eq!(app.branches.wizard.cursor(), 2);
    press(&mut app, KeyCode::Char('X'));
    assert_eq!(
        app.branches.wizard.description, "abXc",
        "typing happens at the caret"
    );
    press(&mut app, KeyCode::Home);
    assert_eq!(app.branches.wizard.cursor(), 0);
    press(&mut app, KeyCode::Delete);
    assert_eq!(app.branches.wizard.description, "bXc");
    press(&mut app, KeyCode::End);
    assert_eq!(app.branches.wizard.cursor(), 3);
}

#[test]
fn arrows_in_an_empty_wizard_field_move_between_fields() {
    let mut app = wizard_on_description(RecordingGit::new(&["main"], "main"));
    // Down/Up are the field keys, also inside an empty field.
    press(&mut app, KeyCode::Up);
    assert_eq!(
        app.branches.wizard.field,
        branch_wizard::WizardField::Ticket
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.branches.wizard.field,
        branch_wizard::WizardField::Description
    );
    // Left/Right stay on the (empty) text.
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.branches.wizard.field,
        branch_wizard::WizardField::Description
    );
    assert_eq!(app.branches.wizard.cursor(), 0);
}

#[test]
fn arrows_on_the_kind_field_cycle_it() {
    let mut app = wizard_app(RecordingGit::new(&["main"], "main"));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        app.branches.wizard.kind,
        crate::domain::branch::BranchKind::Feat
    );
    press(&mut app, KeyCode::Right);
    assert_eq!(
        app.branches.wizard.kind,
        crate::domain::branch::BranchKind::Fix
    );
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.branches.wizard.kind,
        crate::domain::branch::BranchKind::Feat
    );
    assert_eq!(
        app.branches.wizard.field,
        branch_wizard::WizardField::Kind,
        "and stay"
    );
}

#[test]
fn the_composer_follows_the_same_rules() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.active_field(), Field::Scope);

    // Left/Right are the text — also when it is empty.
    press(&mut app, KeyCode::Right);
    assert_eq!(app.active_field(), Field::Scope, "still in the field");

    type_text(&mut app, "abc");
    press(&mut app, KeyCode::Left);
    assert_eq!(app.active_field(), Field::Scope);
    assert_eq!(app.cursor(), 2);
    press(&mut app, KeyCode::Char('X'));
    assert_eq!(app.form.commit.scope, "abXc");

    // Up/Down are the fields.
    press(&mut app, KeyCode::Down);
    assert_eq!(app.active_field(), Field::Subject);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.active_field(), Field::Scope);
}

#[test]
fn tab_and_shift_tab_step_through_every_field() {
    let mut app = App::default();
    for expected in [
        Field::Scope,
        Field::Subject,
        Field::Body,
        Field::Breaking,
        Field::Footer,
    ] {
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.active_field(), expected);
    }
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.active_field(), Field::Type, "wraps to the start");
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.active_field(), Field::Footer, "and back");
}

#[test]
fn the_composer_never_sees_keys_from_the_branch_tab() {
    let mut app = app_on_the_branch_tab(RecordingGit::new(&["main"], "main"));
    type_text(&mut app, "wxyz");
    assert_eq!(
        app.form.commit.subject, "",
        "typing must not reach the subject"
    );
}

use crate::application::test_support::{past, press, type_text};

fn ctrl(app: &mut App, c: char) {
    app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

/// Open the palette and run the action with this key, the way a user would.
fn palette(app: &mut App, action: &str) {
    press_with(app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    for c in action.chars() {
        press(app, KeyCode::Char(c));
    }
    press(app, KeyCode::Enter);
}

fn press_with(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers));
}

#[test]
fn alt_digits_switch_tabs_even_while_typing() {
    // Marc, 29.11.2026: the tab change has to work from inside a field, which
    // a bare digit cannot do — there it is text.
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "api");
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Branches, "Alt+2 switches from a field");
    press_with(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Commit);
    assert_eq!(app.value(Field::Scope), "api", "the text survived");
}

#[test]
fn ctrl_c_creates_the_message_and_does_not_quit() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "api");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add greeting");
    press_with(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    let message = app.output.clone().expect("Ctrl+C writes the message");
    assert!(message.starts_with("feat(api): add greeting"), "{message}");
    assert!(app.should_quit, "writing the message leaves the program");
}

#[test]
fn escape_is_the_quit_key() {
    let mut app = App::default();
    press(&mut app, KeyCode::Esc);
    assert!(app.should_quit, "Esc quits when nothing is open");
}

#[test]
fn ctrl_u_is_gone_and_ctrl_d_clears() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "api");
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
    assert_eq!(
        app.value(Field::Scope),
        "api",
        "Ctrl+U no longer clears — one key for one job"
    );
    press_with(&mut app, KeyCode::Char('d'), KeyModifiers::CONTROL);
    assert_eq!(app.value(Field::Scope), "");
}

#[test]
fn f_queues_the_fetch_and_the_tick_runs_it() {
    // E13-5: `git fetch` blocks, so the key only sets the flag — the frame with
    // the popup is drawn first, the call comes on the next tick.
    use crate::domain::ports::BranchInfo;
    let git = RecordingGit::new(&["main"], "main");
    let calls = git.calls();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);

    press(&mut app, KeyCode::Char('f'));
    assert_eq!(app.busy.as_deref(), Some("fetching …"), "the popup is up");
    assert!(
        calls.borrow().is_empty(),
        "nothing ran yet: {:?}",
        calls.borrow()
    );

    app.run_fetch();
    assert_eq!(app.busy, None, "the popup goes away");
    assert!(
        calls.borrow().iter().any(|call| call == "fetch"),
        "the tick runs the call: {:?}",
        calls.borrow()
    );
    let _ = BranchInfo::remote("origin/main");
}

#[test]
fn tab_three_marks_the_commits_that_are_only_local() {
    // E13-6: local means `@{upstream}..HEAD` — exactly what may still be
    // rewritten, so the list says it before the user presses `E`.
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["aaaa111".to_string()];
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![
        past("aaaa111", "feat", None, "local work", ""),
        past("bbbb222", "fix", None, "already pushed", ""),
    ]);

    app.switch_tab(tabs::Tab::History);
    let local = past("aaaa111", "feat", None, "local work", "");
    let pushed = past("bbbb222", "fix", None, "already pushed", "");
    assert!(
        app.is_local_commit(&local),
        "what @{{upstream}}..HEAD reports is local"
    );
    assert!(!app.is_local_commit(&pushed), "already on the remote");
}

#[test]
fn a_remote_branch_is_checked_out_by_its_short_name() {
    // E13-4: `git checkout feature` finds `origin/feature` and creates the
    // tracking branch; refusing remote rows only made the user type it by hand.
    use crate::domain::ports::BranchInfo;
    let git = RecordingGit::new(&["main"], "main");
    git.branches
        .borrow_mut()
        .push(BranchInfo::remote("origin/feature"));
    let calls = git.calls();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);

    // The remote rows sort after the locals.
    while app.selected_branch().is_none_or(|branch| !branch.is_remote) {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);

    let actions: Vec<String> = calls.borrow().clone();
    assert!(
        actions.iter().any(|call| call == "checkout feature"),
        "the short name is what git needs: {actions:?}"
    );
    assert!(!actions.iter().any(|call| call == "checkout origin/feature"));
}

#[test]
fn tab_three_scrolls_the_release_text_like_the_diff_pane() {
    // E13-7/E13-13: the same interaction as the panes on tabs 1 and 2 — Tab
    // hands the keyboard to the release text, the arrows scroll, Tab or Esc
    // hands it back. `v` and `j`/`k` are gone (Marc, 29.11.2026).
    let git = RecordingGit::new(&["main"], "main");
    *git.commits.borrow_mut() = (1..=20)
        .map(|n| {
            past(
                &format!("aaaa{n:03}"),
                "feat",
                None,
                &format!("work {n}"),
                "",
            )
        })
        .collect::<Vec<_>>();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(
        (1..=10)
            .map(|n| {
                past(
                    &format!("aaaa{n:03}"),
                    "feat",
                    None,
                    &format!("work {n}"),
                    "",
                )
            })
            .collect(),
    );

    // On top of the release pane the text is longer than the pane — otherwise
    // there would be nothing to scroll.
    press_with(&mut app, KeyCode::Char('3'), KeyModifiers::ALT);
    press(&mut app, KeyCode::Tab);
    assert!(app.release.release_focus, "Tab gives the pane the keyboard");
    let before = app.release.release_scroll;
    press(&mut app, KeyCode::Down);
    assert!(
        app.release.release_scroll > before,
        "the arrow scrolls the text ({} -> {})",
        before,
        app.release.release_scroll
    );
    let after_one = app.release.release_scroll;
    press(&mut app, KeyCode::PageDown);
    assert!(
        app.release.release_scroll > after_one,
        "a page is ten lines ({} -> {})",
        after_one,
        app.release.release_scroll
    );
    press(&mut app, KeyCode::Esc);
    assert!(!app.release.release_focus, "Esc hands the keyboard back");

    press(&mut app, KeyCode::Down);
    assert_eq!(
        app.release.log.selected, 1,
        "the arrow is back on the commit list"
    );
}
#[test]
fn the_palette_offers_the_letter_commands_of_the_tab() {
    use crate::application::keys::palette_entries;
    let branches: Vec<String> = palette_entries(tabs::Tab::Branches)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    for expected in ["Ctrl+D", "M", "f", "n", "Space"] {
        assert!(
            branches.iter().any(|value| value == expected),
            "{expected} missing: {branches:?}"
        );
    }
    assert!(
        !branches.iter().any(|value| value == "create"),
        "the composer's commands do not belong on tab 2: {branches:?}"
    );

    let history: Vec<String> = palette_entries(tabs::Tab::History)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    assert!(history.iter().any(|value| value == "/"), "{history:?}");
    assert!(history.iter().any(|value| value == "E"), "{history:?}");
}

#[test]
fn tab_walks_every_field_in_both_directions() {
    // Every field is on screen since the fold is gone (E13-3).
    let mut app = App::with_config(Config::conventional(), Vec::new());
    let order: Vec<Field> = (0..6)
        .map(|_| {
            let field = app.active_field();
            app.next_field();
            field
        })
        .collect();
    assert_eq!(
        order,
        vec![
            Field::Type,
            Field::Scope,
            Field::Subject,
            Field::Body,
            Field::Breaking,
            Field::Footer
        ],
        "forward: all six, in order"
    );

    app.previous_field();
    assert_eq!(app.active_field(), Field::Footer, "back wraps around");
}

fn app_with_remote(
    sync: Option<(usize, usize)>,
) -> (App, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    use crate::application::test_support::RecordingGit;
    let mut git = RecordingGit::new(&["main"], "main");
    git.sync = sync;
    let calls = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.repo.branch_name = Some("main".to_string());
    app.set_git(Box::new(git));
    (app, calls)
}

fn alt(app: &mut App, c: char) {
    app.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::ALT));
}

#[test]
fn a_pull_without_upstream_names_the_command_that_creates_one() {
    let (mut app, _) = app_with_remote(None);
    alt(&mut app, 'p');
    assert_eq!(app.status, "no upstream for main · git push -u origin main");
}

#[test]
fn a_pull_reports_how_many_commits_arrived() {
    let (mut app, calls) = app_with_remote(Some((0, 3)));
    alt(&mut app, 'p');
    assert!(app.status.contains("pulled 3 commits"), "{}", app.status);
    assert!(app.status.contains("into main"), "{}", app.status);
    assert!(calls.borrow().iter().any(|call| call == "pull"));
}

#[test]
fn a_push_reports_how_many_commits_went_out() {
    let (mut app, calls) = app_with_remote(Some((2, 0)));
    alt(&mut app, 'u');
    assert!(app.status.contains("pushed 2 commits"), "{}", app.status);
    assert!(calls.borrow().iter().any(|call| call == "push"));
}

#[test]
fn a_rejected_push_says_to_pull_first() {
    use crate::application::test_support::RecordingGit;
    let mut git = RecordingGit::new(&["main"], "main");
    git.sync = Some((1, 2));
    git.sync_error =
        Some("! [rejected] main -> main (non-fast-forward)\nerror: failed to push".to_string());
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.repo.branch_name = Some("main".to_string());
    app.set_git(Box::new(git));

    alt(&mut app, 'u');
    assert!(app.status.contains("push rejected"), "{}", app.status);
    assert!(app.status.contains("pull first"), "{}", app.status);
}

#[test]
fn a_diverged_pull_explains_the_conflict_without_merging() {
    use crate::application::test_support::RecordingGit;
    let mut git = RecordingGit::new(&["main"], "main");
    git.sync = Some((1, 1));
    git.sync_error = Some("fatal: Not possible to fast-forward, aborting.".to_string());
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.repo.branch_name = Some("main".to_string());
    app.set_git(Box::new(git));

    alt(&mut app, 'p');
    assert!(app.status.contains("pull stopped"), "{}", app.status);
    assert!(app.status.contains("pull --rebase"), "{}", app.status);
}

#[test]
fn the_sync_keys_belong_to_the_first_tab() {
    let (mut app, calls) = app_with_remote(Some((1, 0)));
    app.tab = tabs::Tab::Branches;
    alt(&mut app, 'u');
    assert!(
        !calls.borrow().iter().any(|call| call == "push"),
        "Alt+U on tab 2 must not push"
    );
}

#[test]
fn only_local_commits_can_be_reworded() {
    // Newest first, as the log shows them: the local one on top.
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["bbbb222".to_string()];
    let log = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![
        past("bbbb222", "fix", None, "local work", ""),
        past("aaaa111", "feat", None, "published work", ""),
    ]);
    app.release.log.selected = 0;

    // The local commit opens for editing with its message in the line.
    press(&mut app, KeyCode::Char('E'));
    let reword = app.release.reword.clone().expect("an open reword");
    assert_eq!(reword.target, "bbbb222");
    assert_eq!(
        reword.text, "fix: local work",
        "the full header, not just the summary"
    );

    // Esc leaves everything as it was.
    press(&mut app, KeyCode::Esc);
    assert!(app.release.reword.is_none());
    assert!(
        !log.borrow().iter().any(|call| call.starts_with("reword ")),
        "no rewrite after cancelling: {:?}",
        log.borrow()
    );

    // The published one is refused with a reason.
    app.release.log.selected = 1;
    press(&mut app, KeyCode::Char('E'));
    assert!(app.release.reword.is_none());
    assert!(app.status.contains("already published"), "{}", app.status);
}

#[test]
fn a_written_reword_is_handed_to_the_repository() {
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["bbbb222".to_string()];
    let log = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past("bbbb222", "fix", None, "local wrok", "")]);

    press(&mut app, KeyCode::Char('E'));
    // Fix the typo: clear the line and type the correct subject.
    for _ in 0.."fix: local wrok".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "fix: local work");
    press(&mut app, KeyCode::Enter);

    assert!(app.release.reword.is_none(), "the line closes");
    assert!(
        log.borrow()
            .iter()
            .any(|call| call == "reword bbbb222 fix: local work"),
        "{:?}",
        log.borrow()
    );
    assert!(app.status.contains("rewrote"), "{}", app.status);
}

#[test]
fn the_reword_line_starts_with_the_complete_header_including_the_scope() {
    // The old line started with the summary only ("local wrok"). Writing that
    // back produced a message with no type at all, which our own hook rejected
    // and left the user with a failed rebase and no visible reason.
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["bbbb222".to_string()];
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past(
        "bbbb222",
        "fix",
        Some("history"),
        "local wrok",
        "",
    )]);

    press(&mut app, KeyCode::Char('E'));
    let reword = app.release.reword.clone().expect("an open reword");
    assert_eq!(reword.text, "fix(history): local wrok");
}

#[test]
fn an_invalid_header_is_refused_before_git_touches_history() {
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["bbbb222".to_string()];
    let log = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past("bbbb222", "fix", None, "local wrok", "")]);

    press(&mut app, KeyCode::Char('E'));
    for _ in 0.."fix: local wrok".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "local work");
    press(&mut app, KeyCode::Enter);

    assert!(
        app.release.reword.is_some(),
        "the line stays open for a retry"
    );
    assert!(!log.borrow().iter().any(|call| call.starts_with("reword ")));
    assert!(
        app.status.contains("not written") || app.status.contains("header"),
        "a reason is shown: {}",
        app.status
    );
}

#[test]
fn a_note_disappears_on_the_next_keypress() {
    // The message after `b` used to sit in the footer until some unrelated
    // action overwrote it.
    let git = RecordingGit::new(&["main"], "main");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.refresh_plan();

    press(&mut app, KeyCode::Char('b'));
    assert!(!app.status.is_empty(), "the switch says what it shows now");
    assert!(app.status_is_note);

    press(&mut app, KeyCode::Down);
    assert_eq!(app.status, "", "a note is gone after one key");
    assert!(!app.status_is_note);
}

#[test]
fn a_problem_stays_until_something_replaces_it() {
    let mut app = App::default();
    app.problem("the working tree is in the way");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.status, "the working tree is in the way");
    assert!(!app.status_is_note);
}

#[test]
fn the_footer_label_says_how_far_the_branch_is() {
    let (app, _) = app_with_remote(Some((2, 1)));
    assert_eq!(app.sync_label().as_deref(), Some("↑2↓1"));
    let (app, _) = app_with_remote(Some((0, 0)));
    assert_eq!(app.sync_label().as_deref(), Some("✓"));
    let (app, _) = app_with_remote(None);
    assert_eq!(app.sync_label().as_deref(), Some("–"));
}

#[test]
fn e_exports_the_section_under_a_window_name() {
    let dir =
        std::env::temp_dir().join(format!("commitsmith-export-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let git = RecordingGit::new(&["main"], "main");
    git.commits
        .borrow_mut()
        .push(past("abc1234", "feat", Some("ui"), "add a button", ""));
    let calls = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_changelog_root(dir.clone());
    app.set_git(Box::new(git));
    app.refresh_plan();

    press(&mut app, KeyCode::Char('e'));

    // The default basis is this branch's own work, so the file says `branch-main`.
    let path = dir.join("RELEASE-NOTES-BRANCH-MAIN.md");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("expected {}: {}", path.display(), app.status);
    });
    assert!(text.contains("**ui**: add a button"), "{text}");
    assert!(
        app.status.contains("RELEASE-NOTES-BRANCH-MAIN.md"),
        "{}",
        app.status
    );
    // The window, not the tag, decided the name; nothing tags the repository.
    assert!(
        calls.borrow().iter().all(|call| !call.starts_with("tag ")),
        "no tag created: {:?}",
        calls.borrow()
    );
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn the_plan_names_the_next_version() {
    let git = RecordingGit::new(&["main"], "main");
    git.commits
        .borrow_mut()
        .push(crate::domain::history::PastCommit {
            short_id: "abc1234".to_string(),
            id: "abc1234".to_string(),
            author: "Marc".to_string(),
            date: "today".to_string(),
            summary: "add a button".to_string(),
            body: String::new(),
            kind: Some("feat".to_string()),
            scope: Some("ui".to_string()),
            files: Vec::new(),
            merge: false,
        });
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_git(Box::new(git));
    app.refresh_plan();

    let plan = app.release.plan.as_ref().expect("a plan without tags");
    assert_eq!(plan.next.to_string(), "0.1.0", "no tag: the first release");
    assert_eq!(plan.commits.len(), 1);
}

#[test]
fn fetch_is_a_tab_two_key_that_reloads_the_marks() {
    use crate::application::test_support::RecordingGit;
    let mut git = RecordingGit::new(&["main", "feature"], "main");
    git.sync_map.insert("main".to_string(), (0, 2));
    let calls = git.calls();
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::Branches;
    app.set_git(Box::new(git));

    press(&mut app, KeyCode::Char('f'));
    // The key queues the fetch (E13-5); the loop runs it on the next tick.
    app.run_fetch();
    assert!(
        calls.borrow().iter().any(|call| call == "fetch"),
        "{:?}",
        calls.borrow()
    );
    assert!(app.status.starts_with("fetched"), "{}", app.status);
    assert!(app.status.contains("1 branch"), "{}", app.status);
}

#[test]
fn the_scope_reaches_the_message_while_typing() {
    let mut app = App::with_config(Config::conventional(), Vec::new());
    press(&mut app, KeyCode::Tab); // scope
    type_text(&mut app, "ui");
    let rendered = app.form.commit.render();
    assert!(rendered.contains("feat(ui):"), "{rendered}");
}

#[test]
fn ctrl_space_offers_what_the_field_can_use() {
    let mut app = App::with_config(Config::conventional(), Vec::new());
    // Type field: Ctrl+Space does not open the list, Enter does.
    palette(&mut app, "suggest");
    assert!(app.picker.is_none(), "Ctrl+N stays away from the type list");
    assert!(app.status.contains("Enter"), "{}", app.status);
    press(&mut app, KeyCode::Enter);
    assert!(app.picker.is_some(), "Enter opens the type list");
    press(&mut app, KeyCode::Esc);

    // Subject field: earlier commits, or a hint when there are none.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    palette(&mut app, "suggest");
    assert!(
        app.picker.is_some() || app.status.contains("no commits"),
        "{}",
        app.status
    );
    press(&mut app, KeyCode::Esc);

    // Body: no list, but an explanation.
    press(&mut app, KeyCode::Tab);
    palette(&mut app, "suggest");
    assert!(app.picker.is_none(), "no list in the body");
    assert!(
        app.status.contains("no suggestions for body"),
        "{}",
        app.status
    );
}

#[test]
fn the_footer_takes_its_ticket_from_the_branch() {
    use crate::application::test_support::RecordingGit;
    let git = RecordingGit::new(
        &["feat/hima/TICKET-42/add-a-thing", "main"],
        "feat/hima/TICKET-42/add-a-thing",
    );
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_git(Box::new(git));
    assert_eq!(
        app.repo.branch_name.as_deref(),
        Some("feat/hima/TICKET-42/add-a-thing")
    );
    assert!(
        app.form.commit.footer.contains("Refs TICKET-42"),
        "footer: {:?}",
        app.form.commit.footer
    );
}

#[test]
fn starts_on_the_type_field() {
    let app = App::default();
    assert_eq!(app.active_field(), Field::Type);
    assert!(!app.is_editing());
    assert_eq!(app.form.commit.kind, "feat");
}

#[test]
fn cycles_types_with_arrows() {
    let mut app = App::default();
    press(&mut app, KeyCode::Right);
    assert_eq!(app.form.commit.kind, "fix");
    press(&mut app, KeyCode::Left);
    assert_eq!(app.form.commit.kind, "feat");
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.form.commit.kind, "security",
        "wraps around the full type list"
    );
}

#[test]
fn h_and_l_do_not_cycle_the_type() {
    // Removed on request: the arrow keys own the field, and no footer or help
    // line ever advertised `h`/`l`.
    let mut app = App::default();
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.form.commit.kind, "feat");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.form.commit.kind, "feat");
    assert_eq!(app.active_field(), Field::Type, "no typing either");
}

#[test]
fn space_opens_the_type_picker() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char(' '));
    assert!(app.picker.is_some());
    type_text(&mut app, "refak");
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.kind, "refactor");
    assert_eq!(app.active_field(), Field::Scope);
}

#[test]
fn digit_selects_the_nth_entry() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.form.commit.kind, "fix");
    assert!(app.picker.is_none());
    assert_eq!(app.active_field(), Field::Scope);

    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('0'));
    assert_eq!(app.form.commit.kind, "security", "0 selects the last entry");
}

#[test]
fn digits_filter_once_a_filter_is_typed() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char(' '));
    type_text(&mut app, "b");
    press(&mut app, KeyCode::Char('2'));
    let picker = app.picker.as_ref().expect("picker open");
    assert_eq!(picker.filter, "b2");
    assert!(picker.current().is_none(), "no entry matches b2");
}

#[test]
fn picker_filter_narrows_the_list() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char(' '));
    type_text(&mut app, "er");
    let visible = app.picker.as_ref().map(|p| p.filtered().len()).unwrap();
    assert!(visible >= 1);
    press(&mut app, KeyCode::Esc);
    assert!(app.picker.is_none());
    assert_eq!(app.form.commit.kind, "feat");
}

#[test]
fn ctrl_n_starts_a_new_empty_commit() {
    let git = RecordingGit::new(&["feat/mmu/TICKET-42/x"], "feat/mmu/TICKET-42/x");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    // A commit in progress: every field filled.
    app.form.commit.kind = "fix".to_string();
    app.form.type_touched = true;
    app.form.commit.scope = "ui".to_string();
    app.form.commit.subject = "half written".to_string();
    app.form.commit.body = "a body".to_string();
    app.form.commit.breaking = "a break".to_string();
    app.form.commit.footer = "Refs TICKET-1".to_string();

    ctrl(&mut app, 'n');

    assert_eq!(app.form.commit.scope, "");
    assert_eq!(app.form.commit.subject, "");
    assert_eq!(app.form.commit.body, "");
    assert_eq!(app.form.commit.breaking, "");
    assert_eq!(
        app.form.commit.kind, "feat",
        "the type follows the branch again"
    );
    assert_eq!(app.active_field(), Field::Type);
    assert_eq!(
        app.form.commit.footer, "Refs TICKET-42",
        "the footer is seeded from the branch"
    );
    assert!(!app.form.amend);
}

#[test]
fn a_cleared_footer_is_seeded_again() {
    let git = RecordingGit::new(&["feat/mmu/TICKET-42/x"], "feat/mmu/TICKET-42/x");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.form.commit.footer = "Refs TICKET-42".to_string();
    app.form.footer_seed = Some("Refs TICKET-42".to_string());
    app.focus(FIELDS.iter().position(|f| *f == Field::Footer).unwrap_or(0));

    // Ctrl+K on the footer: the suggestion comes straight back.
    ctrl(&mut app, 'u');
    assert_eq!(app.form.commit.footer, "Refs TICKET-42");

    // Typing is not overwritten: one backspace only shortens the text.
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.form.commit.footer, "Refs TICKET-4");

    // Deleting all of it brings the suggestion straight back.
    for _ in 0.."Refs TICKET-4".len() {
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(app.form.commit.footer, "Refs TICKET-42");
}

#[test]
fn ctrl_space_offers_scopes_from_history() {
    let mut app = App::default();
    app.set_scopes(ScopeInfo {
        history: vec!["api".into(), "ui".into()],
        configured: Vec::new(),
    });
    // Ctrl+Space follows the keyboard: scopes belong to the scope field.
    press(&mut app, KeyCode::Tab);
    palette(&mut app, "suggest");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.scope, "ui");
}

#[test]
fn the_log_reads_its_marks_from_the_cache() {
    // The event loop redraws five times a second; judging the visible rows
    // inside `draw` parsed the same messages again and again. The marks are
    // computed once and only looked up afterwards — proven by poisoning the
    // cache: the drawn mark follows the cache, not a fresh parse.
    let mut app = App::default();
    app.set_history(vec![
        past("aaaaaaa1111111", "feat", Some("ui"), "add a picker", ""),
        past("bbbbbbb2222222", "fix", None, "stop the crash", ""),
    ]);
    assert_eq!(app.history.marks.len(), 2, "one entry per commit");
    let clean = app.history.commits[0].clone();
    assert_eq!(app.log_mark(&clean), Severity::Info);

    app.history.marks.insert(
        clean.id.clone(),
        crate::application::history_view::LintMark {
            severity: Severity::Error,
            issues: Vec::new(),
        },
    );
    assert_eq!(
        app.log_mark(&clean),
        Severity::Error,
        "the drawn mark must come from the cache"
    );

    // Judging again (new rules, new list) clears it.
    app.history.rebuild_marks(&app.rules);
    assert_eq!(app.log_mark(&clean), Severity::Info);
}

#[test]
fn a_commit_that_arrived_late_is_judged_on_demand() {
    let mut app = App::default();
    app.set_history(vec![past("aaaaaaa1111111", "feat", None, "first", "")]);
    let late = past("ccccccc3333333", "feat", None, "second", "");
    assert!(app.history.mark(&late).is_none(), "not in the cache yet");
    // No panic, and the same answer the cache would hold.
    let issues = app.log_issues(&late);
    let fresh = crate::domain::validate::lint_with(
        &crate::application::history_view::lint_text(&late),
        &app.rules,
    );
    assert_eq!(issues, fresh, "on demand equals what the cache computes");
    assert_eq!(
        app.log_mark(&late),
        crate::application::history_view::severity_of(&fresh)
    );
}

fn app_with_history() -> App {
    let mut app = App::default();
    app.set_history(vec![
        past(
            "aaaaaaa1111111",
            "feat",
            Some("composer"),
            "add picker preview",
            "The picker previews the highlighted commit.",
        ),
        past("bbbbbbb2222222", "fix", None, "stop the crash", ""),
    ]);
    app
}

#[test]
fn history_picker_carries_previews() {
    let mut app = app_with_history();
    palette(&mut app, "reuse");
    let picker = app.picker.as_ref().expect("history picker open");
    assert_eq!(picker.kind, PickerKind::History);
    assert_eq!(picker.items.len(), 2);
    assert!(picker.items[0].contains("feat(composer)"));
    assert!(
        picker
            .preview()
            .unwrap()
            .contains("previews the highlighted")
    );
    press(&mut app, KeyCode::Down);
    let picker = app.picker.as_ref().unwrap();
    assert!(picker.preview().unwrap().starts_with("fix: stop the crash"));
}

#[test]
fn history_without_commits_reports_instead_of_opening() {
    let mut app = App::default();
    palette(&mut app, "reuse");
    assert!(app.picker.is_none());
    assert!(app.status.contains("no commits yet"));
}

#[test]
fn confirming_history_replaces_every_field() {
    // Reuse is a replacement, not a merge: what the user typed before is gone,
    // and nothing of the old commit survives.
    let mut app = app_with_history();
    app.form.commit.subject = "already typed".into();
    app.form.commit.scope = "old-scope".into();
    app.form.commit.body = "old body".into();
    app.form.commit.breaking = "old breaking".into();
    app.form.commit.footer = "Refs TICKET-4711".into();
    palette(&mut app, "reuse");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.kind, "feat");
    assert_eq!(app.form.commit.scope, "composer");
    assert!(app.form.commit.body.contains("previews the highlighted"));
    assert_eq!(
        app.form.commit.subject, "add picker preview",
        "the reused subject wins over the typed one"
    );
    assert_eq!(
        app.form.commit.breaking, "",
        "no breaking text to carry over"
    );
    assert!(
        !app.form.commit.footer.contains("TICKET-4711"),
        "the old ticket reference is gone: {}",
        app.form.commit.footer
    );
    assert_eq!(app.active_field(), Field::Subject);
    assert_eq!(app.status, "aaaaaaa reused: type, scope, subject, body");
}

#[test]
fn a_subject_suggestion_keeps_the_scope_that_was_typed() {
    // Ctrl+Space in the subject field offers earlier subjects; picking one must
    // fill the subject only. Choosing it used to replace the whole form and
    // wiped the scope.
    let mut app = app_with_history();
    app.form.commit.scope = "my-scope".to_string();
    app.form.commit.body = "my body".to_string();
    press(&mut app, KeyCode::Tab); // type -> scope
    press(&mut app, KeyCode::Tab); // scope -> subject
    palette(&mut app, "suggest");
    assert!(app.picker.is_some(), "{}", app.status);
    press(&mut app, KeyCode::Enter);

    assert_eq!(app.form.commit.subject, "add picker preview");
    assert_eq!(app.form.commit.scope, "my-scope", "the scope survives");
    assert_eq!(app.form.commit.body, "my body", "the body survives");
    assert_eq!(app.status, "aaaaaaa reused: subject");
}

#[test]
fn a_reused_commit_without_scope_clears_the_scope() {
    let mut app = app_with_history();
    app.form.commit.scope = "leftover".into();
    app.form.commit.body = "leftover body".into();
    palette(&mut app, "reuse");
    // The second commit in the fixture has no scope and no body.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.kind, "fix");
    assert_eq!(app.form.commit.scope, "", "cleared, not kept");
    assert_eq!(app.form.commit.body, "", "cleared, not kept");
}

#[test]
fn reusing_seeds_the_footer_from_the_current_branch() {
    // The footer is about the branch the work lands on, so an old reference must
    // not survive; the branch's own ticket takes its place.
    let git = RecordingGit::new(&["feat/mmu/TICKET-77/x"], "feat/mmu/TICKET-77/x");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past(
        "aaaaaaa1111111",
        "feat",
        Some("ui"),
        "add a picker",
        "",
    )]);
    app.form.commit.footer = "Refs TICKET-1".into();
    palette(&mut app, "reuse");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.footer, "Refs TICKET-77", "seeded again");
}

#[test]
fn history_filter_finds_a_commit_by_text() {
    let mut app = app_with_history();
    palette(&mut app, "reuse");
    type_text(&mut app, "crash");
    assert_eq!(app.picker.as_ref().unwrap().filtered().len(), 1);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.kind, "fix");
    assert_eq!(
        app.form.commit.scope, "",
        "plain commit keeps the scope empty"
    );
}

#[test]
fn unknown_types_from_history_are_not_applied() {
    let mut app = App::default();
    app.set_history(vec![past("ccccccc3333333", "wip", None, "scratch", "")]);
    palette(&mut app, "reuse");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.kind, "feat", "wip is not in the profile");
    // The type is not applied, but the subject still is: it is a commit
    // message, and the user may want its wording.
    assert_eq!(app.form.commit.subject, "scratch");
    assert!(
        app.status.contains("reused: scope, subject, body"),
        "{}",
        app.status
    );
}

#[test]
fn the_palette_switches_the_profile() {
    let mut app = App::default();
    palette(&mut app, "profile");
    type_text(&mut app, "ang");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config.profile, "angular");
    assert_eq!(app.form.commit.kind, app.config.type_names()[0]);
    palette(&mut app, "profile");
    type_text(&mut app, "atomic");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.config.profile, "atomic");
}

#[test]
fn typing_lands_in_the_active_field() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "api");
    assert_eq!(app.form.commit.scope, "api");
    assert_eq!(app.cursor(), 3);
}

#[test]
fn backspace_and_delete_edit_around_the_cursor() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "abc");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.form.commit.scope, "ac");
    press(&mut app, KeyCode::Delete);
    assert_eq!(app.form.commit.scope, "a");
}

#[test]
fn enter_in_body_starts_a_new_line() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "first");
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "second");
    assert_eq!(app.form.commit.body, "first\nsecond");
    press(&mut app, KeyCode::Up);
    assert_eq!(app.cursor(), 5);
}

#[test]
fn ctrl_enter_renders_the_message() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add composer");
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    assert_eq!(app.output.as_deref(), Some("feat: add composer"));
    assert!(app.should_quit);
}

#[test]
fn ctrl_d_clears_only_the_field_under_the_cursor() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "api");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "a subject");
    // Back to the scope, then clear it.
    press(&mut app, KeyCode::BackTab);
    ctrl(&mut app, 'd');
    assert_eq!(app.value(Field::Scope), "");
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.value(Field::Subject), "a subject", "other fields stay");
    assert!(app.status.contains("cleared"));
}

#[test]
fn ctrl_d_leaves_the_type_alone() {
    let mut app = App::default();
    let before = app.value(Field::Type).to_string();
    ctrl(&mut app, 'd');
    assert_eq!(app.value(Field::Type), before);
    assert!(app.status.contains("type stays"));
}

#[test]
fn ctrl_d_on_an_empty_field_says_so() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    ctrl(&mut app, 'd');
    assert!(app.status.contains("already empty"), "{}", app.status);
}

#[test]
fn ctrl_enter_refuses_to_finish_with_errors() {
    let mut app = App::default();
    // 0.3.2 rendered "feat:" for an empty subject and committed it.
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    assert!(
        app.output.is_none(),
        "an invalid message must not leave the app"
    );
    assert!(!app.should_quit);
    assert!(app.status.starts_with("not yet:"), "{}", app.status);
    assert!(app.status.contains("subject"), "{}", app.status);
}

#[test]
fn ctrl_enter_finishes_after_clearing_the_error() {
    let mut app = App::default();
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    assert!(app.output.is_none());
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add composer");
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    assert_eq!(app.output.as_deref(), Some("feat: add composer"));
    assert!(app.should_quit);
}

#[test]
fn the_plain_digits_do_not_switch_tabs() {
    // Marc, 30.11.2026 (E13-15): a digit belongs to the text — the tab changes
    // with `Alt+1-3` alone, on every tab and from every field.
    for start in tabs::Tab::ALL {
        for digit in ['1', '2', '3'] {
            let mut app = app_with_history();
            app.tab = start;
            press(&mut app, KeyCode::Char(digit));
            assert_eq!(app.tab, start, "plain {digit} moved off {start:?}");
        }
    }

    let mut app = app_with_history();
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Branches, "Alt+2 still switches");
}

#[test]
fn a_digit_inside_a_field_stays_text() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "1st try");
    assert_eq!(app.form.commit.subject, "1st try");
    assert_eq!(app.tab, tabs::Tab::Commit, "typing must not change the tab");
}

#[test]
fn the_tab_keeps_what_was_typed_in_it() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add composer");
    // A digit stays text in the field; the tab changes with Alt. The round trip
    // must not lose the subject.
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Branches);
    press_with(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Commit);
    assert_eq!(app.form.commit.subject, "add composer");
}

#[test]
fn a_digit_typed_in_a_field_does_not_leak_into_the_tab_bar() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "fix 2 bugs");
    assert_eq!(app.form.commit.subject, "fix 2 bugs");
    assert_eq!(app.tab, tabs::Tab::Commit);
}

#[test]
fn ctrl_page_keys_do_not_switch_tabs() {
    // E13-15: one way to switch — `Alt+1-3`. The page keys belong to the lists.
    let mut app = App::default();
    app.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::CONTROL));
    assert_eq!(app.tab, tabs::Tab::Commit);
    app.handle_key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::CONTROL));
    assert_eq!(app.tab, tabs::Tab::Commit);
}

#[test]
fn digits_do_not_switch_tabs_while_a_picker_is_open() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char(' ')); // type picker
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.tab, tabs::Tab::Commit);
}

#[test]
fn ctrl_a_loads_the_head_message_for_an_amend() {
    let git = RecordingGit::new(&["main"], "main");
    *git.head.borrow_mut() = Some(
        "feat(ui): keep the old words\n\nThe body that was recorded.\n\nBREAKING CHANGE: gone\n"
            .to_string(),
    );
    let git_reads = git.reads();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));

    press_with(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert!(app.form.amend, "the form is in amend mode");
    assert_eq!(app.form.commit.kind, "feat");
    assert_eq!(app.form.commit.scope, "ui");
    assert_eq!(app.form.commit.subject, "keep the old words");
    assert!(app.form.commit.body.contains("The body that was recorded."));
    assert!(
        app.form.commit.is_breaking(),
        "a breaking marker must survive the round trip"
    );
    assert_eq!(app.active_field(), Field::Subject);
    let reads = git_reads.borrow();
    assert!(reads.contains(&"head_message".to_string()), "{reads:?}");
}

#[test]
fn amend_of_a_published_commit_asks_first() {
    // ahead == 0 with an upstream: HEAD is on the remote, so replacing it
    // rewrites published history.
    let git = RecordingGit::new(&["main"], "main");
    *git.head.borrow_mut() = Some("feat: old words".to_string());
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);

    assert!(app.output.is_none(), "nothing handed over yet");
    assert!(app.form.confirm_amend, "the question is open");
    assert!(app.status.contains("already pushed"), "{}", app.status);

    // Esc is a no: nothing is rewritten.
    press(&mut app, KeyCode::Esc);
    assert!(!app.form.confirm_amend);
    assert!(!app.form.amend);
    assert!(app.output.is_none());
    assert!(app.status.contains("cancelled"), "{}", app.status);
}

#[test]
fn amend_of_an_unpushed_commit_goes_straight_through() {
    // ahead == 3: the last three commits are local only.
    let mut git = RecordingGit::new(&["main"], "main");
    git.sync = Some((3, 0));
    *git.head.borrow_mut() = Some("feat: old words".to_string());
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);

    assert!(!app.form.confirm_amend, "no question for local work");
    assert!(app.should_quit);
    assert_eq!(app.output.as_deref(), Some("feat: old words"));
}

#[test]
fn amending_keeps_the_footer_of_the_commit_it_replaces() {
    // The commit being edited is the source of truth for its own footers: an
    // amend must not drop `Refs:` or a co-author line.
    let git = RecordingGit::new(&["feat/mmu/TICKET-9/x"], "feat/mmu/TICKET-9/x");
    *git.head.borrow_mut() = Some("chore: old\n\nbody\n\nRefs: TICKET-1\n".to_string());
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    press_with(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert!(
        app.form.commit.footer.contains("TICKET-1"),
        "the recorded footer survives: {}",
        app.form.commit.footer
    );
    // And the rendered message is the one that was recorded, unchanged.
    assert_eq!(
        app.form.commit.render(),
        "chore: old\n\nbody\n\nRefs: TICKET-1"
    );
}

#[test]
fn the_history_preview_loads_files_lazily_and_once() {
    // The file list comes through the port now, so there is no `gix::discover`
    // per keystroke — and the read happens once per commit, cached afterwards.
    let git = RecordingGit::new(&["main"], "main");
    let git_reads = git.reads();
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![
        past("aaaa111", "feat", None, "first", ""),
        past("bbbb222", "fix", None, "second", ""),
    ]);

    palette(&mut app, "reuse");
    // The read lane also holds what the app asked at startup (`branch_overview`,
    // `tags`) — true and worth seeing. What this test counts is the file list.
    let reads = || -> Vec<String> {
        git_reads
            .borrow()
            .iter()
            .filter(|call| call.starts_with("commit_files"))
            .cloned()
            .collect()
    };
    assert_eq!(reads(), ["commit_files aaaa111"], "one commit read on open");
    let preview = app.picker.as_ref().unwrap().preview().unwrap().to_string();
    assert!(preview.contains("M aaaa111.rs"), "{preview}");

    // Moving to the next commit reads exactly one more.
    press(&mut app, KeyCode::Down);
    assert_eq!(reads().len(), 2);
    let preview = app.picker.as_ref().unwrap().preview().unwrap().to_string();
    assert!(preview.contains("M bbbb222.rs"), "{preview}");

    // Coming back is a cache hit.
    press(&mut app, KeyCode::Up);
    assert_eq!(reads().len(), 2, "no second read for a cached commit");
}

#[test]
fn a_commit_without_files_still_previews() {
    let mut git = RecordingGit::new(&["main"], "main");
    // A commit whose list is empty: the preview must still render.
    git.file_lists.insert("cccc333".to_string(), Vec::new());
    let mut app = App::default();
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past("cccc333", "docs", None, "no files", "")]);
    palette(&mut app, "reuse");
    let preview = app.picker.as_ref().unwrap().preview().unwrap();
    assert!(preview.contains("docs: no files"), "{preview}");
}

#[test]
fn q_quits_only_outside_a_text_field() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('q'));
    assert_eq!(app.form.commit.scope, "q");
    assert!(!app.should_quit);
    press(&mut app, KeyCode::Esc);
    assert!(app.should_quit);
}

#[test]
fn help_overlay_swallows_keys_until_closed() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('?'));
    assert!(app.show_help);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.active_field(), Field::Type);
    press(&mut app, KeyCode::Esc);
    assert!(!app.show_help);
    assert!(!app.should_quit, "Esc closes the overlay first");
}

#[test]
fn validation_follows_the_input() {
    let mut app = App::default();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "Added stuff.");
    assert!(
        app.issues
            .iter()
            .any(|issue| issue.message.contains("imperative"))
    );
}

#[test]
fn footer_is_seeded_with_the_author_handle() {
    let mut config = Config::conventional();
    config.user = Some("Marc Hinte".into());
    config.prefix = Some("hima".into());
    let app = App::with_config(config, Vec::new());
    assert_eq!(app.form.commit.footer, "Co-authored-by: hima");
}

fn app_on_branch(config: Config, branch: &str) -> App {
    let git = RecordingGit::new(&[branch], branch);
    let mut app = App::with_config(config, Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app
}

#[test]
fn the_branch_ticket_lands_in_the_footer() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    let app = app_on_branch(config, "feat/hima/TICKET-42/add-a-thing");
    assert_eq!(
        app.form.commit.footer,
        "Refs TICKET-42\nCo-authored-by: hima"
    );
}

#[test]
fn the_co_author_can_be_switched_off() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    config.co_author = false;
    let app = app_on_branch(config, "feat/hima/TICKET-42/add-a-thing");
    assert_eq!(app.form.commit.footer, "Refs TICKET-42");
}

#[test]
fn a_custom_co_author_name_is_used() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    config.co_author_name = Some("Marc Hinte <marc@example.com>".into());
    let app = app_on_branch(config, "main");
    assert_eq!(
        app.form.commit.footer,
        "Co-authored-by: Marc Hinte <marc@example.com>"
    );
}

#[test]
fn a_branch_without_a_ticket_carries_no_reference() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    let app = app_on_branch(config, "fix/old");
    assert_eq!(app.form.commit.footer, "Co-authored-by: hima");
}

#[test]
fn typing_in_the_footer_survives_a_branch_change() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    let git = RecordingGit::new(&["main", "feat/hima/TICKET-7/next"], "main");
    let mut app = App::with_config(config, Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.form.commit.footer = "Closes OTHER-9".to_string();

    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.form.commit.footer, "Closes OTHER-9", "typing wins");
}

#[test]
fn the_footer_follows_a_branch_the_wizard_created() {
    let mut config = Config::conventional();
    config.prefix = Some("hima".into());
    config.author = Some("hima".into());
    config.ticket_prefix = "TICKET".into();
    let mut app = app_on_branch(config, "main");
    assert_eq!(app.form.commit.footer, "Co-authored-by: hima");

    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "42");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "add a thing");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.form.commit.footer, "Refs TICKET-42\nCo-authored-by: hima",
        "the branch's ticket and the co-author follow each other"
    );
}

#[test]
fn the_branch_kind_sets_the_commit_type() {
    let config = Config::conventional();
    let app = app_on_branch(config, "hotfix/hima/TICKET-1/urgent");
    assert_eq!(
        app.form.commit.kind, "fix",
        "a hotfix is a fix for the message"
    );
}

#[test]
fn a_docs_branch_sets_docs() {
    let app = app_on_branch(Config::conventional(), "docs/hima/TICKET-2/readme");
    assert_eq!(app.form.commit.kind, "docs");
}

#[test]
fn a_typed_type_is_never_overwritten_by_a_branch() {
    let git = RecordingGit::new(&["main", "chore/hima/TICKET-3/tidy"], "main");
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    // The user picks a type themselves.
    press(&mut app, KeyCode::Right);
    let chosen = app.form.commit.kind.clone();
    assert_ne!(chosen, "chore");

    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.form.commit.kind, chosen,
        "the branch must not win over the user"
    );
}

#[test]
fn a_branch_kind_missing_from_the_profile_is_ignored() {
    let mut config = Config::conventional();
    // A house profile without `docs`: the branch kind has no counterpart.
    let mut profile = config.active().clone();
    profile.types.retain(|kind| kind.name != "docs");
    config.profiles.insert("house".into(), profile);
    config.profile = "house".into();
    assert!(!config.type_names().contains(&"docs".to_string()));

    let app = app_on_branch(config, "docs/hima/TICKET-4/readme");
    assert_ne!(app.form.commit.kind, "docs", "the profile has no such type");
    assert_eq!(app.form.commit.kind, "feat", "the default stays");
}

#[test]
fn a_non_conventional_branch_leaves_the_type_alone() {
    let app = app_on_branch(Config::conventional(), "main");
    assert_eq!(app.form.commit.kind, "feat", "the default stays");
}

#[test]
fn a_branch_from_the_wizard_sets_the_type_too() {
    let mut config = Config::conventional();
    config.author = Some("hima".into());
    config.prefix = Some("hima".into());
    config.ticket_prefix = "TICKET".into();
    config.branch_template = "{type}/{author}/{ticket}/{slug}".into();
    let mut app = app_on_branch(config, "main");
    assert_eq!(app.form.commit.kind, "feat");

    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Right); // feat -> fix
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "12");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "broken thing");
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        app.form.commit.kind, "fix",
        "the new branch is a fix branch"
    );
    assert_eq!(
        app.form.commit.footer,
        "Refs TICKET-12\nCo-authored-by: hima"
    );
}

#[test]
fn no_handle_means_no_footer_noise() {
    let app = App::default();
    assert_eq!(app.form.commit.footer, "");
    assert_eq!(app.suggested_footer(), None);
}

#[test]
fn custom_profile_types_are_accepted() {
    let mut config = Config::conventional();
    config.profile = "atomic".into();
    let mut app = App::with_config(config, Vec::new());
    app.form.commit.subject = "add thing".into();
    assert!(!app.issues.iter().any(|i| i.field == "type"));
}

#[test]
fn switching_to_the_branches_tab_costs_no_branch_read() {
    // The list is loaded when it changes, not when a tab is looked at, and the
    // ahead/behind arrows were two extra processes per switch. A switch reads
    // `git status` and nothing else.
    let (mut app, log) = staging_app();
    log.borrow_mut().clear();
    app.tab = tabs::Tab::Commit;
    app.branches.panel = Panel::Files;
    press_with(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    assert_eq!(app.tab, tabs::Tab::Branches, "2 goes to the branches");
    let calls = log.borrow().clone();
    assert!(
        calls.is_empty(),
        "unexpected git calls on a switch: {calls:?}"
    );
}

#[test]
fn ctrl_enter_writes_the_message_like_ctrl_s() {
    let (mut app, _) = staging_app();
    press(&mut app, KeyCode::Tab); // type -> scope
    press(&mut app, KeyCode::Tab); // scope -> subject
    for c in "add the button".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press_with(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    assert!(
        app.output
            .as_deref()
            .unwrap_or_default()
            .contains("add the button"),
        "Ctrl+Enter hands the message over: {:?}",
        app.status
    );
}

#[test]
fn the_palette_opens_the_suggestions_for_the_field() {
    let (mut app, _) = staging_app();
    app.set_scopes(ScopeInfo {
        history: vec!["ui".into(), "api".into()],
        configured: Vec::new(),
    });
    press(&mut app, KeyCode::Tab); // scope is the field with a list
    palette(&mut app, "suggest");
    assert!(
        app.picker.is_some(),
        "the palette opens the list: {}",
        app.status
    );
    // Ctrl+Space is gone (it is autocompletion in IDEs and swallowed by some
    // terminals), so a bare NUL must do nothing at all any more.
    let (mut app, _) = staging_app();
    app.set_scopes(ScopeInfo {
        history: vec!["ui".into()],
        configured: Vec::new(),
    });
    press(&mut app, KeyCode::Tab);
    press_with(&mut app, KeyCode::Null, KeyModifiers::NONE);
    assert!(
        app.picker.is_none(),
        "a stray NUL opens nothing: {}",
        app.status
    );
}

fn file_app(
    index: Option<crate::domain::ports::FileState>,
    worktree: Option<crate::domain::ports::FileState>,
) -> (App, std::rc::Rc<std::cell::RefCell<Vec<String>>>) {
    let git = RecordingGit::new(&["main"], "main");
    git.files
        .borrow_mut()
        .push(crate::domain::ports::ChangedFile::new(
            "a.txt", index, worktree,
        ));
    let log = git.calls();
    let mut app = App::with_config(
        crate::infrastructure::config_toml::Config::conventional(),
        Vec::new(),
    );
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.reload_staging();
    app.tab = tabs::Tab::Branches;
    app.branches.panel = Panel::Files;
    (app, log)
}

#[test]
fn r_takes_the_file_out_of_the_index_and_keeps_the_changes() {
    let (mut app, log) = file_app(
        Some(crate::domain::ports::FileState::Modified),
        Some(crate::domain::ports::FileState::Modified),
    );
    press(&mut app, KeyCode::Char('r'));
    assert!(
        log.borrow().iter().any(|call| call == "unstage a.txt"),
        "{:?}",
        log.borrow()
    );
    assert!(app.status.contains("left the index"), "{}", app.status);
}

#[test]
fn x_asks_before_it_throws_changes_away() {
    let (mut app, log) = file_app(None, Some(crate::domain::ports::FileState::Modified));
    press(&mut app, KeyCode::Char('x'));
    assert!(app.branches.files.confirm.is_some(), "the question is open");
    assert!(
        !log.borrow().iter().any(|call| call.starts_with("discard")),
        "nothing happens on the first press"
    );

    press(&mut app, KeyCode::Char('n'));
    assert!(
        app.branches.files.confirm.is_none(),
        "any other key cancels"
    );
    assert!(!log.borrow().iter().any(|call| call.starts_with("discard")));
}

#[test]
fn y_after_the_question_discards_the_changes() {
    let (mut app, log) = file_app(None, Some(crate::domain::ports::FileState::Modified));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('y'));
    assert!(
        log.borrow().iter().any(|call| call == "discard a.txt"),
        "{:?}",
        log.borrow()
    );
    assert!(app.status.contains("discarded"));
}

#[test]
fn z_parks_the_changes_and_shift_z_asks_before_taking_them_back() {
    let (mut app, log) = file_app(None, Some(crate::domain::ports::FileState::Modified));
    press(&mut app, KeyCode::Char('z'));
    assert!(
        log.borrow().iter().any(|call| call.starts_with("stash")),
        "{:?}",
        log.borrow()
    );

    press(&mut app, KeyCode::Char('Z'));
    assert!(
        app.branches.files.confirm.is_some(),
        "taking it back asks first"
    );
    press(&mut app, KeyCode::Char('y'));
    assert!(
        log.borrow().iter().any(|call| call == "stash pop"),
        "{:?}",
        log.borrow()
    );
}

#[test]
fn the_release_starts_with_this_branch_and_b_moves_the_window() {
    let (mut app, log) = staging_app();
    app.tab = tabs::Tab::History;
    app.refresh_plan();
    assert_eq!(
        app.release.basis,
        release_view::Basis::Branch,
        "the default"
    );
    let _ = &log;
    assert_eq!(
        app.release.plan.as_ref().unwrap().basis.as_deref(),
        Some("on this branch, not on main")
    );

    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.release.basis, release_view::Basis::Recent(20));
    assert_eq!(
        app.release.plan.as_ref().unwrap().basis.as_deref(),
        Some("last 20 commits")
    );
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.release.basis, release_view::Basis::Recent(50));
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(app.release.basis, release_view::Basis::Tag);
    assert!(
        app.release.plan.as_ref().unwrap().basis.is_none(),
        "since the tag"
    );
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(
        app.release.basis,
        release_view::Basis::Branch,
        "and around again"
    );
}

#[test]
fn e_writes_the_release_notes_to_a_file() {
    let dir = std::env::temp_dir().join(format!("commitsmith-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut app, _) = staging_app();
    app.tab = tabs::Tab::History;
    app.set_changelog_root(dir.clone());
    app.refresh_plan();
    press(&mut app, KeyCode::Char('e'));

    let written: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().contains("RELEASE-NOTES-"))
        .collect();
    assert_eq!(
        written.len(),
        1,
        "one file, not a directory full: {}",
        app.status
    );
    let text = std::fs::read_to_string(&written[0]).unwrap();
    assert!(text.contains("## "), "the section has a heading: {text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_reword_result_fits_in_the_footer() {
    let mut git = RecordingGit::new(&["main"], "main");
    git.local = vec!["bbbb222".to_string()];
    let mut app = App::with_config(Config::conventional(), Vec::new());
    app.tab = tabs::Tab::History;
    app.set_in_repository(true);
    app.set_git(Box::new(git));
    app.set_history(vec![past("bbbb222", "fix", None, "local wrok", "")]);

    press(&mut app, KeyCode::Char('E'));
    for _ in 0.."local wrok".len() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "local work");
    press(&mut app, KeyCode::Enter);

    assert!(
        app.status.starts_with("rewrote bbbb222"),
        "the result is named first: {}",
        app.status
    );
    assert!(
        app.status.chars().count() <= 40,
        "the footer fits 80 columns: {}",
        app.status
    );
}

#[test]
fn tab_switches_between_the_commit_list_and_the_release_text() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;

    press(&mut app, KeyCode::Tab);
    assert!(app.release.release_focus, "Tab enters the release pane");

    press(&mut app, KeyCode::Tab);
    assert!(!app.release.release_focus, "Tab hands the keyboard back");

    // `v` opened the pane until 0.36.0; the tab order is the only way in now.
    press(&mut app, KeyCode::Char('v'));
    assert!(
        !app.release.release_focus,
        "v must not steal the focus on tab 3"
    );
}

#[test]
fn arrows_leave_the_selection_alone_while_the_text_has_the_keyboard() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.release.log.selected, 0, "the list keeps its row");

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.release.log.selected, 1, "the list has the arrows again");
}

#[test]
fn the_filter_line_keeps_the_keys_while_it_is_open() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;

    press(&mut app, KeyCode::Char('/'));
    press(&mut app, KeyCode::Tab);
    assert!(
        app.release.log.input.is_some(),
        "the filter is still typing"
    );
    assert!(
        !app.release.release_focus,
        "Tab must not switch panes mid-word"
    );
}

#[test]
fn leaving_the_history_tab_releases_the_panes_keyboard() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;
    app.release.release_focus = true;

    app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT));
    assert_eq!(app.tab, tabs::Tab::Branches);
    assert!(
        !app.release.release_focus,
        "leaving tab 3 hands the keyboard back"
    );

    press(&mut app, KeyCode::Esc);
    assert!(
        app.should_quit,
        "Esc on the new tab quits instead of relieving an invisible pane"
    );
}

#[test]
fn returning_to_the_history_tab_starts_on_the_list() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;
    app.release.release_focus = true;

    app.handle_key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT));
    app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::ALT));
    assert!(
        !app.release.release_focus,
        "back on tab 3 the list has the keys"
    );

    press(&mut app, KeyCode::Tab);
    assert!(app.release.release_focus, "and Tab still reaches the pane");
}

#[test]
fn the_same_tab_shortcut_keeps_the_release_focus() {
    let mut app = app_with_history();
    app.tab = tabs::Tab::History;
    app.release.release_focus = true;

    app.handle_key(KeyEvent::new(KeyCode::Char('3'), KeyModifiers::ALT));
    assert!(
        app.release.release_focus,
        "Alt+3 on tab 3 is not a tab change"
    );
}

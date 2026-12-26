use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::{MIN_HEIGHT, MIN_WIDTH, SIDEBAR_WIDTH, TOO_SMALL, draw};
use crate::application::input::{Code, Key, Modifiers};
use crate::application::repo::RepoInfo;
use crate::application::{App, Focus};
use crate::infrastructure::config::Config;

fn app() -> App {
    App::new(Config::conventional(), None, false)
}

fn app_in_repo() -> App {
    App::new(
        Config::conventional(),
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: "main".to_string(),
        }),
        false,
    )
}

fn press(app: &mut App, code: Code) {
    app.handle_key(Key::new(code, Modifiers::NONE));
}

fn render(app: &App, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    terminal
}

fn row(terminal: &Terminal<TestBackend>, y: u16) -> String {
    row_cells(terminal, y).concat()
}

fn row_cells(terminal: &Terminal<TestBackend>, y: u16) -> Vec<String> {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol().to_string())
        .collect()
}

fn text(terminal: &Terminal<TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| row(terminal, y))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Position of the first cell of `needle` in the rendered buffer.
fn find(terminal: &Terminal<TestBackend>, needle: &str) -> Option<(u16, u16)> {
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area.height {
        let line = row(terminal, y);
        if let Some(byte) = line.find(needle) {
            let column = line[..byte].chars().count() as u16;
            return Some((column, y));
        }
    }
    None
}

#[test]
fn the_frame_shows_three_sections_in_the_sidebar() {
    let terminal = render(&app(), 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("▸ commit"));
    assert!(frame.contains("branches"));
    assert!(frame.contains("history"));
}

#[test]
fn the_sidebar_marks_the_selected_section() {
    let mut app = app();
    press(&mut app, Code::Down);
    let terminal = render(&app, 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("▸ branches"));
    assert!(!frame.contains("▸ commit"));
}

#[test]
fn the_content_block_is_titled_with_the_section() {
    let mut app = app();
    press(&mut app, Code::Down);
    let terminal = render(&app, 80, 24);
    let cells = row_cells(&terminal, 0);
    let split = SIDEBAR_WIDTH as usize;
    let sidebar: String = cells[..split].concat();
    let content: String = cells[split..].concat();
    assert!(
        sidebar.contains("commitsmith"),
        "sidebar title was {sidebar:?}"
    );
    assert!(
        content.contains("branches"),
        "content title was {content:?}"
    );
}

#[test]
fn the_footer_names_the_branch() {
    let terminal = render(&app_in_repo(), 80, 24);
    let footer = row(&terminal, 23);
    assert!(footer.contains("main"), "footer was {footer:?}");
    assert!(footer.contains("Esc"), "footer was {footer:?}");
}

#[test]
fn the_footer_says_no_git_repository_without_a_repo() {
    let terminal = render(&app(), 80, 24);
    assert!(row(&terminal, 23).contains("no git repository"));
}

#[test]
fn the_sidebar_sits_on_the_left() {
    let terminal = render(&app(), 80, 24);
    let (x, _) = find(&terminal, "▸ commit").expect("the section is drawn");
    assert!(x < SIDEBAR_WIDTH, "found at {x}");
}

#[test]
fn a_tiny_terminal_shows_the_size_message() {
    let tiny = render(&app(), 50, 15);
    assert!(text(&tiny).contains(TOO_SMALL));
    let exact = render(&app(), MIN_WIDTH, MIN_HEIGHT);
    assert!(!text(&exact).contains(TOO_SMALL));
}

#[test]
fn a_zero_area_does_not_panic() {
    let before = app();
    let terminal = render(&before, 0, 0);
    assert_eq!(terminal.backend().buffer().area.width, 0);
}

#[test]
fn the_content_panel_takes_the_focus_style() {
    let mut app = app();
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(crate::application::Field::Type));
    let before = render(&app, 80, 24);
    let buffer = before.backend().buffer();
    assert_eq!(
        buffer[(SIDEBAR_WIDTH, 0)].style().fg,
        super::theme::focused_panel().fg,
        "the content border takes the focus colour"
    );
    assert_eq!(
        buffer[(0, 0)].style().fg,
        super::theme::idle_panel().fg,
        "the sidebar border goes idle"
    );
}

fn type_subject(app: &mut App, text: &str) {
    press(app, Code::Enter);
    press(app, Code::Tab);
    press(app, Code::Tab);
    for c in text.chars() {
        press(app, Code::Char(c));
    }
}

#[test]
fn the_commit_section_shows_form_preview_and_checks() {
    let terminal = render(&app(), 80, 24);
    let frame = text(&terminal);
    for needle in [
        "compose",
        "preview",
        "checks",
        "type",
        "scope",
        "subject",
        "body",
        "footer",
        "breaking",
        "reuse",
        "Enter: write",
    ] {
        assert!(frame.contains(needle), "missing {needle:?} in\n{frame}");
    }
}

#[test]
fn the_focused_field_is_marked() {
    let mut app = app();
    press(&mut app, Code::Enter);
    let terminal = render(&app, 80, 24);
    let frame = text(&terminal);
    assert!(
        frame.contains("▌ [ feat ]"),
        "the type row is lit:\n{frame}"
    );
}

#[test]
fn the_subject_counter_sits_on_the_subject_row() {
    let mut app = app();
    type_subject(&mut app, "add");
    let terminal = render(&app, 80, 24);
    let counter_row = (0..24)
        .map(|y| row(&terminal, y))
        .find(|line| line.contains("3/72"))
        .expect("the counter is drawn");
    assert!(counter_row.contains("subject"), "row was {counter_row:?}");
}

#[test]
fn the_preview_shows_the_rendered_message() {
    let mut app = app();
    type_subject(&mut app, "add the thing");
    let terminal = render(&app, 80, 24);
    let preview = find(&terminal, "preview").expect("preview is drawn");
    let message = find(&terminal, "feat: add the thing").expect("the message is rendered");
    assert!(
        message.1 > preview.1,
        "the message sits below the preview title"
    );
}

#[test]
fn the_checks_list_names_the_field_and_the_problem() {
    let terminal = render(&app(), 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("✗"), "{frame}");
    assert!(frame.contains("empty: say what changes"), "{frame}");
}

#[test]
fn the_cursor_is_placed_in_the_focused_text_field() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    let terminal = render(&app, 80, 24);
    let position = terminal.backend().cursor_position();
    assert!(
        position.x > SIDEBAR_WIDTH,
        "the cursor sits inside the form, at {position:?}"
    );
}

#[test]
fn an_empty_composer_shows_the_placeholder() {
    let terminal = render(&app(), 80, 24);
    assert!(text(&terminal).contains("start with a subject"));
}

fn past(short: &str, query: &str, summary: &str) -> crate::domain::history::PastCommit {
    crate::domain::history::PastCommit {
        short_id: short.to_string(),
        id: format!("{short}0000000000000000000000000000000000000000"),
        summary: summary.to_string(),
        kind: Some(query.to_string()),
        ..crate::domain::history::PastCommit::default()
    }
}

fn app_with_history(history: Vec<crate::domain::history::PastCommit>) -> App {
    let mut app = app();
    app.set_history(history);
    app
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
    press(app, Code::Enter);
}

#[test]
fn the_type_picker_lists_types_with_emoji() {
    let mut app = app();
    open_type_picker(&mut app);
    let terminal = render(&app, 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains(" type "), "{frame}");
    assert!(frame.contains("▸ 1 feat"), "{frame}");
    assert!(frame.contains('✨'), "{frame}");
    assert!(frame.contains("a new feature"), "{frame}");
}

#[test]
fn the_reuse_list_shows_commit_labels_and_marks_the_selection() {
    let mut app = app_with_history(vec![
        past("abc0001", "feat", "speed it up"),
        past("abc0002", "fix", "repair the route"),
    ]);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    let terminal = render(&app, 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains(" reuse "), "{frame}");
    assert!(frame.contains("▸ abc0001"), "{frame}");
    assert!(frame.contains("abc0002"), "{frame}");
    assert!(frame.contains("repair the route"), "{frame}");
}

#[test]
fn the_reuse_list_scrolls_to_keep_the_selection_visible() {
    let history: Vec<_> = (0..50)
        .map(|index| {
            past(
                &format!("abc{index:04}"),
                "feat",
                &format!("item-{index:02}"),
            )
        })
        .collect();
    let mut app = app_with_history(history);
    walk_to(&mut app, Focus::Reuse);
    press(&mut app, Code::Enter);
    for _ in 0..40 {
        press(&mut app, Code::Down);
    }
    let terminal = render(&app, 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("item-40"), "{frame}");
    assert!(
        !frame.contains("item-00"),
        "the top scrolled away:\n{frame}"
    );
    assert!(frame.contains("▸ abc0040"), "{frame}");
}

#[test]
fn the_footer_names_the_keys_of_the_focused_element() {
    let mut app = app();
    let mut terminal = render(&app, 80, 24);
    let footer = row(&terminal, 23);
    assert!(footer.contains("section"), "sidebar footer: {footer:?}");
    assert!(footer.contains("quit"), "sidebar footer: {footer:?}");

    press(&mut app, Code::Enter);
    terminal = render(&app, 80, 24);
    let footer = row(&terminal, 23);
    assert!(footer.contains("pick"), "type footer: {footer:?}");
    assert!(!footer.contains("section"), "type footer: {footer:?}");

    walk_to(&mut app, Focus::Checks);
    terminal = render(&app, 80, 24);
    let footer = row(&terminal, 23);
    assert!(footer.contains("write"), "checks footer: {footer:?}");

    let mut committing = App::new(Config::conventional(), None, true);
    walk_to(&mut committing, Focus::Checks);
    let terminal = render(&committing, 80, 24);
    assert!(row(&terminal, 23).contains("commit"));
}

#[test]
fn a_picker_over_a_tiny_terminal_does_not_panic() {
    let mut app = app();
    open_type_picker(&mut app);
    let terminal = render(&app, 40, 10);
    let frame = text(&terminal);
    assert!(frame.contains(TOO_SMALL));
}

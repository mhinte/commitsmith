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

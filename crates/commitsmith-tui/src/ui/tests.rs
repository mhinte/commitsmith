use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::{MIN_HEIGHT, MIN_WIDTH, SIDEBAR_WIDTH, TOO_SMALL, draw};
use crate::app::{App, Focus};
use crate::application::Field;
use crate::application::input::{Code, Key, Modifiers};
use crate::application::repo::RepoInfo;
use crate::domain::workspace::{BranchInfo, BranchOverview, ChangedFile, FileState};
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

fn render(app: &mut App, width: u16, height: u16) -> Terminal<TestBackend> {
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
    let terminal = render(&mut app(), 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("▸ commit"));
    assert!(frame.contains("branches"));
    assert!(frame.contains("history"));
}

#[test]
fn the_sidebar_marks_the_selected_section() {
    let mut app = app();
    press(&mut app, Code::Down);
    let terminal = render(&mut app, 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("▸ branches"));
    assert!(!frame.contains("▸ commit"));
}

#[test]
fn the_content_block_is_titled_with_the_section() {
    let mut app = app();
    press(&mut app, Code::Down);
    let terminal = render(&mut app, 80, 24);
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
    let terminal = render(&mut app_in_repo(), 80, 24);
    let footer = footer_row(&terminal);
    assert!(footer.contains("main"), "footer was {footer:?}");
    assert!(footer.contains("Esc"), "footer was {footer:?}");
}

#[test]
fn the_footer_says_no_git_repository_without_a_repo() {
    let terminal = render(&mut app(), 80, 24);
    assert!(footer_row(&terminal).contains("no git repository"));
}

#[test]
fn the_sidebar_sits_on_the_left() {
    let terminal = render(&mut app(), 80, 24);
    let (x, _) = find(&terminal, "▸ commit").expect("the section is drawn");
    assert!(x < SIDEBAR_WIDTH, "found at {x}");
}

#[test]
fn a_tiny_terminal_shows_the_size_message() {
    // Too small in height alone: the message fits on one line at 36 wide.
    let short = render(&mut app(), MIN_WIDTH, MIN_HEIGHT - 2);
    assert!(text(&short).contains(TOO_SMALL));
    // Very narrow: the message wraps instead of being cut off.
    let tiny = text(&render(&mut app(), 20, 8));
    assert!(tiny.contains("terminal too small"), "{tiny}");
    let exact = render(&mut app(), MIN_WIDTH, MIN_HEIGHT);
    assert!(!text(&exact).contains(TOO_SMALL));
    // 50x15 is no longer "tiny": the sidebar goes, the form stays.
    let small = text(&render(&mut app(), 50, 15));
    assert!(!small.contains(TOO_SMALL), "{small}");
    assert!(small.contains("[ feat ]"), "{small}");
    assert!(
        !small.contains("branches"),
        "the sidebar steps aside: {small}"
    );
}

#[test]
fn a_zero_area_does_not_panic() {
    let mut before = app();
    let terminal = render(&mut before, 0, 0);
    assert_eq!(terminal.backend().buffer().area.width, 0);
}

#[test]
fn the_content_panel_takes_the_focus_style() {
    let mut app = app();
    assert_eq!(app.focus(), Focus::Sidebar);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Field(crate::application::Field::Type));
    let before = render(&mut app, 80, 24);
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
    let terminal = render(&mut app(), 80, 24);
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
        "Ctrl+C: write",
    ] {
        assert!(frame.contains(needle), "missing {needle:?} in\n{frame}");
    }
}

#[test]
fn the_focused_field_is_marked() {
    let mut app = app();
    press(&mut app, Code::Enter);
    let terminal = render(&mut app, 80, 24);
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
    let terminal = render(&mut app, 80, 24);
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
    let terminal = render(&mut app, 80, 24);
    let preview = find(&terminal, "preview").expect("preview is drawn");
    let message = find(&terminal, "feat: add the thing").expect("the message is rendered");
    assert!(
        message.1 > preview.1,
        "the message sits below the preview title"
    );
}

#[test]
fn the_checks_list_names_the_field_and_the_problem() {
    let terminal = render(&mut app(), 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("✗"), "{frame}");
    assert!(frame.contains("empty: say what changes"), "{frame}");
}

#[test]
fn the_cursor_is_placed_in_the_focused_text_field() {
    let mut app = app();
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    let terminal = render(&mut app, 80, 24);
    let position = terminal.backend().cursor_position();
    assert_eq!(
        (position.x, position.y),
        (SIDEBAR_WIDTH + 1 + super::form::VALUE_OFFSET, 2),
        "the cursor sits at the value column of the scope row"
    );
    assert!(terminal.backend().cursor_visible());
    assert_eq!(app.focus(), Focus::Field(Field::Scope));
}

#[test]
fn the_type_field_has_no_terminal_cursor() {
    let mut app = app();
    press(&mut app, Code::Enter);
    let terminal = render(&mut app, 80, 24);
    assert!(!terminal.backend().cursor_visible());
}

#[test]
fn an_open_overlay_leaves_no_field_lit() {
    let mut app = app();
    open_type_picker(&mut app);
    let terminal = render(&mut app, 80, 24);
    assert!(!terminal.backend().cursor_visible());
    let frame = text(&terminal);
    assert!(
        !frame.contains("▌ ["),
        "no field marker behind the picker:\n{frame}"
    );
}

#[test]
fn the_multiline_window_follows_the_cursor() {
    let mut app = app();
    walk_to(&mut app, Focus::Field(Field::Body));
    for line in ["alpha", "beta", "gamma", "delta"] {
        for c in line.chars() {
            press(&mut app, Code::Char(c));
        }
        press(&mut app, Code::Enter);
    }
    let terminal = render(&mut app, 80, 24);
    let frame = text(&terminal);
    assert!(
        frame.contains("delta"),
        "the line being written is shown:\n{frame}"
    );
    assert!(!frame.contains("alpha"), "the window scrolled:\n{frame}");
    assert!(terminal.backend().cursor_visible());
}

#[test]
fn the_checks_title_counts_one_error_in_the_singular() {
    let terminal = render(&mut app(), 80, 24);
    let frame = text(&terminal);
    assert!(frame.contains("checks · 1 error · 0 warnings"), "{frame}");
}

#[test]
fn the_empty_sections_do_not_advertise_dead_keys() {
    let mut app = app();
    press(&mut app, Code::Down);
    let footer = footer_row(&render(&mut app, 80, 24));
    assert!(
        footer.contains("open"),
        "branches can be entered: {footer:?}"
    );
    assert!(!footer.contains("Tab"), "{footer:?}");
    press(&mut app, Code::Down);
    let footer = footer_row(&render(&mut app, 80, 24));
    assert!(footer.contains("quit"), "{footer:?}");
    assert!(
        footer.contains("open"),
        "history can be entered too: {footer:?}"
    );
    assert!(!footer.contains("Tab"), "{footer:?}");
}

fn footer_row(terminal: &Terminal<TestBackend>) -> String {
    row(terminal, terminal.backend().buffer().area.height - 1)
}

#[test]
fn an_empty_composer_shows_the_placeholder() {
    let terminal = render(&mut app(), 80, 24);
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
    press(app, Code::Enter);
}

#[test]
fn the_type_picker_lists_types_with_emoji() {
    let mut app = app();
    open_type_picker(&mut app);
    let terminal = render(&mut app, 80, 24);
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
    let terminal = render(&mut app, 80, 24);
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
    let terminal = render(&mut app, 80, 24);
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
    let mut terminal = render(&mut app, 80, 24);
    let footer = footer_row(&terminal);
    assert!(footer.contains("section"), "sidebar footer: {footer:?}");
    assert!(footer.contains("quit"), "sidebar footer: {footer:?}");

    press(&mut app, Code::Enter);
    terminal = render(&mut app, 80, 24);
    let footer = footer_row(&terminal);
    assert!(footer.contains("pick"), "type footer: {footer:?}");
    assert!(
        footer.contains("Ctrl+C") && footer.contains("write"),
        "the finishing key is named: {footer:?}"
    );
    assert!(!footer.contains("section"), "type footer: {footer:?}");

    let mut committing = App::new(Config::conventional(), None, true);
    press(&mut committing, Code::Enter);
    let terminal = render(&mut committing, 80, 24);
    let footer = footer_row(&terminal);
    assert!(footer.contains("commit"), "commit mode: {footer:?}");
    assert!(!footer.contains("write"), "commit mode: {footer:?}");
}

#[test]
fn a_picker_over_a_tiny_terminal_does_not_panic() {
    let mut tiny_app = app();
    open_type_picker(&mut tiny_app);
    let terminal = render(&mut tiny_app, MIN_WIDTH, MIN_HEIGHT - 2);
    let frame = text(&terminal);
    assert!(frame.contains(TOO_SMALL), "{frame}");
    // 40x10 is usable now: the list is drawn instead of a refusal.
    let mut small = app();
    open_type_picker(&mut small);
    let drawn = text(&render(&mut small, 40, 10));
    assert!(!drawn.contains(TOO_SMALL), "{drawn}");
    assert!(drawn.contains("feat"), "{drawn}");
}

/// A commit that fills the form: three body rows, a two-line footer and a
/// breaking change that wraps to three rows.
fn filled_app() -> App {
    let mut config = Config::conventional();
    config.co_author_name = Some("Marc Hinte".to_string());
    let mut app = App::new(
        config,
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: "feature/ABC-12".to_string(),
        }),
        false,
    );
    walk_to(&mut app, Focus::Field(Field::Body));
    for c in "one".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    for c in "two".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Enter);
    for c in "three".chars() {
        press(&mut app, Code::Char(c));
    }
    walk_to(&mut app, Focus::Field(Field::Breaking));
    for c in "hooks now receive the raw list and the old shape is gone, please migrate scripts to the new one today for sure".chars() {
        press(&mut app, Code::Char(c));
    }
    app
}

#[test]
fn the_focused_row_stays_visible_at_the_smallest_terminal() {
    let mut app = filled_app();
    assert!(
        app.value(Field::Breaking).chars().count() > 104,
        "wraps to three rows"
    );
    walk_to(&mut app, Focus::Reuse);
    assert_eq!(app.focus(), Focus::Reuse);
    let terminal = render(&mut app, MIN_WIDTH, MIN_HEIGHT);
    let frame = text(&terminal);
    assert!(
        frame.contains("reuse"),
        "the focused row is drawn:\n{frame}"
    );
    assert!(
        frame.contains("pick an earlier commit"),
        "the focused row is still there:\n{frame}"
    );
    assert!(
        !frame.contains(TOO_SMALL),
        "36x10 is the supported minimum:\n{frame}"
    );
}

// --- slice 3: branches, files, diff ---------------------------------------------------

fn branches_app() -> App {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches: vec![
            BranchInfo {
                name: "main".to_string(),
                is_head: true,
                is_remote: false,
                upstream: None,
            },
            BranchInfo {
                name: "origin/main".to_string(),
                is_head: false,
                is_remote: true,
                upstream: None,
            },
        ],
        sync: vec![],
    });
    app.set_files(vec![
        ChangedFile::new("a.txt", None, Some(FileState::Modified)),
        ChangedFile::new("new.txt", None, Some(FileState::Untracked)),
    ]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Branches);
    app
}

#[test]
fn the_branches_section_shows_branches_and_files() {
    let terminal = render(&mut branches_app(), 100, 30);
    let frame = text(&terminal);
    for wanted in [
        "branches",
        "● main",
        "origin/main",
        "files · 0 staged",
        "M a.txt",
        "?? new.txt",
    ] {
        assert!(frame.contains(wanted), "missing {wanted:?}:\n{frame}");
    }
}

#[test]
fn a_diff_pane_opens_below_the_files() {
    let mut app = branches_app();
    app.set_diff(
        "a.txt",
        false,
        "diff --git a/a.txt b/a.txt\n@@ -1 +1 @@\n-old\n+new\n",
    );
    let terminal = render(&mut app, 100, 30);
    let frame = text(&terminal);
    for wanted in ["diff · a.txt", "+new", "-old", "@@ -1 +1 @@"] {
        assert!(frame.contains(wanted), "missing {wanted:?}:\n{frame}");
    }
    assert_eq!(app.focus(), Focus::Diff);
}

#[test]
fn the_files_list_scrolls_to_keep_the_selection() {
    let mut app = app();
    let files: Vec<ChangedFile> = (1..=25)
        .map(|index| ChangedFile::new(format!("f{index:02}.txt"), None, Some(FileState::Modified)))
        .collect();
    app.set_files(files);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    for _ in 0..24 {
        press(&mut app, Code::Down);
    }
    let terminal = render(&mut app, 60, 20);
    let frame = text(&terminal);
    assert!(
        frame.contains("f25.txt"),
        "the last row is visible:\n{frame}"
    );
    assert!(
        !frame.contains("f01.txt"),
        "the top scrolled away:\n{frame}"
    );
}

#[test]
fn the_diff_pane_takes_the_focus_style() {
    let mut app = branches_app();
    app.set_diff("a.txt", true, "@@ -1 +1 @@\n+new\n");
    let terminal = render(&mut app, 100, 30);
    let frame = text(&terminal);
    assert!(frame.contains("diff · a.txt (staged)"), "{frame}");
    let footer = footer_row(&terminal);
    assert!(footer.contains("scroll"), "{footer}");
    assert!(footer.contains("close"), "{footer}");
}

#[test]
fn a_message_appears_in_the_footer() {
    let mut app = branches_app();
    app.set_message("nothing to commit, working tree clean");
    let terminal = render(&mut app, 100, 30);
    let footer = footer_row(&terminal);
    assert!(footer.contains("nothing to commit"), "{footer:?}");
}

#[test]
fn a_tiny_terminal_keeps_only_the_size_message() {
    let mut app = branches_app();
    app.set_diff("a.txt", false, "@@ -1 +1 @@\n+new\n");
    let terminal = render(&mut app, MIN_WIDTH, MIN_HEIGHT - 2);
    let frame = text(&terminal);
    assert!(frame.contains(TOO_SMALL), "{frame}");
    assert!(!frame.contains("diff"), "{frame}");
}

#[test]
fn the_footer_names_the_keys_of_the_branches_and_files() {
    let mut app = branches_app();
    let footer = footer_row(&render(&mut app, 120, 30));
    for wanted in ["pick", "checkout", "new"] {
        assert!(footer.contains(wanted), "missing {wanted:?}: {footer:?}");
    }
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    let footer = footer_row(&render(&mut app, 120, 30));
    for wanted in ["diff", "stage", "unstage"] {
        assert!(footer.contains(wanted), "missing {wanted:?}: {footer:?}");
    }
}

#[test]
fn the_new_branch_box_shows_three_lines_and_the_typed_name() {
    let mut app = branches_app();
    press(&mut app, Code::Char('n'));
    for c in "add login".chars() {
        press(&mut app, Code::Char(c));
    }
    let terminal = render(&mut app, 100, 30);
    let frame = text(&terminal);
    for wanted in [
        "new branch",
        "[ feat ]",
        "TICKET-123, optional",
        "feat/add login",
        "ticket",
    ] {
        assert!(frame.contains(wanted), "missing {wanted:?}:\n{frame}");
    }
    let position = terminal.backend().cursor_position();
    // Box is 68 wide at x=16; value column 12; `feat/` is 5; `add login` 9.
    assert_eq!(position.x, 16 + 1 + 12 + 5 + 9);
    assert_eq!(position.y, 12 + 3, "the third line carries the cursor");
    assert!(terminal.backend().cursor_visible());
}

#[test]
fn a_long_error_keeps_the_git_reason_at_sixty_columns() {
    let mut app = branches_app();
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Files);
    app.set_message(
        "Your local changes to the following files would be overwritten by checkout:\n\ta.txt",
    );
    let terminal = render(&mut app, 60, 20);
    let footer = footer_row(&terminal);
    assert!(footer.contains("Your local changes"), "{footer:?}");
    assert!(
        !footer.contains("pick"),
        "the hints step aside for the message: {footer:?}"
    );
}

#[test]
fn the_new_branch_box_keeps_a_long_name_inside() {
    let mut app = branches_app();
    press(&mut app, Code::Char('n'));
    for _ in 0..60 {
        press(&mut app, Code::Char('x'));
    }
    let terminal = render(&mut app, 100, 30);
    let position = terminal.backend().cursor_position();
    assert!(
        position.x < 16 + 68 - 1,
        "the cursor stays inside the box: {position:?}"
    );
    assert!(terminal.backend().cursor_visible());
    assert!(
        text(&terminal).contains("xxxxx"),
        "the tail of the name is shown"
    );
}

// --- slice 4: history, details, release ------------------------------------------------

use crate::domain::history::PastCommit;
use crate::domain::release::ReleasePlan;

fn log_entry(n: u32, kind: &str, summary: &str) -> PastCommit {
    PastCommit {
        short_id: format!("{n:07x}"),
        id: format!("{n:07x}deadbeef"),
        author: "Marc".to_string(),
        date: "2026-12-26".to_string(),
        summary: summary.to_string(),
        body: String::new(),
        kind: Some(kind.to_string()),
        ..PastCommit::default()
    }
}

fn history_app(commits: Vec<PastCommit>) -> App {
    let mut app = app();
    app.set_history(commits.clone());
    app.set_plan(ReleasePlan::build(None, commits), None, false);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Log);
    app
}

#[test]
fn the_history_section_shows_the_log_details_and_the_release() {
    let commits = vec![
        log_entry(1, "feat", "add a thing"),
        log_entry(2, "fix", "repair the thing"),
    ];
    let terminal = render(&mut history_app(commits), 120, 34);
    let frame = text(&terminal);
    for wanted in [
        "log · 2",
        "feat      add a thing",
        "details",
        "feat: add a thing",
        "release",
        "0.1.0",
        "- add a thing",
    ] {
        assert!(frame.contains(wanted), "missing {wanted:?}:\n{frame}");
    }
}

#[test]
fn a_long_log_scrolls_to_keep_the_selection() {
    let commits: Vec<PastCommit> = (1..=30)
        .map(|n| log_entry(n, "feat", &format!("change {n}")))
        .collect();
    let mut app = history_app(commits);
    press(&mut app, Code::End);
    let terminal = render(&mut app, 60, 20);
    let frame = text(&terminal);
    assert!(
        frame.contains("000001e"),
        "the last row is visible:\n{frame}"
    );
    assert!(
        frame.contains("feat: change 30"),
        "details show it:\n{frame}"
    );
    assert!(
        !frame.contains("0000001"),
        "the top scrolled away:\n{frame}"
    );
}

#[test]
fn the_release_pane_takes_the_focus_style() {
    let mut app = history_app(vec![log_entry(1, "feat", "add a thing")]);
    press(&mut app, Code::Tab);
    press(&mut app, Code::Tab);
    assert_eq!(app.focus(), Focus::Release);
    let terminal = render(&mut app, 100, 30);
    let footer = footer_row(&terminal);
    assert!(footer.contains("scroll"), "{footer:?}");
    assert!(footer.contains("back"), "{footer:?}");
    // The border of the focused pane is the focus colour, the log's is idle.
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "release").expect("the release title is on screen");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::focused_panel().fg.unwrap(),
        "the focused pane carries the focus colour"
    );
    let (x, y) = find(&terminal, "log · 1").expect("the log title is on screen");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::idle_title().fg.unwrap(),
        "the unfocused pane stays idle"
    );
}

#[test]
fn the_ui_writes_the_pane_heights_into_the_viewport() {
    let mut history = history_app(vec![log_entry(1, "feat", "add a thing")]);
    let _ = render(&mut history, 100, 30);
    let view = history.viewport();
    assert_eq!(
        view.log, 27,
        "the log pane: content height minus its border"
    );
    assert!(view.details > 0 && view.release > 0);
    assert_eq!(view.details + view.release, 25, "both right panes fill");
    let mut fresh = app();
    press(&mut fresh, Code::Down);
    let _ = render(&mut fresh, 100, 30);
    let view = fresh.viewport();
    assert_eq!(view.branches, 27);
    assert_eq!(view.files, 27);
    assert_eq!(view.log, 0);
    // Below the minimum nothing is drawn, so the heights are cleared.
    let _ = render(&mut fresh, 20, 8);
    assert_eq!(
        fresh.viewport(),
        crate::application::window::Viewport::default(),
        "no stale heights survive a too-small frame"
    );
}

#[test]
fn a_merge_commit_says_merge_in_the_details_title() {
    let mut merge = log_entry(1, "plain", "Merge branch 'side'");
    merge.kind = None;
    merge.merge = true;
    let mut app = app();
    app.set_history(vec![merge]);
    app.set_plan(ReleasePlan::build(None, vec![]), None, false);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    let frame = text(&render(&mut app, 100, 30));
    assert!(frame.contains("details · merge"), "{frame}");
}

#[test]
fn an_empty_history_says_so() {
    let mut app = app();
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    let frame = text(&render(&mut app, 100, 30));
    for wanted in ["no commits yet", "nothing selected", "no plan yet"] {
        assert!(frame.contains(wanted), "missing {wanted:?}:\n{frame}");
    }
}

#[test]
fn the_footer_carries_the_version() {
    let footer = footer_row(&render(&mut app_in_repo(), 80, 24));
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    assert!(footer.contains(&version), "footer was {footer:?}");
    assert!(footer.contains("main"), "footer was {footer:?}");
}

#[test]
fn the_hints_line_up_with_the_values_and_with_reuse() {
    let terminal = render(&mut app(), 80, 24);
    let hint = find(&terminal, "optional, the part it touches").expect("the scope hint is drawn");
    let reuse = find(&terminal, "pick an earlier commit").expect("reuse is drawn");
    assert_eq!(
        hint.0, reuse.0,
        "the hint starts at the same column as the reuse text"
    );
}
#[test]
fn staged_files_are_tinted_green_and_plain_ones_stay_grey() {
    let mut app = app();
    app.set_files(vec![
        ChangedFile::new("staged.txt", Some(FileState::Added), None),
        ChangedFile::new("plain.txt", None, Some(FileState::Modified)),
    ]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    // The selection has the focus style; move it so both rows are unselected.
    press(&mut app, Code::Down);
    let terminal = render(&mut app, 100, 30);
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "staged.txt").expect("the staged row is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::ok().fg.unwrap(),
        "a staged file is green"
    );
    press(&mut app, Code::Up);
    let terminal = render(&mut app, 100, 30);
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "plain.txt").expect("the plain row is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::hint().fg.unwrap(),
        "a plain file stays grey"
    );
}

#[test]
fn a_scrollable_pane_shows_a_scrollbar() {
    let mut app = app();
    let files: Vec<ChangedFile> = (1..=25)
        .map(|index| ChangedFile::new(format!("f{index:02}.txt"), None, Some(FileState::Modified)))
        .collect();
    app.set_files(files);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    let frame = text(&render(&mut app, 60, 20));
    assert!(
        frame.contains('█'),
        "the thumb marks the scrollable list:\n{frame}"
    );
}

#[test]
fn a_short_terminal_keeps_the_log_and_drops_the_side_panes() {
    let commits = vec![log_entry(1, "feat", "add a thing")];
    let mut app = history_app(commits);
    let frame = text(&render(&mut app, 60, 10));
    assert!(frame.contains("log · 1"), "{frame}");
    assert!(!frame.contains("details"), "no room for details:\n{frame}");
    assert!(!frame.contains(TOO_SMALL), "{frame}");
    assert_eq!(app.viewport().details, 0);
    assert_eq!(app.viewport().release, 0);
}

#[test]
fn the_footer_keeps_the_version_when_the_branch_name_is_long() {
    let mut app = App::new(
        Config::conventional(),
        Some(RepoInfo {
            root: PathBuf::from("/tmp/example"),
            branch: "feature/ABC-12".to_string(),
        }),
        false,
    );
    let footer = footer_row(&render(&mut app, 60, 20));
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    assert!(footer.contains(&version), "footer was {footer:?}");
}

#[test]
fn a_partially_staged_file_is_amber() {
    let mut app = app();
    app.set_files(vec![
        ChangedFile::new(
            "both.txt",
            Some(FileState::Modified),
            Some(FileState::Modified),
        ),
        ChangedFile::new("plain.txt", None, Some(FileState::Modified)),
    ]);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    press(&mut app, Code::Down);
    let terminal = render(&mut app, 100, 30);
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "both.txt").expect("the row is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::warn().fg.unwrap(),
        "staged and still changed is amber"
    );
}

#[test]
fn the_new_branch_box_shows_the_ticket_in_the_lead() {
    let mut app = branches_app();
    press(&mut app, Code::Char('n'));
    press(&mut app, Code::Tab); // Name -> Type
    press(&mut app, Code::Tab); // Type -> Ticket
    for c in "1234".chars() {
        press(&mut app, Code::Char(c));
    }
    press(&mut app, Code::Tab); // Ticket -> Name
    for c in "add login".chars() {
        press(&mut app, Code::Char(c));
    }
    let terminal = render(&mut app, 100, 30);
    let frame = text(&terminal);
    assert!(
        frame.contains("feat/TICKET-1234/"),
        "the lead carries the canonical ticket:\n{frame}"
    );
    assert!(frame.contains("TICKET-1234"), "{frame}");
    let position = terminal.backend().cursor_position();
    let lead = "feat/TICKET-1234/".chars().count();
    assert_eq!(position.x, 16 + 1 + 12 + lead as u16 + 9);
}

#[test]
fn branches_are_coloured_head_green_remote_blue() {
    let mut app = app();
    app.set_branches(BranchOverview {
        branches: vec![
            BranchInfo {
                name: "main".to_string(),
                is_head: true,
                is_remote: false,
                upstream: None,
            },
            BranchInfo {
                name: "feature".to_string(),
                is_head: false,
                is_remote: false,
                upstream: None,
            },
            BranchInfo {
                name: "origin/main".to_string(),
                is_head: false,
                is_remote: true,
                upstream: None,
            },
        ],
        sync: vec![],
    });
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Down); // select `feature`, so main and origin are idle
    let terminal = render(&mut app, 100, 30);
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "main").expect("the head row is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::head().fg.unwrap(),
        "the checked-out branch is green"
    );
    let (x, y) = find(&terminal, "origin/main").expect("the remote row is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::remote().fg.unwrap(),
        "a remote-tracking branch is blue"
    );
}

#[test]
fn the_sidebar_and_footer_carry_colour() {
    let terminal = render(&mut app(), 100, 30);
    let buffer = terminal.backend().buffer();
    let (x, y) = find(&terminal, "branches").expect("the sidebar entry is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::nav().fg.unwrap(),
        "inactive sidebar entries are cyan"
    );
    let (x, y) = find(&terminal, "Enter open").expect("the hint is drawn");
    assert_eq!(
        buffer[(x, y)].fg,
        super::theme::key().fg.unwrap(),
        "key names in the footer are cyan"
    );
}

#[test]
fn the_ticket_placeholder_uses_the_configured_prefix() {
    let mut config = Config::conventional();
    config.ticket_prefix = "HIMA".to_string();
    let mut app = App::new(config, None, false);
    app.set_branches(BranchOverview {
        branches: vec![BranchInfo {
            name: "main".to_string(),
            is_head: true,
            is_remote: false,
            upstream: None,
        }],
        sync: vec![],
    });
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Char('n'));
    let frame = text(&render(&mut app, 100, 30));
    assert!(
        frame.contains("HIMA-123, optional"),
        "the hint names the configured prefix:\n{frame}"
    );
    assert!(!frame.contains("TICKET-123"), "{frame}");
}

#[test]
fn the_scrollbar_thumb_reaches_the_bottom_at_the_end() {
    let mut app = app();
    let files: Vec<ChangedFile> = (1..=25)
        .map(|index| ChangedFile::new(format!("f{index:02}.txt"), None, Some(FileState::Modified)))
        .collect();
    app.set_files(files);
    press(&mut app, Code::Down);
    press(&mut app, Code::Enter);
    press(&mut app, Code::Tab);
    for _ in 0..24 {
        press(&mut app, Code::Down);
    }
    let terminal = render(&mut app, 60, 20);
    let buffer = terminal.backend().buffer();
    let right = 60 - 1;
    let thumb: Vec<u16> = (0..19)
        .filter(|y| buffer[(right, *y)].symbol() == "█")
        .collect();
    let last = thumb.last().copied().unwrap_or(0);
    assert!(
        last >= 17,
        "the thumb ends at the bottom border after scrolling to the end: {thumb:?}"
    );
}

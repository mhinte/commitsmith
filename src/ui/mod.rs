//! Drawing and the terminal door.
//!
//! The sidebar on the left names the three sections, the panel to its right
//! belongs to the selected one, and the footer carries the repository and the
//! keys that work right now.

pub mod input;
pub mod theme;

#[cfg(test)]
mod tests;

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::application::{App, Focus, Section};

/// Width of the sidebar; wide enough for the longest label plus its marker.
pub const SIDEBAR_WIDTH: u16 = 14;
/// Narrower terminals only get a message.
pub const MIN_WIDTH: u16 = 60;
/// Lower terminals only get a message.
pub const MIN_HEIGHT: u16 = 20;
/// What a terminal below the minimum gets.
pub const TOO_SMALL: &str = "terminal too small (60x20 needed)";
/// The keys that work in the sidebar.
const KEYS: &str = "Tab focus · Enter open · Esc back/quit";
/// The marker in front of the selected section.
const MARKER: &str = "▸ ";

/// What the skeleton shows inside a panel that has no content yet.
const EMPTY: &str = "nothing here yet";

/// Draws the whole frame.
pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        frame.render_widget(Paragraph::new(Line::from(TOO_SMALL)).centered(), area);
        return;
    }
    let [main, footer] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    let [sidebar, content] =
        Layout::horizontal([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(0)]).areas(main);
    draw_sidebar(frame, app, sidebar);
    draw_content(frame, app, content);
    draw_footer(frame, app, footer);
}

/// Draws and handles keys until the app says it is done.
pub fn run(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    loop {
        terminal.draw(|frame| draw(frame, app))?;
        if app.should_quit() {
            return Ok(());
        }
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        if let Event::Key(key) = event::read()? {
            if let Some(key) = input::translate(key) {
                app.handle_key(key);
            }
        }
    }
}

/// The panel that owns the arrow keys while the sidebar is focused.
fn panel<'a>(title: &'a str, focused: bool) -> Block<'a> {
    let (border, title_style) = if focused {
        (theme::focused_panel(), theme::focused_label())
    } else {
        (theme::idle_panel(), theme::idle_title())
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(title)
        .title_style(title_style)
}

/// The three sections, the selected one marked and filled.
fn draw_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel("commitsmith", app.focus() == Focus::Sidebar);
    let mut lines: Vec<Line> = vec![Line::raw("")];
    for section in Section::ALL {
        let label = section.label();
        if section == app.section() {
            lines.push(Line::from(Span::styled(
                format!("{MARKER}{label}"),
                theme::focused_row(),
            )));
        } else {
            lines.push(Line::from(Span::styled(
                format!("  {label}"),
                theme::hint(),
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The selected section's panel; the skeleton has nothing to put inside yet.
fn draw_content(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel(app.section().label(), app.focus() == Focus::Content);
    frame.render_widget(
        Paragraph::new(Line::styled(EMPTY, theme::muted()))
            .centered()
            .block(block),
        area,
    );
}

/// Repository on the left, keys on the right.
fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let keys_width = KEYS.chars().count() as u16;
    let [left, right] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(keys_width)]).areas(area);
    let repository = match app.repo() {
        Some(repo) => Span::styled(format!(" {}", repo.branch), theme::accent()),
        None => Span::styled(" no git repository", theme::warn()),
    };
    let marker: Style = theme::muted();
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::styled("⎇", marker), repository])),
        left,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(KEYS, theme::muted()))).right_aligned(),
        right,
    );
}

//! Drawing and the terminal door.
//!
//! The sidebar on the left names the three sections, the panel to its right
//! belongs to the selected one, and the footer carries the repository and the
//! keys that work right now.

pub mod form;
pub mod input;
pub mod theme;

#[cfg(test)]
mod tests;

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

use crate::app::{App, Focus, Section};
use crate::application::window;
use crate::application::workspace::DiffPane;
use crate::application::{Effect, Field};
use crate::domain::text;
use crate::domain::validate::{self, Severity};

/// Width of the sidebar; wide enough for the longest label plus its marker.
pub const SIDEBAR_WIDTH: u16 = 14;
/// Narrower terminals only get a message.
pub const MIN_WIDTH: u16 = 60;
/// Lower terminals only get a message.
pub const MIN_HEIGHT: u16 = 20;
/// What a terminal below the minimum gets.
pub const TOO_SMALL: &str = "terminal too small (60x20 needed)";
/// The marker in front of the selected section.
const MARKER: &str = "▸ ";

/// What the skeleton shows inside a panel that has no content yet.
const EMPTY: &str = "nothing here yet";

/// Draws the whole frame. `app` is mutable because the ui writes the pane
/// heights into it — the scroll keys need to know how big the window is.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        // Nothing is drawn, so no pane has a height: clear what the last frame
        // left, or the keys would clamp against a window that is not there.
        *app.viewport_mut() = window::Viewport::default();
        frame.render_widget(Paragraph::new(Line::from(TOO_SMALL)).centered(), area);
        return;
    }
    let [main, footer] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    let [sidebar, content] =
        Layout::horizontal([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(0)]).areas(main);
    draw_sidebar(frame, app, sidebar);
    let cursor = match app.section() {
        Section::Commit => draw_compose(frame, app, content),
        Section::Branches => {
            draw_branches(frame, app, content);
            None
        }
        Section::History => {
            draw_history(frame, app, content);
            None
        }
    };
    draw_footer(frame, app, footer);
    draw_overlay(frame, app);
    let new_branch = draw_new_branch(frame, app);
    if app.overlay().is_none() {
        if let Some((x, y)) = new_branch.or(cursor) {
            frame.set_cursor_position(Position::new(x, y));
        }
    }
}

/// The branches section: the branch list on the left; the files, and the diff
/// underneath them once one is open, on the right.
fn draw_branches(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(38), Constraint::Min(0)]).areas(area);
    let (files_area, diff_area) = match app.diff() {
        Some(_) => {
            let [up, down] =
                Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .areas(right);
            (up, Some(down))
        }
        None => (right, None),
    };
    {
        let viewport = app.viewport_mut();
        viewport.branches = left.height.saturating_sub(2) as usize;
        viewport.files = files_area.height.saturating_sub(2) as usize;
        viewport.diff = diff_area.map_or(0, |area| area.height.saturating_sub(2) as usize);
    }
    let rows = app.branch_rows();
    let selected = app.branches().selected;
    let offset = window::follow(app.branches().offset, selected, app.viewport().branches);
    draw_list(
        frame,
        left,
        "branches",
        &rows,
        offset,
        selected,
        app.focus() == Focus::Branches,
    );
    let files_title = format!("files · {} staged", app.staging().staged_count());
    let rows = app.file_rows();
    let selected = app.staging().selected;
    let offset = window::follow(app.staging().offset, selected, app.viewport().files);
    draw_list(
        frame,
        files_area,
        &files_title,
        &rows,
        offset,
        selected,
        app.focus() == Focus::Files,
    );
    if let (Some(diff_area), Some(diff)) = (diff_area, app.diff()) {
        draw_diff(frame, app, diff_area, diff);
    }
}

/// One list panel: the rows of `window::window(total, offset, visible)`; the
/// marked row is only lit when its panel has the keyboard.
fn draw_list(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    rows: &[String],
    offset: usize,
    selected: usize,
    focused: bool,
) {
    let block = panel(title, focused);
    if rows.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::styled(EMPTY, theme::muted())).block(block),
            area,
        );
        return;
    }
    let visible = area.height.saturating_sub(2) as usize;
    let shown = window::window(rows.len(), offset, visible);
    let text_width = area.width.saturating_sub(4) as usize;
    let lines: Vec<Line> = rows[shown.clone()]
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let row = text::fit(row, text_width);
            if shown.start + index == selected {
                let style = if focused {
                    theme::focused_row()
                } else {
                    theme::idle_row()
                };
                Line::from(Span::styled(format!("{MARKER}{row}"), style))
            } else {
                Line::from(Span::styled(format!("  {row}"), theme::hint()))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The diff of one file: added lines green, removed red, hunks marked.
fn draw_diff(frame: &mut Frame, app: &App, area: Rect, diff: &DiffPane) {
    let title = if diff.staged {
        format!("diff · {} (staged)", diff.path)
    } else {
        format!("diff · {}", diff.path)
    };
    let block = panel(&title, app.focus() == Focus::Diff);
    if diff.lines.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::styled("no diff here", theme::muted())).block(block),
            area,
        );
        return;
    }
    let visible = area.height.saturating_sub(2) as usize;
    let shown = window::window(diff.lines.len(), diff.offset, visible);
    let lines: Vec<Line> = diff.lines[shown]
        .iter()
        .map(|line| {
            let style = if line.starts_with('+') {
                theme::ok()
            } else if line.starts_with('-') {
                theme::bad()
            } else if line.starts_with("@@") {
                theme::accent()
            } else {
                theme::hint()
            };
            Line::from(Span::styled(line.clone(), style))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The history section: the log on the left; the selected commit's details and
/// the release text on the right.
fn draw_history(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(44), Constraint::Min(0)]).areas(area);
    let [top, bottom] =
        Layout::vertical([Constraint::Percentage(42), Constraint::Min(0)]).areas(right);
    {
        let viewport = app.viewport_mut();
        viewport.log = left.height.saturating_sub(2) as usize;
        viewport.details = top.height.saturating_sub(2) as usize;
        viewport.release = bottom.height.saturating_sub(2) as usize;
    }
    let title = format!("log · {}", app.history().len());
    let rows = app.log_rows();
    let selected = app.history_view().selected;
    if rows.is_empty() {
        let block = panel(&title, app.focus() == Focus::Log);
        frame.render_widget(
            Paragraph::new(Line::styled("no commits yet", theme::muted())).block(block),
            left,
        );
    } else {
        let offset = window::follow(app.history_view().log_offset, selected, app.viewport().log);
        draw_list(
            frame,
            left,
            &title,
            rows,
            offset,
            selected,
            app.focus() == Focus::Log,
        );
    }
    draw_details(frame, app, top);
    draw_release(frame, app, bottom);
}

/// The selected commit: header, body, author and what the rules say about it.
fn draw_details(frame: &mut Frame, app: &App, area: Rect) {
    let lines = app.detail_lines();
    let focused = app.focus() == Focus::Details;
    if lines.is_empty() {
        let block = panel("details", focused);
        frame.render_widget(
            Paragraph::new(Line::styled("nothing selected", theme::muted())).block(block),
            area,
        );
        return;
    }
    let selected_commit = app.history_view().selected_commit(app.history());
    let findings = match selected_commit {
        Some(commit) if !commit.merge => Some(
            app.log_issues(commit)
                .into_iter()
                .filter(|issue| issue.severity != Severity::Info)
                .count(),
        ),
        _ => None,
    };
    let selected_merge = selected_commit.is_some_and(|commit| commit.merge);
    let title = match (findings, selected_merge) {
        (_, true) => "details · merge".to_string(),
        (Some(count), false) if count > 0 => {
            format!("details · {}", text::plural(count, "issue"))
        }
        _ => "details".to_string(),
    };
    let block = panel(&title, focused);
    let visible = area.height.saturating_sub(2) as usize;
    let shown = window::window(lines.len(), app.history_view().details, visible);
    let rendered: Vec<Line> = lines[shown]
        .iter()
        .map(|line| {
            let style = if line.starts_with('✗') {
                theme::bad()
            } else if line.starts_with('▲') {
                theme::warn()
            } else if line.starts_with('✓') {
                theme::ok()
            } else {
                theme::hint()
            };
            Line::from(Span::styled(line.clone(), style))
        })
        .collect();
    frame.render_widget(Paragraph::new(rendered).block(block), area);
}

/// The release text: the headline first, then the section the plan would write.
fn draw_release(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel("release", app.focus() == Focus::Release);
    let lines = app.release_lines();
    if lines.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::styled("no plan yet", theme::muted())).block(block),
            area,
        );
        return;
    }
    let visible = area.height.saturating_sub(2) as usize;
    let shown = window::window(lines.len(), app.history_view().scroll, visible);
    let rendered: Vec<Line> = lines[shown.clone()]
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let style = if shown.start + index == 0 {
                theme::accent()
            } else if line.starts_with('#') {
                theme::bright()
            } else {
                theme::hint()
            };
            Line::from(Span::styled(line.clone(), style))
        })
        .collect();
    frame.render_widget(Paragraph::new(rendered).block(block), area);
}

/// The new-branch line, centred; returns where the cursor sits in the typed
/// name.
fn draw_new_branch(frame: &mut Frame, app: &App) -> Option<(u16, u16)> {
    let field = app.new_branch()?;
    let area = frame.area();
    let width = area.width.saturating_sub(8).min(48);
    let height = 3;
    let popup = Rect::new(
        area.x + (area.width.saturating_sub(width)) / 2,
        area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::focused_panel())
        .title(" new branch ")
        .title_style(theme::focused_label());
    // The visible window follows the cursor so the cursor stays inside the box
    // when the name gets longer than the box is wide.
    let inner = width.saturating_sub(2) as usize;
    let cursor_at = field.cursor.min(field.text.chars().count());
    let offset = cursor_at.saturating_sub(inner.saturating_sub(1));
    let shown: String = field.text.chars().skip(offset).take(inner).collect();
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(shown, theme::focused_value()))).block(block),
        popup,
    );
    Some((popup.x + 1 + (cursor_at - offset) as u16, popup.y + 1))
}

/// The modal list, centred over whatever the section shows; the window follows
/// the selection like every other list.
fn draw_overlay(frame: &mut Frame, app: &mut App) {
    let Some(overlay) = app.overlay() else {
        return;
    };
    let title = overlay.title();
    let selected = overlay.selected();
    let rows = app.overlay_rows();
    let area = frame.area();
    let width = area.width.saturating_sub(8).min(56);
    let height = (rows.len() as u16 + 2).min(area.height.saturating_sub(2));
    let popup = Rect::new(
        area.x + (area.width.saturating_sub(width)) / 2,
        area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::focused_panel())
        .title(format!(" {title} "))
        .title_style(theme::focused_label());
    let visible = height.saturating_sub(2) as usize;
    app.viewport_mut().overlay = visible;
    let offset = window::follow(app.overlay_offset(), selected, visible);
    let shown = window::window(rows.len(), offset, visible);
    let lines: Vec<Line> = rows[shown.clone()]
        .iter()
        .enumerate()
        .map(|(index, row)| {
            if shown.start + index == selected {
                Line::from(Span::styled(format!("▸ {row}"), theme::focused_row()))
            } else {
                Line::from(Span::styled(format!("  {row}"), theme::hint()))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

/// Draws and handles keys until the app says it is done. `executor` runs the
/// effects the app asks for (git reads and writes) and feeds the results back.
pub fn run(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    executor: &mut dyn FnMut(&mut App, Effect),
) -> io::Result<()> {
    loop {
        while let Some(effect) = app.take_effect() {
            executor(app, effect);
        }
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

/// The composer: the form on top, the preview and the checks underneath.
fn draw_compose(frame: &mut Frame, app: &App, area: Rect) -> Option<(u16, u16)> {
    let budget = area.height.saturating_sub(form::LOWER_MIN_ROWS).max(1);
    let (form_height, cap) = form::fit(app, area, budget);
    let [top, lower] =
        Layout::vertical([Constraint::Length(form_height), Constraint::Min(0)]).areas(area);
    let [preview_area, checks_area] =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(lower);
    let cursor = form::draw_form(frame, app, top, cap);
    draw_preview(frame, app, preview_area);
    draw_checks(frame, app, checks_area);
    cursor
}

/// What the message will look like.
fn draw_preview(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel("preview", false);
    let empty =
        app.value(Field::Subject).trim().is_empty() && app.value(Field::Scope).trim().is_empty();
    let paragraph = if empty {
        Paragraph::new(Line::styled("start with a subject", theme::muted()))
    } else {
        Paragraph::new(app.form().commit().render()).wrap(Wrap { trim: false })
    };
    frame.render_widget(paragraph.block(block), area);
}

/// The checks: what the repair fixed, what is wrong, and the key that finishes.
fn draw_checks(frame: &mut Frame, app: &App, area: Rect) {
    let (errors, warnings) = validate::count(app.issues());
    let focused = app.focus() == Focus::Checks;
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(form::border_style(focused))
        .title(format!(
            " checks · {} · {} ",
            text::plural(errors, "error"),
            text::plural(warnings, "warning")
        ))
        .title_style(form::title_style(focused));
    let mut lines: Vec<Line> = Vec::new();
    for fix in app.fixes() {
        lines.push(Line::from(vec![
            Span::styled(" ✓ ", theme::ok()),
            Span::styled(format!("fixed: {fix}"), theme::hint()),
        ]));
    }
    if app.issues().is_empty() {
        lines.push(Line::from(vec![
            Span::styled(" ✓ ", theme::ok()),
            Span::styled("ready to commit", theme::ok()),
        ]));
    } else {
        for issue in app.issues() {
            let (symbol, style) = match issue.severity {
                Severity::Error => ("✗", theme::bad()),
                Severity::Warning => ("!", theme::warn()),
                Severity::Info => ("·", theme::hint()),
            };
            lines.push(Line::from(vec![
                Span::styled(format!(" {symbol} "), style),
                Span::styled(format!("{:<8}", issue.field), theme::muted()),
                Span::styled(issue.message.clone(), theme::hint()),
            ]));
        }
    }
    let prompt_style = if focused {
        theme::focused_label()
    } else {
        theme::muted()
    };
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        format!(" {}", app.prompt()),
        prompt_style,
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

/// Repository on the left, keys on the right; a message takes the whole row so
/// the reason git gave stays readable instead of being clipped by the hints.
fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let repository = match app.repo() {
        Some(repo) => Span::styled(format!(" {}", repo.branch), theme::accent()),
        None => Span::styled(" no git repository", theme::warn()),
    };
    let marker: Style = theme::muted();
    let mut spans = vec![Span::styled("⎇", marker), repository];
    if let Some(message) = app.message() {
        let first = message
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        spans.push(Span::styled(format!("  {first}"), theme::warn()));
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
        return;
    }
    let hints = app
        .key_hints()
        .into_iter()
        .map(|(key, label)| format!("{key} {label}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let keys_width = (hints.chars().count() as u16).min(area.width);
    let [left, right] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(keys_width)]).areas(area);
    frame.render_widget(Paragraph::new(Line::from(spans)), left);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(hints, theme::muted()))).right_aligned(),
        right,
    );
}

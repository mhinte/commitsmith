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
use ratatui::widgets::{
    Block, BorderType, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};

use crate::app::{App, BranchField, BranchState, Focus, Section, StagedState};
use crate::application::window;
use crate::application::workspace::DiffPane;
use crate::application::{Effect, Field};
use crate::domain::branch::BranchKind;
use crate::domain::text;
use crate::domain::validate::{self, Severity};

/// Width of the sidebar; wide enough for the longest label plus its marker.
pub const SIDEBAR_WIDTH: u16 = 14;
/// Narrower than this the sidebar is hidden and the section takes the width.
pub const SIDEBAR_FROM_WIDTH: u16 = 56;
/// Narrower terminals only get a message.
pub const MIN_WIDTH: u16 = 36;
/// Lower terminals only get a message.
pub const MIN_HEIGHT: u16 = 10;
/// What a terminal below the minimum gets.
pub const TOO_SMALL: &str = "terminal too small (36x10 needed)";
/// Below this height the compose section shows only the form.
const COMPOSE_LOWER_FROM_HEIGHT: u16 = 20;
/// Below this width or height history shows only the log.
const HISTORY_SPLIT_FROM_WIDTH: u16 = 40;
const HISTORY_SPLIT_FROM_HEIGHT: u16 = 12;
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
        frame.render_widget(
            Paragraph::new(Line::from(TOO_SMALL))
                .centered()
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let [main, footer] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let cursor = if area.width < SIDEBAR_FROM_WIDTH {
        // Too narrow for the sidebar: the section takes the whole width.
        draw_section(frame, app, main)
    } else {
        let [sidebar, content] =
            Layout::horizontal([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(0)]).areas(main);
        draw_sidebar(frame, app, sidebar);
        draw_section(frame, app, content)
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

/// The panel of the selected section; returns the terminal cursor, if any.
fn draw_section(frame: &mut Frame, app: &mut App, area: Rect) -> Option<(u16, u16)> {
    match app.section() {
        Section::Commit => draw_compose(frame, app, area),
        Section::Branches => {
            draw_branches(frame, app, area);
            None
        }
        Section::History => {
            draw_history(frame, app, area);
            None
        }
    }
}

/// The branches section: the branch list on the left; the files, and the diff
/// underneath them once one is open, on the right. On a narrow terminal only
/// the branch list; on a short one the diff is left out.
fn draw_branches(frame: &mut Frame, app: &mut App, area: Rect) {
    let branch_styles: Vec<Style> = app
        .branch_states()
        .into_iter()
        .map(|state| match state {
            BranchState::Head => theme::head(),
            BranchState::Remote => theme::remote(),
            BranchState::Local => theme::hint(),
        })
        .collect();
    if area.width < 44 {
        let viewport = app.viewport_mut();
        viewport.branches = area.height.saturating_sub(2) as usize;
        viewport.files = 0;
        viewport.diff = 0;
        viewport.files_hidden = true;
        viewport.diff_hidden = true;
        let rows = app.branch_rows();
        let selected = app.branches().selected;
        let offset = window::follow(app.branches().offset, selected, app.viewport().branches);
        draw_list(
            frame,
            area,
            "branches",
            &rows,
            offset,
            selected,
            app.focus() == Focus::Branches,
            &branch_styles,
        );
        return;
    }
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(38), Constraint::Min(0)]).areas(area);
    let split_diff = app.diff().is_some() && area.height >= 12;
    let (files_area, diff_area) = match split_diff {
        true => {
            let [up, down] =
                Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .areas(right);
            (up, Some(down))
        }
        false => (right, None),
    };
    {
        let viewport = app.viewport_mut();
        viewport.branches = left.height.saturating_sub(2) as usize;
        viewport.files = files_area.height.saturating_sub(2) as usize;
        viewport.diff = diff_area.map_or(0, |area| area.height.saturating_sub(2) as usize);
        viewport.files_hidden = false;
        viewport.diff_hidden = !split_diff;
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
        &branch_styles,
    );
    let files_title = format!("files · {} staged", app.staging().staged_count());
    let rows = app.file_rows();
    let styles: Vec<Style> = app
        .file_states()
        .into_iter()
        .map(|state| match state {
            StagedState::Staged => theme::ok(),
            StagedState::Partial => theme::warn(),
            StagedState::Unstaged => theme::hint(),
        })
        .collect();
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
        &styles,
    );
    if let (Some(diff_area), Some(diff)) = (diff_area, app.diff()) {
        draw_diff(frame, app, diff_area, diff);
    }
}

/// One list panel: the rows of `window::window(total, offset, visible)`; the
/// marked row is only lit when its panel has the keyboard. `styles` tints a
/// row (staged files); the selection keeps the focus style.
#[allow(clippy::too_many_arguments)]
fn draw_list(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    rows: &[String],
    offset: usize,
    selected: usize,
    focused: bool,
    styles: &[Style],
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
                let style = styles
                    .get(shown.start + index)
                    .copied()
                    .unwrap_or_else(theme::hint);
                Line::from(Span::styled(format!("  {row}"), style))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).block(block), area);
    scrollbar(frame, area, rows.len(), offset, visible);
}

/// A thin bar on the right border, only when the content is taller than the
/// pane — so scrollable panes are recognisable at a glance.
///
/// ratatui maps `position` onto `content_length - 1 + viewport`, so the length
/// is the number of scroll positions (`max_offset + 1`), not the number of
/// lines: with the line count the thumb stopped short of the end.
fn scrollbar(frame: &mut Frame, area: Rect, total: usize, offset: usize, visible: usize) {
    if visible == 0 || total <= visible {
        return;
    }
    let max_offset = window::max_offset(total, visible);
    let mut state = ScrollbarState::new(max_offset + 1)
        .position(offset.min(max_offset))
        .viewport_content_length(visible);
    frame.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("█")
            .track_style(theme::muted())
            .thumb_style(theme::accent()),
        area,
        &mut state,
    );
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
    scrollbar(frame, area, diff.lines.len(), diff.offset, visible);
}

/// The history section: the log on the left; the selected commit's details and
/// the release text on the right. Narrow or short terminals get the log only.
fn draw_history(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width < HISTORY_SPLIT_FROM_WIDTH || area.height < HISTORY_SPLIT_FROM_HEIGHT {
        let viewport = app.viewport_mut();
        viewport.log = area.height.saturating_sub(2) as usize;
        viewport.details = 0;
        viewport.release = 0;
        viewport.history_split_hidden = true;
        draw_log(frame, app, area);
        return;
    }
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(44), Constraint::Min(0)]).areas(area);
    let [top, bottom] =
        Layout::vertical([Constraint::Percentage(42), Constraint::Min(0)]).areas(right);
    {
        let viewport = app.viewport_mut();
        viewport.log = left.height.saturating_sub(2) as usize;
        viewport.details = top.height.saturating_sub(2) as usize;
        viewport.release = bottom.height.saturating_sub(2) as usize;
        viewport.history_split_hidden = false;
    }
    draw_log(frame, app, left);
    draw_details(frame, app, top);
    draw_release(frame, app, bottom);
}

/// The log list, in whatever area it gets.
fn draw_log(frame: &mut Frame, app: &App, area: Rect) {
    let title = format!("log · {}", app.history().len());
    let rows = app.log_rows();
    let selected = app.history_view().selected;
    if rows.is_empty() {
        let block = panel(&title, app.focus() == Focus::Log);
        frame.render_widget(
            Paragraph::new(Line::styled("no commits yet", theme::muted())).block(block),
            area,
        );
    } else {
        let offset = window::follow(app.history_view().log_offset, selected, app.viewport().log);
        draw_list(
            frame,
            area,
            &title,
            rows,
            offset,
            selected,
            app.focus() == Focus::Log,
            &[],
        );
    }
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
    scrollbar(
        frame,
        area,
        lines.len(),
        app.history_view().details,
        visible,
    );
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
    scrollbar(frame, area, lines.len(), app.history_view().scroll, visible);
}

/// The new-branch popup: the conventional type (Tab cycles), the description
/// and where the cursor sits in it.
fn draw_new_branch(frame: &mut Frame, app: &App) -> Option<(u16, u16)> {
    let field = app.new_branch()?;
    let area = frame.area();
    let width = area.width.saturating_sub(8).clamp(36, 68);
    let height = 5;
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
    let kind = &BranchKind::ALL[field.kind % BranchKind::ALL.len()];
    let prefix = app.config().ticket_prefix.as_str();
    let lead = field.lead(prefix);
    let value_width =
        (width.saturating_sub(2) as usize).saturating_sub(form::VALUE_OFFSET as usize);
    let mut cursor = None;
    let mut lines: Vec<Line> = Vec::new();

    // type line
    let active = field.focus == BranchField::Type;
    lines.push(popup_row(
        "type",
        active,
        vec![
            Span::styled(
                format!("[ {} ]", kind.as_str()),
                if active {
                    theme::bright()
                } else {
                    theme::accent()
                },
            ),
            Span::styled(
                format!("  {} · Tab line", kind.description()),
                theme::muted(),
            ),
        ],
    ));

    // ticket line
    let active = field.focus == BranchField::Ticket;
    let (shown, col) = if field.ticket.is_empty() {
        (String::new(), active.then_some(0usize))
    } else {
        form::window(&field.ticket, field.ticket_cursor, active, value_width)
    };
    let mut spans = vec![Span::styled(
        shown,
        if active {
            theme::bright()
        } else {
            theme::hint()
        },
    )];
    if field.ticket.is_empty() {
        spans.push(Span::styled("TICKET-123, optional", theme::muted()));
    }
    lines.push(popup_row("ticket", active, spans));
    if active {
        if let Some(col) = col {
            cursor = Some((popup.x + 1 + form::VALUE_OFFSET + col as u16, popup.y + 2));
        }
    }

    // name line: the fixed lead, then the description scrolling with its cursor
    let active = field.focus == BranchField::Name;
    let lead_cols = lead.chars().count();
    let room = value_width.saturating_sub(lead_cols).max(1);
    let (shown, col) = form::window(&field.text, field.cursor, active, room);
    let mut spans = vec![
        Span::styled(lead, theme::accent()),
        Span::styled(
            shown,
            if active {
                theme::bright()
            } else {
                theme::hint()
            },
        ),
    ];
    if field.text.is_empty() {
        spans.push(Span::styled("short description", theme::muted()));
    }
    lines.push(popup_row("name", active, spans));
    if active {
        if let Some(col) = col {
            cursor = Some((
                popup.x + 1 + form::VALUE_OFFSET + (lead_cols + col) as u16,
                popup.y + 3,
            ));
        }
    }

    frame.render_widget(Paragraph::new(lines).block(block), popup);
    cursor
}

/// One row of the new-branch popup in the form's layout: padded label, focus
/// marker, value; the active row carries the focus background.
fn popup_row<'a>(label: &str, active: bool, spans: Vec<Span<'a>>) -> Line<'a> {
    let marker = if active { "▌ " } else { "  " };
    let mut row = vec![
        Span::styled(
            format!(" {:<w$}", label, w = form::LABEL_WIDTH),
            if active {
                theme::focused_label()
            } else {
                theme::hint()
            },
        ),
        Span::styled(marker, theme::accent()),
    ];
    row.extend(spans);
    let line = Line::from(row);
    if active {
        line.style(theme::focused_row())
    } else {
        line
    }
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
    scrollbar(frame, popup, rows.len(), offset, visible);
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
            lines.push(Line::from(Span::styled(format!("  {label}"), theme::nav())));
        }
    }
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The composer: the form on top, the preview and the checks underneath. On a
/// short terminal the form takes all the rows.
fn draw_compose(frame: &mut Frame, app: &mut App, area: Rect) -> Option<(u16, u16)> {
    if area.height < COMPOSE_LOWER_FROM_HEIGHT {
        app.viewport_mut().compose_lower_hidden = true;
        let (form_height, cap) = form::fit(app, area, area.height.max(1));
        let form_area = Rect {
            height: form_height.min(area.height),
            ..area
        };
        return form::draw_form(frame, app, form_area, cap);
    }
    app.viewport_mut().compose_lower_hidden = false;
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
    let title = format!(
        " checks · {} · {} ",
        text::plural(errors, "error"),
        text::plural(warnings, "warning")
    );
    let block = panel(&title, false);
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
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        format!(" {}", app.prompt()),
        theme::muted(),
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
    let version = env!("CARGO_PKG_VERSION");
    // Version first: the hints on the right can cut the branch name, but never
    // the version.
    let repository = match app.repo() {
        Some(repo) => Span::styled(format!(" v{version} · {}", repo.branch), theme::accent()),
        None => Span::styled(format!(" v{version} · no git repository"), theme::warn()),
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
    let hints = app.key_hints();
    let hints_width: u16 = hints
        .iter()
        .map(|(key, label)| (key.chars().count() + 1 + label.chars().count()) as u16)
        .sum::<u16>()
        .saturating_add((hints.len().saturating_sub(1) as u16).saturating_mul(3));
    let keys_width = hints_width.min(area.width);
    let [left, right] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(keys_width)]).areas(area);
    frame.render_widget(Paragraph::new(Line::from(spans)), left);
    let mut hint_spans: Vec<Span> = Vec::new();
    for (index, (key, label)) in hints.iter().enumerate() {
        if index > 0 {
            hint_spans.push(Span::styled(" · ", theme::muted()));
        }
        hint_spans.push(Span::styled(*key, theme::key()));
        hint_spans.push(Span::styled(format!(" {label}"), theme::muted()));
    }
    frame.render_widget(
        Paragraph::new(Line::from(hint_spans)).right_aligned(),
        right,
    );
}

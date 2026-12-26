//! The form: the fields that make up a commit, their wrapping and the cursor.
//!
//! Wrapped values mean the cursor is not a column but a (row, column) pair; the
//! maths for that lives here, next to the drawing that needs it.

use ratatui::Frame;
use ratatui::layout::Margin;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};
use unicode_width::UnicodeWidthChar;

use super::theme;
use crate::app::{App, Focus};
use crate::application::Field;

/// Width of the label column, wide enough for `breaking`.
pub(crate) const LABEL_WIDTH: usize = 9;
/// Where the value starts, counted from the inner edge of the block: a space, the
/// label, a space and the focus marker.
pub(crate) const VALUE_OFFSET: u16 = LABEL_WIDTH as u16 + 3;
/// A multiline field shows at most this many rows.
pub(crate) const MULTILINE_ROWS: usize = 3;
/// Smallest the preview and checks panes may get.
pub(crate) const LOWER_MIN_ROWS: u16 = 6;
/// Rows the form needs at least: one per field, the reuse row, the borders.
const FORM_MIN_ROWS: u16 = Field::ALL.len() as u16 + 3;

/// How many rows the multiline fields add beyond their first row at `cap`.
fn extra_rows(app: &App, width: usize, cap: usize) -> usize {
    Field::ALL
        .iter()
        .filter(|field| field.multiline())
        .map(|field| wrap_field(app.value(*field), width).len().clamp(1, cap) - 1)
        .sum()
}

/// Height of the form block and the per-field row cap that makes it fit into
/// `budget` rows.
///
/// The cap is lowered from [`MULTILINE_ROWS`] to 1 until the whole form fits, so
/// the reuse row and the focused field never scroll off the smallest supported
/// terminal.
pub(crate) fn fit(app: &App, area: Rect, budget: u16) -> (u16, usize) {
    let width = value_width(area);
    let room = budget.saturating_sub(FORM_MIN_ROWS) as usize;
    let cap = (1..=MULTILINE_ROWS)
        .rev()
        .find(|cap| extra_rows(app, width, *cap) <= room)
        .unwrap_or(1);
    let height = FORM_MIN_ROWS + extra_rows(app, width, cap) as u16;
    (height, cap)
}

/// Columns a field's value may use.
fn value_width(area: Rect) -> usize {
    area.width.saturating_sub(2 + VALUE_OFFSET).max(1) as usize
}

/// Draws the form and returns the terminal cursor position, if any.
pub(crate) fn draw_form(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    cap: usize,
) -> Option<(u16, u16)> {
    let inner = area.inner(Margin::new(1, 1));
    let width = value_width(area);
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor: Option<(u16, u16)> = None;
    let mut row_y = inner.y;
    let mut subject_row = None;

    let focused = is_form_focused(app);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border_style(focused))
        .title(Line::from(Span::styled(" compose ", title_style(focused))));

    for field in Field::ALL {
        let active = app.overlay().is_none() && app.focus() == Focus::Field(field);
        let label_style = if active {
            theme::focused_label()
        } else {
            theme::hint()
        };
        let value_style = if active {
            theme::bright()
        } else {
            theme::hint()
        };
        let marker = if active { "▌ " } else { "  " };

        if field.multiline() {
            let wrapped = wrap_field(app.value(field), width);
            let total = wrapped.len().max(1);
            let rows = total.min(cap);
            // The window follows the cursor, so a line written past the window
            // still shows up and its cursor is drawn.
            let cursor_in_field = cursor_in_wrapped(&wrapped, app.cursor(field));
            let start = if active {
                cursor_in_field
                    .map(|(row, _)| row)
                    .unwrap_or(0)
                    .saturating_sub(rows.saturating_sub(1))
                    .min(total.saturating_sub(rows))
            } else {
                0
            };
            for (offset, text) in wrapped.iter().skip(start).take(rows).enumerate() {
                let index = start + offset;
                let label = if index == 0 {
                    format!(" {:<LABEL_WIDTH$}", field.label())
                } else {
                    " ".repeat(LABEL_WIDTH + 1)
                };
                let mut spans = vec![
                    Span::styled(label, label_style),
                    Span::styled(if index == 0 { marker } else { "  " }, theme::accent()),
                ];
                if index == 0 && app.value(field).is_empty() {
                    spans.push(Span::styled(field.hint(), theme::muted()));
                } else {
                    spans.push(Span::styled(text.clone(), value_style));
                }
                let line = Line::from(spans);
                lines.push(if active {
                    line.style(theme::focused_row())
                } else {
                    line
                });
                if active {
                    if let Some((row, col)) = cursor_in_field {
                        if row == index {
                            cursor = Some((inner.x + VALUE_OFFSET + col as u16, row_y));
                        }
                    }
                }
                row_y += 1;
            }
        } else {
            let value = app.value(field);
            let (display, cursor_col, hint) = single_field_text(app, field, active, value, width);
            let line = Line::from(vec![
                Span::styled(format!(" {:<LABEL_WIDTH$}", field.label()), label_style),
                Span::styled(marker, theme::accent()),
                Span::styled(display, value_style),
                Span::styled(hint, theme::muted()),
            ]);
            lines.push(if active {
                line.style(theme::focused_row())
            } else {
                line
            });
            if let Some(col) = cursor_col {
                cursor = Some((inner.x + VALUE_OFFSET + col as u16, row_y));
            }
            if field == Field::Subject {
                subject_row = Some(row_y);
            }
            row_y += 1;
        }
    }

    lines.push(reuse_row(
        app.overlay().is_none() && app.focus() == Focus::Reuse,
    ));
    frame.render_widget(Paragraph::new(lines).block(block), area);
    if let Some(row) = subject_row {
        draw_subject_counter(frame, app, area, row);
    }
    cursor
}

/// The last row of the form: the way to an earlier commit.
fn reuse_row<'a>(active: bool) -> Line<'a> {
    let line = Line::from(vec![
        Span::styled(
            format!(" {:<LABEL_WIDTH$}", "reuse"),
            if active {
                theme::focused_label()
            } else {
                theme::hint()
            },
        ),
        Span::styled(if active { "▌ " } else { "  " }, theme::accent()),
        Span::styled(
            "pick an earlier commit",
            if active {
                theme::bright()
            } else {
                theme::muted()
            },
        ),
    ]);
    if active {
        line.style(theme::focused_row())
    } else {
        line
    }
}

/// True while the keyboard sits in the form: a field or the reuse row, with no
/// list layered over it.
fn is_form_focused(app: &App) -> bool {
    app.overlay().is_none() && matches!(app.focus(), Focus::Field(_) | Focus::Reuse)
}

pub(crate) fn border_style(active: bool) -> ratatui::style::Style {
    if active {
        theme::focused_panel()
    } else {
        theme::idle_panel()
    }
}

pub(crate) fn title_style(active: bool) -> ratatui::style::Style {
    if active {
        theme::focused_panel()
    } else {
        theme::idle_title()
    }
}

/// What one line of a single-line field shows, where the cursor sits in it, and
/// the hint that goes behind the text.
fn single_field_text(
    app: &App,
    field: Field,
    active: bool,
    value: &str,
    width: usize,
) -> (String, Option<usize>, String) {
    if field == Field::Type {
        return (format!("[ {value} ]"), None, String::new());
    }
    // The subject row carries the counter on its right, so the text has to stop
    // short of it instead of running underneath.
    let room = if field == Field::Subject {
        width.saturating_sub(8)
    } else {
        width
    };
    let (display, col) = window(
        value,
        app.cursor(field),
        active && app.overlay().is_none(),
        room,
    );
    // Hints start right behind the marker, like the value and like `reuse`.
    let hint = if value.is_empty() {
        field.hint().to_string()
    } else {
        String::new()
    };
    (display, col, hint)
}

/// `12/72` on the right of the subject row.
fn draw_subject_counter(frame: &mut Frame, app: &App, area: Rect, row: u16) {
    let length = app.value(Field::Subject).chars().count();
    let max = app.config().max_subject;
    let style = if length > max {
        theme::bad()
    } else if length > app.config().recommended_subject {
        theme::warn()
    } else {
        theme::muted()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(format!("{length}/{max} "), style))).right_aligned(),
        Rect {
            x: area.x + 1,
            y: row,
            width: area.width.saturating_sub(2),
            height: 1,
        },
    );
}

/// Soft-wrap a field value to `width` cells.
pub(crate) fn wrap_field(value: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    let mut count = 0usize;

    for c in value.chars() {
        if c == '\n' {
            rows.push(std::mem::take(&mut row));
            count = 0;
            continue;
        }
        let w = cells(c);
        if count + w > width {
            rows.push(std::mem::take(&mut row));
            count = 0;
        }
        row.push(c);
        count += w;
    }
    rows.push(row);
    rows
}

/// Row and column (in screen cells) of a character offset inside wrapped rows.
pub(crate) fn cursor_in_wrapped(rows: &[String], cursor: usize) -> Option<(usize, usize)> {
    let mut remaining = cursor;
    for (row_idx, row) in rows.iter().enumerate() {
        let len = row.chars().count();
        if remaining <= len {
            let col = text_cells(&row.chars().take(remaining).collect::<String>());
            return Some((row_idx, col));
        }
        remaining -= len;
    }
    rows.len()
        .checked_sub(1)
        .map(|row| (row, text_cells(&rows[row])))
}

/// Columns a character occupies on screen. Terminals draw wide characters
/// (CJK, emoji) in two cells, so counting characters is not enough.
pub(crate) fn cells(c: char) -> usize {
    c.width().unwrap_or(0)
}

pub(crate) fn text_cells(text: &str) -> usize {
    text.chars().map(cells).sum()
}

/// Cut a string to at most `width` columns, keeping whole characters.
pub(crate) fn take_cells(text: &str, width: usize) -> (String, usize) {
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = cells(c);
        if used + w > width {
            break;
        }
        out.push(c);
        used += w;
    }
    (out, used)
}

/// Visible part of a single-line field plus the cursor column inside it.
pub(crate) fn window(
    value: &str,
    cursor: usize,
    active: bool,
    width: usize,
) -> (String, Option<usize>) {
    let normalized: String = value.replace('\n', " ");
    let chars: Vec<char> = normalized.chars().collect();
    let width = width.max(1);

    // Columns left of the cursor decide the scroll offset.
    let before: usize = chars
        .iter()
        .take(cursor.min(chars.len()))
        .map(|c| cells(*c))
        .sum();
    // Scroll just far enough that the cursor stays inside the field. The bounds
    // check has to come first: an empty field has no character to look at.
    let keep_visible = width.saturating_sub(1);
    let mut start_char = 0;
    let mut skipped = 0;
    while before.saturating_sub(skipped) > keep_visible && start_char < cursor {
        let Some(c) = chars.get(start_char) else {
            break;
        };
        skipped += cells(*c);
        start_char += 1;
    }

    let rest: String = chars[start_char..].iter().collect();
    let (display, _) = take_cells(&rest, width);

    if active {
        let col = (before.saturating_sub(skipped)).min(width.saturating_sub(1));
        (display, Some(col))
    } else {
        (display, None)
    }
}

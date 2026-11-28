//! The form: the fields that make up a commit, their wrapping and the cursor.
//!
//! Wrapped values mean the cursor is not a column but a (row, column) pair; the
//! maths for that lives here, next to the drawing that needs it.

use super::*;
use crate::ui::theme;

/// Draws the form and returns the terminal cursor position, if any.
pub(crate) fn draw_form(frame: &mut Frame, app: &App, area: Rect) -> Option<(u16, u16)> {
    let inner = area.inner(ratatui::layout::Margin::new(1, 1));
    let width = area.width.saturating_sub(LABEL_WIDTH as u16 + 4) as usize;
    let mut drawn = Drawn::new(inner);

    for (idx, field) in FIELDS.iter().enumerate() {
        // Folded fields keep their text and are still validated; they are just
        // not drawn.
        if app.field_visible(*field) {
            drawn.field(app, *field, idx, width, inner.x);
        }
    }

    let block = compose_block(app, area);
    frame.render_widget(Paragraph::new(Text::from(drawn.lines)).block(block), area);

    // The subject counter belongs to its field, not in a title far above it.
    if let Some(row) = drawn.subject_row {
        draw_subject_counter(frame, app, area, row);
    }

    drawn.cursor
}

/// How the field being drawn is marked: the focused one is lit and filled, the
/// rest are hints.
struct Focus {
    active: bool,
    label: Style,
    value: Style,
}

impl Focus {
    fn of(app: &App, idx: usize) -> Self {
        let active = idx == app.form.field && app.picker.is_none() && !app.show_help;
        Self {
            active,
            label: if active {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                HINT
            },
            value: if active { theme::bright() } else { HINT },
        }
    }

    /// The mark in front of the value: the focused field carries the caret.
    fn marker(&self) -> &'static str {
        if self.active { "▌ " } else { "  " }
    }
}

/// The rows of the form as they are built up, field by field.
///
/// A wrapped multiline field takes several rows, so the y position and the
/// cursor cannot be derived afterwards: they are collected while drawing.
struct Drawn {
    lines: Vec<Line<'static>>,
    cursor: Option<(u16, u16)>,
    subject_row: Option<u16>,
    row_y: u16,
    /// Left edge of the form, for the cursor column.
    x: u16,
}

impl Drawn {
    fn new(inner: Rect) -> Self {
        Self {
            lines: Vec::new(),
            cursor: None,
            subject_row: None,
            row_y: inner.y,
            x: inner.x,
        }
    }

    fn field(&mut self, app: &App, field: Field, idx: usize, width: usize, inner_x: u16) {
        self.x = inner_x;
        let focus = Focus::of(app, idx);
        if field.multiline() {
            self.multiline(app, field, &focus, width);
        } else {
            self.single(app, field, &focus, width);
        }
    }

    /// A multiline field is marked row by row, so the area reads as one block
    /// instead of three loose lines.
    fn multiline(&mut self, app: &App, field: Field, focus: &Focus, width: usize) {
        let value = app.value(field);
        let wrapped = wrap_field(value, width);
        let rows = wrapped.len().max(1).min(MULTILINE_ROWS as usize);
        for (line_idx, text) in wrapped.iter().take(rows).enumerate() {
            let label = if line_idx == 0 {
                format!(" {:<LABEL_WIDTH$}", field.label())
            } else {
                " ".repeat(LABEL_WIDTH + 1)
            };
            let mut spans = vec![
                Span::styled(label, focus.label),
                Span::styled(
                    if line_idx == 0 { focus.marker() } else { "  " },
                    theme::accent(),
                ),
            ];
            if line_idx == 0 && value.is_empty() {
                spans.push(Span::styled(format!("  {}", field.hint()), MUTED));
            } else {
                spans.push(Span::styled(text.clone(), focus.value));
            }
            let line = Line::from(spans);
            self.lines.push(if focus.active {
                line.style(theme::focused_row())
            } else {
                line
            });

            if focus.active && app.is_editing() {
                if let Some((row, col)) = cursor_in_wrapped(&wrapped, app.cursor()) {
                    if row == line_idx {
                        self.cursor = Some((self.x + VALUE_OFFSET + col as u16, self.row_y));
                    }
                }
            }
            self.row_y += 1;
        }
    }

    fn single(&mut self, app: &App, field: Field, focus: &Focus, width: usize) {
        let value = app.value(field);
        let (display, cursor_col, hint) = single_field_text(app, field, focus.active, value, width);
        let row = Line::from(vec![
            Span::styled(format!(" {:<LABEL_WIDTH$}", field.label()), focus.label),
            Span::styled(focus.marker(), theme::accent()),
            Span::styled(display, focus.value),
            Span::styled(hint, MUTED),
        ]);
        // Same mark as the wizard and the lists: the focused row is filled, so
        // the eye finds it without reading the labels.
        self.lines.push(if focus.active {
            row.style(theme::focused_row())
        } else {
            row
        });

        if let Some(col) = cursor_col {
            self.cursor = Some((self.x + VALUE_OFFSET + col as u16, self.row_y));
        }
        if field == Field::Subject && self.subject_row.is_none() {
            self.subject_row = Some(self.row_y);
        }
        self.row_y += 1;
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
    let (display, col) = window(value, app.cursor(), active && app.is_editing(), room);
    let hint = if value.is_empty() {
        format!("  {}", field.hint())
    } else {
        String::new()
    };
    (display, col, hint)
}

/// The frame around the form. The composer is the only thing on tab 1 that can
/// hold the keyboard, so it is lit whenever that tab is showing.
fn compose_block(app: &App, area: Rect) -> Block<'static> {
    let focused = app.tab == crate::application::tabs::Tab::Commit;
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(if focused {
            theme::focused_panel()
        } else {
            theme::idle_panel()
        })
        .title(Line::from(Span::styled(
            " compose ",
            if focused {
                theme::focused_panel()
            } else {
                theme::idle_title()
            },
        )));
    if area.width >= 46 {
        block = block.title_top(
            Line::from(Span::styled(format!("{}  ", app.type_label()), HINT)).right_aligned(),
        );
    }
    block
}

/// `12/72` on the right of the subject row, coloured before the limit is hit.
fn draw_subject_counter(frame: &mut Frame, app: &App, area: Rect, row: u16) {
    let (length, max) = subject_len(app);
    let color = if length > max {
        Color::Red
    } else if length > app.rules.recommended_subject {
        Color::Yellow
    } else {
        Color::DarkGray
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!("{length}/{max} "),
            Style::default().fg(color),
        )))
        .right_aligned(),
        Rect {
            x: area.x + 1,
            y: row,
            width: area.width.saturating_sub(2),
            height: 1,
        },
    );
}

/// Characters in the subject, and the limit they are measured against.
pub(crate) fn subject_len(app: &App) -> (usize, usize) {
    (
        app.form.commit.subject.chars().count(),
        app.rules.max_subject,
    )
}

/// Soft-wrap a field value to `width`.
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

/// Map a char index to (row, column) inside wrapped rows.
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

/// Cut a single-line value down to `width` characters around the cursor.
/// Columns a character occupies on screen. Terminals draw wide characters
/// (CJK, emoji) in two cells, so counting characters is not enough for the
/// cursor position.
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
    // check has to come first: an empty field has no character to look at, and
    // indexing it panicked the whole program on startup.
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

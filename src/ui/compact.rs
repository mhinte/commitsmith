use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Paragraph, Wrap};

use crate::app::{App, FIELDS, Field};
use crate::validate::{self, Severity};

use commitsmith::domain::text::fit;

use super::{HINT, KEY, MUTED, theme};

pub(crate) fn draw_compact(frame: &mut Frame, app: &App, area: Rect) {
    let [header, field, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(frame, app, header);
    draw_field(frame, app, field);
    draw_keys(frame, app, footer);
}

/// The message so far, and how far through the reachable fields the user is.
///
/// The header is rendered from the same template the commit uses, so a scope
/// typed a moment ago appears here before it appears anywhere else.
fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let (errors, warnings) = validate::count(&app.issues);
    let header_text = app
        .form
        .commit
        .render()
        .lines()
        .next()
        .unwrap_or_default()
        .to_string();
    let shown = match header_text.is_empty() {
        true => "(no type yet)".to_string(),
        false => header_text,
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {shown}"),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )))
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(MUTED)
                .title(Line::from(Span::styled(step(app), theme::accent())))
                .title_top(
                    Line::from(Span::styled(format!(" {errors}✗ {warnings}! "), MUTED))
                        .right_aligned(),
                ),
        )
        .wrap(Wrap { trim: false }),
        area,
    );
}

/// `2/3`, and `· amend` when Ctrl+A loaded a commit.
///
/// Only the fields this mode can reach are counted: the optional ones are
/// hidden, and "2/6" while three fields are on screen was a lie.
fn step(app: &App) -> String {
    let visible: Vec<Field> = FIELDS
        .iter()
        .copied()
        .filter(|field| app.field_visible(*field))
        .collect();
    let position = visible
        .iter()
        .position(|field| *field == app.active_field())
        .map_or(0, |index| index + 1);
    match app.form.amend {
        true => format!(" {position}/{} · amend ", visible.len()),
        false => format!(" {position}/{} ", visible.len()),
    }
}

/// The active field: its value with a caret where the cursor is, and below it
/// the error that concerns it — or the hint.
///
/// An error about the field you are typing belongs next to it, not in a count.
fn draw_field(frame: &mut Frame, app: &App, area: Rect) {
    let field = app.active_field();
    let error = first_error(app, field);
    let mut lines = vec![caret_line(app, field)];
    lines.push(Line::from(match &error {
        // The error replaces the hint: what is wrong is more useful than what the
        // field would like to be.
        Some(error) => Span::styled(format!(" {error}"), theme::bad()),
        None => Span::styled(
            format!(" {}{}", app.field_hint(), counter(app, field)),
            MUTED,
        ),
    }));
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(theme::accent())
                    .title(Line::from(Span::styled(
                        format!(" {} ", field.label()),
                        theme::accent(),
                    ))),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// The value with the caret drawn in, or `▌(empty)`.
fn caret_line<'a>(app: &App, field: Field) -> Line<'a> {
    let value = app.value(field);
    let cursor = app.cursor().min(value.chars().count());
    if value.is_empty() {
        return Line::from(Span::styled(" ▌(empty)", MUTED));
    }
    let mut chars = value.chars();
    let before: String = chars.by_ref().take(cursor).collect();
    let after: String = chars.collect();
    Line::from(vec![
        Span::raw(" "),
        Span::styled(before, Style::default().fg(Color::White)),
        Span::styled(
            "▌",
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(after, Style::default().fg(Color::White)),
    ])
}

/// The first error that names this field, if any.
fn first_error(app: &App, field: Field) -> Option<String> {
    app.issues
        .iter()
        .find(|issue| issue.field == field.label() && issue.severity == Severity::Error)
        .map(|issue| issue.message.clone())
}

/// ` · 12/72` for the subject, nothing for the fields that have no limit.
fn counter(app: &App, field: Field) -> String {
    if field != Field::Subject {
        return String::new();
    }
    format!(
        " · {}/{}",
        app.value(field).chars().count(),
        commitsmith::domain::commit::MAX_SUBJECT
    )
}

/// The keys, and the status or the version in the corner.
///
/// The row comes from the one table (`application::keys`) and is cut by the one
/// rule (`keys::fitting`), so the miniature view cannot advertise a key the full
/// form has dropped — and, unlike before, it keeps `?` and `1-3`: in a small
/// terminal the help and the way to the other tabs are exactly what one needs.
///
/// The keys get half the row; the rest is the corner, because a note or a
/// problem is the only thing this view cannot show anywhere else. Two keys are
/// always there when they fit, so the row is never empty.
fn draw_keys(frame: &mut Frame, app: &App, footer: Rect) {
    let entries = crate::application::keys::fitting(
        &crate::application::keys::rows(
            crate::application::tabs::Tab::Commit,
            crate::application::Panel::Branches,
        ),
        2,
        footer.width as usize / 2,
    );
    if entries.is_empty() {
        return;
    }
    let used = crate::application::keys::measure(&entries);
    // A status outranks the version number; both are cut, never wrapped.
    let corner = match app.status.is_empty() {
        true => format!("v{}", env!("CARGO_PKG_VERSION")),
        false => app.status.clone(),
    };
    let room = (footer.width as usize).saturating_sub(used + 1);
    let corner = match room {
        room if room >= 12 => format!("{} ", fit(&corner, room - 1)),
        _ => String::new(),
    };
    let corner_width = corner.chars().count() as u16;
    let [keys_area, corner_area] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(corner_width)]).areas(footer);

    let mut spans = Vec::new();
    for (index, (key, label)) in entries.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(format!(" {key} "), KEY));
        spans.push(Span::styled(format!(" {label}"), HINT));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), keys_area);
    if corner_width > 0 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(corner, MUTED))).right_aligned(),
            corner_area,
        );
    }
}

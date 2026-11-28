//! The two footer rows: the keys of this tab, the context at the right end, and
//! below them the file under the cursor and the last status message.
//!
//! Nothing here decides *which* key does what: `application::keys` owns that
//! table. This file only decides what still fits on a line.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::App;

use commitsmith::domain::text::{fit, fit_left};

use super::{HINT, KEY, MUTED, theme};

pub(crate) fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let keys = app.tab.pane_keys(app.branches.panel);
    // The context takes the right end of the top row; the keys only get what is
    // left. If the essentials cannot fit beside the name, the hints win.
    let context = branch_context(app, area.width);
    let context_width = width(&context);
    let entries = fitting_keys(&keys, area.width.saturating_sub(context_width + 1) as usize);
    draw_key_row(frame, app, area, &entries, context, context_width);

    let message_row = Rect {
        y: area.y + 1,
        height: 1,
        ..area
    };
    draw_message_row(frame, app, message_row);
}

/// How many cells a row of entries needs, projected onto one line.
fn measure(entries: &[(&str, &str)]) -> usize {
    entries
        .iter()
        .enumerate()
        .map(|(index, (key, label))| {
            let own = key.chars().count() + label.chars().count() + 3;
            if index == 0 { own } else { own + 1 }
        })
        .sum()
}

/// The keys that fit into `budget`, most useful first.
///
/// The first four entries of a tab are its essentials, the last two are the
/// global ones (`1-3`, `?`) and never dropped — a tab you cannot leave is worse
/// than a tab without hints. What sits between them is optional and is inserted
/// after `Tab`, as far as the line allows.
fn fitting_keys(
    keys: &[(&'static str, &'static str)],
    budget: usize,
) -> Vec<(&'static str, &'static str)> {
    let globals = keys.len().saturating_sub(2);
    let essentials: Vec<(&'static str, &'static str)> = keys[..4.min(globals)]
        .iter()
        .copied()
        .chain(keys[globals..].iter().copied())
        .collect();
    let optional = &keys[4.min(globals)..globals];

    let mut entries = essentials.clone();
    for take in 1..=optional.len() {
        let mut candidate = essentials.clone();
        for (index, extra) in optional.iter().take(take).enumerate() {
            candidate.insert(1 + index, *extra);
        }
        if measure(&candidate) <= budget {
            entries = candidate;
        } else {
            break;
        }
    }
    entries
}

/// The top row: key hints on the left, branch context on the right.
fn draw_key_row(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    entries: &[(&str, &str)],
    context: String,
    context_width: u16,
) {
    let mut spans = Vec::new();
    for (index, (key, label)) in entries.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(format!(" {key} "), KEY));
        spans.push(Span::styled(format!(" {label}"), HINT));
    }
    // The branch context sits where the version used to be: the same row as the
    // keys, the same place the eye looks for it.
    let [keys_area, context_area] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(context_width)])
            .areas(Rect { height: 1, ..area });

    frame.render_widget(Paragraph::new(Line::from(spans)), keys_area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            context,
            if app.repo.in_repository {
                MUTED
            } else {
                theme::warn()
            },
        )))
        .right_aligned(),
        context_area,
    );
}

/// The second row: the file under the cursor, and the status behind it.
///
/// The staging list is narrow, so the path is shortened first — the status keeps
/// its place instead of being overwritten.
fn draw_message_row(frame: &mut Frame, app: &App, row: Rect) {
    let room = row.width.saturating_sub(2) as usize;
    let mut left: Vec<Span> = Vec::new();
    let mut used = 0;
    if let Some(path) = highlighted_file(app) {
        let status_width = if app.status.is_empty() {
            0
        } else {
            width(&app.status) + 2
        };
        let shown = fit_left(&path, room.saturating_sub(status_width as usize).max(12));
        used = width(&shown) + 2;
        left.push(Span::styled(format!(" {shown}  "), HINT));
    }
    if !app.status.is_empty() {
        let status = fit(&app.status, room.saturating_sub(used as usize));
        left.push(Span::styled(status, theme::accent()));
    }
    if !left.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(left)),
            Rect {
                width: (room as u16).saturating_add(1),
                ..row
            },
        );
    }
}

/// Cells a string takes on screen.
fn width(text: &str) -> u16 {
    unicode_width::UnicodeWidthStr::width(text) as u16
}

/// Branch, sync state and profile: context, not decisions.
fn branch_context(app: &App, width: u16) -> String {
    // A narrow footer cannot carry branch, sync state and profile without eating
    // the keys; the profile is the part that stays.
    if width < 100 {
        return format!("{} ", app.config.profile);
    }
    if !app.repo.in_repository {
        return format!("no git repository · {} ", app.config.profile);
    }
    let mut parts: Vec<String> = Vec::new();
    if !app.repo.line.is_empty() {
        parts.push(app.repo.line.clone());
    }
    if let Some(sync) = app.sync_label() {
        parts.push(sync);
    }
    parts.push(app.config.profile.clone());
    format!("{} ", parts.join(" · "))
}

/// The file the staging cursor sits on, if this tab shows one.
fn highlighted_file(app: &App) -> Option<String> {
    // Tab 1 has no file list; there the footer is free for the status.
    (app.tab == crate::application::tabs::Tab::Branches)
        .then(|| app.branches.files.selected_path())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::{fitting_keys, measure};

    const K: &[(&str, &str)] = &[
        ("Tab", "next"),
        ("Space", "type"),
        ("Ctrl+U", "clear"),
        ("Ctrl+D", "message"),
        ("Ctrl+O", "fold"),
        ("?", "help"),
        ("1-3", "tabs"),
    ];

    #[test]
    fn the_globals_survive_any_budget() {
        // 75 cells is the cost of the four essentials plus both globals; with no
        // room at all they still stand, because a tab you cannot leave is worse
        // than a tab without hints.
        let narrow = fitting_keys(K, 0);
        assert_eq!(
            narrow,
            vec![
                ("Tab", "next"),
                ("Space", "type"),
                ("Ctrl+U", "clear"),
                ("Ctrl+D", "message"),
                ("?", "help"),
                ("1-3", "tabs"),
            ],
            "the globals are never dropped"
        );
    }

    #[test]
    fn optional_hints_come_back_when_there_is_room() {
        let wide = fitting_keys(K, 200);
        assert_eq!(wide.len(), K.len(), "{wide:?}");
        assert_eq!(
            wide[1],
            ("Ctrl+O", "fold"),
            "the optional hint goes right after the first essential"
        );
        assert_eq!(measure(&wide), 89, "the projection must not drift");
    }

    #[test]
    fn the_budget_decides_which_hint_is_dropped() {
        assert_eq!(fitting_keys(K, 88).len(), K.len() - 1, "one cell short");
        assert_eq!(fitting_keys(K, 89).len(), K.len());
        assert_eq!(fitting_keys(K, 75).len(), 6, "exactly the essentials");
    }
}

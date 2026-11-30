//! Tab 3, first half: the conventional log with its filter and lint marks.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::App;
use crate::application::log::type_counts;
use crate::ui::theme;

const MUTED: Style = theme::muted();
const HINT: Style = theme::hint();

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let visible = app.release.log.visible(&app.history.commits);
    let [list_area, right] =
        Layout::horizontal([Constraint::Percentage(52), Constraint::Min(42)]).areas(area);
    let [detail_area, release_area] =
        Layout::vertical([Constraint::Percentage(45), Constraint::Min(8)]).areas(right);

    draw_list(frame, app, list_area, visible.len());
    draw_detail(frame, app, detail_area);
    draw_release(frame, app, release_area);
}

/// Border of the list: lit while the list has the keyboard.
pub(crate) fn list_panel_style(app: &App) -> Style {
    if app.release.release_focus {
        theme::idle_panel()
    } else {
        theme::focused_panel()
    }
}

/// Title of the list: lit with the border, idle while the release text has the
/// keyboard.
pub(crate) fn list_title_style(app: &App) -> Style {
    if app.release.release_focus {
        theme::idle_title()
    } else {
        theme::focused_panel()
    }
}

/// Border of the release pane: the mirror of `list_panel_style`.
pub(crate) fn release_panel_style(app: &App) -> Style {
    if app.release.release_focus {
        theme::focused_panel()
    } else {
        theme::idle_panel()
    }
}

/// Title of the release pane: lit while the text has the keyboard.
pub(crate) fn release_title_style(app: &App) -> Style {
    if app.release.release_focus {
        theme::focused_panel()
    } else {
        theme::idle_title()
    }
}

fn draw_list(frame: &mut Frame, app: &App, area: Rect, matches: usize) {
    // While a message is being rewritten the line replaces the list: it is the
    // only thing the keys act on.
    if let Some(reword) = &app.release.reword {
        draw_reword(frame, reword, area);
        return;
    }

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(list_panel_style(app))
        .title(Line::from(Span::styled(
            list_title(app, matches),
            list_title_style(app),
        )));

    let height = area.height.saturating_sub(2) as usize;
    let mut lines = commit_rows(app, height, area.width);
    // The type summary belongs at the bottom: the title stays short, and the eye
    // finds the counts where the list ends (Marc, 26.11.).
    push_summary(app, height, &mut lines);

    frame.render_widget(Paragraph::new(Text::from(lines)).block(block), area);
}

/// The reword line: the message being rewritten, wrapped, with its keys.
fn draw_reword(frame: &mut Frame, reword: &crate::application::release_view::Reword, area: Rect) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::focused_panel())
        .title(Line::from(Span::styled(
            format!(" reword {} ", reword.short_id),
            theme::focused_panel(),
        )));
    let mut lines: Vec<Line> = Vec::new();
    for row in crate::ui::form::wrap_field(&reword.text, area.width.saturating_sub(4) as usize)
        .into_iter()
        .take(area.height.saturating_sub(3) as usize)
    {
        lines.push(Line::styled(format!(" {row}"), HINT));
    }
    lines.push(Line::styled(" Enter writes · Esc cancels", MUTED));
    frame.render_widget(Paragraph::new(Text::from(lines)).block(block), area);
}

/// `log · 20 · ↑2 local`, or the filter while it is being typed.
fn list_title(app: &App, matches: usize) -> String {
    // How many commits are local only: the same number the footer shows, read
    // from the sync pair the branch list already loaded — no extra git call.
    let local = app.repo.sync.map(|(ahead, _)| ahead).unwrap_or(0);
    let local_note = match local {
        0 => String::new(),
        ahead => format!(" · ↑{ahead} local"),
    };
    match &app.release.log.input {
        Some(text) => format!(" filter › {text}▏ "),
        None => {
            let filter = app.release.log.filter.describe();
            if filter.is_empty() {
                format!(" log · {}{local_note} ", app.history.commits.len())
            } else {
                format!(
                    " log · {filter} · {matches} of {}{local_note} ",
                    app.history.commits.len()
                )
            }
        }
    }
}

/// The visible rows, or the one line that says why there are none.
fn commit_rows(app: &App, height: usize, width: u16) -> Vec<Line<'static>> {
    let mut lines: Vec<Line> = Vec::new();
    let matches = app.release.log.visible(&app.history.commits).len();
    if app.history.commits.is_empty() {
        lines.push(Line::styled("  no commits yet", MUTED));
        return lines;
    }
    if matches == 0 {
        lines.push(Line::styled(
            format!("  no matches for “{}”", app.release.log.filter.describe()),
            MUTED,
        ));
        lines.push(Line::styled("  c clears the filter", MUTED));
        return lines;
    }

    // One row is kept for the summary line at the bottom of the list.
    let rows_height = height.saturating_sub(1).max(1);
    let offset = app
        .release
        .log
        .selected
        .saturating_sub(rows_height.saturating_sub(1));
    let name_width = width.saturating_sub(18) as usize;
    for (index, commit) in app
        .release
        .log
        .visible(&app.history.commits)
        .iter()
        .enumerate()
        .skip(offset)
    {
        if lines.len() >= rows_height {
            break;
        }
        lines.push(commit_row(
            app,
            commit,
            index == app.release.log.selected,
            name_width,
        ));
    }
    lines
}

/// One commit: a lint mark, its id, the type with its scope, and the summary.
fn commit_row(
    app: &App,
    commit: &crate::git::PastCommit,
    selected: bool,
    name_width: usize,
) -> Line<'static> {
    let (mark, mark_style) = match app.log_mark(commit) {
        crate::validate::Severity::Error => ("✗", theme::bad()),
        crate::validate::Severity::Warning => ("▲", theme::warn()),
        _ => ("✓", theme::ok()),
    };
    let kind = match (&commit.kind, &commit.scope) {
        _ if commit.merge => "merge".to_string(),
        (Some(kind), Some(scope)) => format!("{kind}({scope})"),
        (Some(kind), None) => kind.clone(),
        _ => "plain".to_string(),
    };
    let row = Line::from(vec![
        Span::styled(
            if selected { " ▌" } else { "  " },
            if selected {
                theme::focused_label()
            } else {
                MUTED
            },
        ),
        Span::styled(format!(" {mark} "), mark_style),
        // A local-only commit gets an arrow: it is the one thing that decides
        // whether the message can still be rewritten (E13-6). The cell is there
        // either way, so the columns do not jump.
        Span::styled(
            if app.is_local_commit(commit) {
                "↑ "
            } else {
                "  "
            },
            theme::warn(),
        ),
        Span::styled(format!("{} ", commit.short_id), HINT),
        Span::styled(
            format!("{kind:<9} "),
            if selected {
                theme::focused_value()
            } else {
                theme::idle_row()
            },
        ),
        Span::styled(
            fit(&commit.summary, name_width),
            if selected {
                theme::focused_value()
            } else {
                HINT
            },
        ),
    ]);
    if selected {
        row.style(theme::focused_row())
    } else {
        row
    }
}

/// `feat 12 · fix 3` under the list, in the row the list keeps for it.
fn push_summary(app: &App, height: usize, lines: &mut Vec<Line<'static>>) {
    if height <= 1 || app.history.commits.is_empty() {
        return;
    }
    let counts = type_counts(&app.history.commits);
    if counts.is_empty() {
        return;
    }
    lines.truncate(height - 1);
    lines.push(Line::styled(format!(" {counts}"), MUTED));
}

fn draw_detail(frame: &mut Frame, app: &App, area: Rect) {
    let selected = app
        .release
        .log
        .visible(&app.history.commits)
        .get(app.release.log.selected)
        .copied()
        .cloned();
    // The verdict belongs in the title: a small window cuts the lines below
    // first, and the title is read even when the pane is two rows tall.
    let findings: Vec<_> = selected
        .as_ref()
        .map(|commit| {
            app.log_issues(commit)
                .into_iter()
                .filter(|issue| issue.severity != crate::validate::Severity::Info)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let verdict = match &selected {
        None => String::new(),
        Some(commit) if commit.merge => " · merge".to_string(),
        Some(_) if findings.is_empty() => " · lint clean".to_string(),
        Some(_) => format!(
            " · {} issue{}",
            findings.len(),
            if findings.len() == 1 { "" } else { "s" }
        ),
    };
    let title_style = if findings.is_empty() {
        theme::idle_title()
    } else {
        theme::warn()
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::idle_panel())
        .title(Line::from(Span::styled(
            format!(" details{verdict} "),
            title_style,
        )));

    let mut lines: Vec<Line> = Vec::new();
    match selected {
        None => lines.push(Line::styled("  nothing selected", MUTED)),
        Some(commit) => {
            lines.push(Line::styled(format!("  {}", commit.header()), HINT));
            lines.push(Line::raw(""));
            if !commit.body.trim().is_empty() {
                lines.push(Line::raw(""));
                for line in commit.body.lines().take(12) {
                    lines.push(Line::styled(format!("  {line}"), HINT));
                }
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled(
                format!("  {} · {}", commit.author, commit.date),
                MUTED,
            ));
            // What exactly is wrong, not only that something is: the message is
            // the one the composer would show, in the shorter wording of 0.23.6.
            // Only what would block a commit: the "optional: …" hints belong in
            // the composer, where they help while writing, not in a review.
            if findings.is_empty() {
                lines.push(Line::styled("  ✓ would pass the hook today", theme::ok()));
            } else {
                for issue in findings.iter().take(6) {
                    let (mark, style) = match issue.severity {
                        crate::validate::Severity::Error => ("✗", theme::bad()),
                        crate::validate::Severity::Warning => ("▲", theme::warn()),
                        _ => ("✓", theme::ok()),
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("  {mark} "), style),
                        Span::styled(format!("{}: ", issue.field), MUTED),
                        Span::styled(issue.message.clone(), HINT),
                    ]));
                }
            }
            if !commit.files.is_empty() {
                lines.push(Line::raw(""));
                for file in commit.files.iter().take(8) {
                    lines.push(Line::styled(format!("  {file}"), MUTED));
                }
            }
        }
    }

    frame.render_widget(Paragraph::new(Text::from(lines)).block(block), area);
}

/// The next release: what it would be called, why, and the section that would be
/// written. Nothing here writes anything.
fn draw_release(frame: &mut Frame, app: &App, area: Rect) {
    let title = match &app.release.plan {
        Some(plan) => format!(" release · {} ", plan.next),
        None => " release ".to_string(),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(release_panel_style(app))
        .title(Line::from(Span::styled(title, release_title_style(app))));

    let height = area.height.saturating_sub(2) as usize;
    let mut lines: Vec<Line> = Vec::new();
    match &app.release.plan {
        None => lines.push(Line::styled("  no repository", MUTED)),
        Some(plan) => {
            // The whole text first, then the window: a release can be longer
            // than the pane, and `j`/`k` walk it (E13-7).
            lines.push(Line::styled(format!("  {}", plan.headline()), HINT));
            lines.push(Line::raw(""));
            for line in commitsmith::domain::release::render_section(plan, None).lines() {
                let style = if line.starts_with('#') {
                    theme::accent()
                } else {
                    HINT
                };
                lines.push(Line::styled(format!("  {line}"), style));
            }
            let offset = app
                .release
                .release_scroll
                .min(lines.len().saturating_sub(1));
            let window: Vec<Line> = lines.into_iter().skip(offset).take(height).collect();
            lines = window;
        }
    }

    frame.render_widget(Paragraph::new(Text::from(lines)).block(block), area);
}

/// Cut a line to `width` characters, with an ellipsis.
pub fn fit(text: &str, width: usize) -> String {
    commitsmith::domain::text::fit(text, width)
}

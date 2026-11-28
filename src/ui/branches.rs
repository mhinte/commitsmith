//! Tab 2: the branch explorer.
//!
//! One list, locals first and `HEAD` on top, then the remotes under a heading.
//! The actions live in the application layer; this module only draws state.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::App;
use crate::ui::theme;

use commitsmith::domain::text::fit_left;

const MUTED: Style = theme::muted();
const HINT: Style = theme::hint();

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();

    // Nothing to explore: say so and leave.
    if app.repo.git.is_none() {
        lines.extend(no_repository());
        frame.render_widget(Paragraph::new(Text::from(lines)).block(block(app)), area);
        return;
    }

    // In a detached HEAD no row carries the `●`: say where the work sits instead
    // of letting the user guess why nothing is marked.
    if let Some(short) = app.detached_at() {
        lines.push(Line::styled(
            format!("  detached HEAD at {short}"),
            theme::warn(),
        ));
        lines.push(Line::raw(""));
    }

    if app.branches.list.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::styled("  no local branches yet", MUTED));
        frame.render_widget(Paragraph::new(Text::from(lines)).block(block(app)), area);
        return;
    }

    lines.extend(branch_rows(app, area));
    if let Some(confirmation) = delete_confirmation(app) {
        lines.push(Line::raw(""));
        lines.push(confirmation);
    }

    frame.render_widget(Paragraph::new(Text::from(lines)).block(block(app)), area);
}

/// What tab 2 says outside a checkout, and the one key that helps.
fn no_repository() -> Vec<Line<'static>> {
    vec![
        Line::raw(""),
        Line::from(vec![
            Span::styled("  no repository ", theme::warn()),
            Span::styled("· open commitsmith inside a checkout", MUTED),
        ]),
        Line::raw(""),
        Line::styled("  1 back to the composer", HINT),
    ]
}

/// The list, scrolled so the selected row stays in view.
///
/// Keep it simple on purpose: the list is short and an offset is all the
/// explorer needs, no scroll widget.
fn branch_rows(app: &App, area: Rect) -> Vec<Line<'static>> {
    let height = area.height.saturating_sub(2) as usize;
    let offset = app
        .branches
        .list
        .selected
        .saturating_sub(height.saturating_sub(1));
    let width = area.width.saturating_sub(12) as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut remote_heading_drawn = false;

    for (index, branch) in app.branches.list.items.iter().enumerate().skip(offset) {
        if lines.len() >= height {
            break;
        }
        if branch.is_remote && !remote_heading_drawn {
            remote_heading_drawn = true;
            lines.push(Line::styled("  remotes", MUTED));
        }
        lines.push(branch_row(
            app,
            branch,
            index == app.branches.list.selected,
            width,
        ));
    }
    lines
}

/// One branch: the marker, `●` for `HEAD`, the name and the sync mark.
fn branch_row(
    app: &App,
    branch: &commitsmith::domain::ports::BranchInfo,
    selected: bool,
    width: usize,
) -> Line<'static> {
    let marker = if selected { "▸ " } else { "  " };
    let head = if branch.is_head { "● " } else { "○ " };
    let name = fit_left(&branch.name, width);
    let row = Line::from(vec![
        Span::styled(
            format!(" {marker}"),
            if selected {
                theme::focused_label()
            } else {
                MUTED
            },
        ),
        Span::styled(head, if branch.is_head { theme::ok() } else { MUTED }),
        Span::styled(
            format!("{name:<width$}"),
            if selected {
                theme::focused_value()
            } else if branch.is_remote {
                MUTED
            } else {
                theme::idle_row()
            },
        ),
        // The sync mark sits where the upstream name used to: the numbers say
        // more than `origin/main` and fit in a narrow panel.
        Span::styled(
            app.branches
                .list
                .sync_label(branch)
                .map(|label| format!(" {label}"))
                .unwrap_or_default(),
            if selected {
                theme::focused_label()
            } else {
                MUTED
            },
        ),
    ]);
    // The selected branch is filled, like the focused field in the composer.
    if selected {
        row.style(theme::focused_row())
    } else {
        row
    }
}

/// `d` asks once before a branch is gone.
fn delete_confirmation(app: &App) -> Option<Line<'static>> {
    app.branches.list.confirming.as_ref().map(|name| {
        Line::from(vec![
            Span::styled(" delete ", theme::warn()),
            Span::styled(format!("{name} · press d again, Esc keeps it "), HINT),
        ])
    })
}

fn block(app: &App) -> Block<'static> {
    let count = app.branches.list.len();
    let title = if count == 1 {
        " branches · 1 ".to_string()
    } else {
        format!(" branches · {count} ")
    };
    // The wizard and the other panes take the bright border when they have the
    // keyboard; the list is only lit while it is the one being used.
    let lit =
        !app.branches.wizard.open && app.branches.panel == crate::application::Panel::Branches;
    let (border, title_style) = if lit {
        (theme::focused_panel(), theme::focused_panel())
    } else {
        (theme::idle_panel(), theme::idle_title())
    };
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(Line::from(Span::styled(title, title_style)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pane cuts long names with the domain rule, keeping the end where the
    /// type and ticket live. The cutter itself lives in `domain::text::fit_left`
    /// now — this pins the width the list passes and what the user sees.
    #[test]
    fn a_long_branch_name_keeps_its_end() {
        assert_eq!(
            fit_left("feat/mmu/TICKET-1/add-thing", 80),
            "feat/mmu/TICKET-1/add-thing"
        );
        assert_eq!(fit_left("feat/mmu/TICKET-1/add-thing", 10), "…add-thing");
        assert_eq!(
            fit_left("feat/mmu/TICKET-1/add-thing", 10).chars().count(),
            10
        );
    }
}

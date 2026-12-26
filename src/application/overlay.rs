//! The modal lists: the type picker, the scope picker and the reuse list.

use crate::domain::history::PastCommit;
use crate::infrastructure::config::CommitType;

/// A modal list layered over the composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Type {
        items: Vec<CommitType>,
        selected: usize,
    },
    Scope {
        items: Vec<String>,
        selected: usize,
    },
    Reuse {
        commits: Vec<PastCommit>,
        selected: usize,
    },
}

impl Overlay {
    /// The title the box shows.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Type { .. } => "type",
            Self::Scope { .. } => "scope",
            Self::Reuse { .. } => "reuse",
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Type { items, .. } => items.len(),
            Self::Scope { items, .. } => items.len(),
            Self::Reuse { commits, .. } => commits.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Where the marker sits, as an index into [`Overlay::rows`].
    pub fn selected(&self) -> usize {
        match self {
            Self::Type { selected, .. }
            | Self::Scope { selected, .. }
            | Self::Reuse { selected, .. } => *selected,
        }
    }

    /// Moves the marker by `delta`, stopping at both ends.
    pub fn step(&mut self, delta: isize) {
        let len = self.len();
        if len == 0 {
            return;
        }
        let current = self.selected() as isize;
        let next = (current + delta).clamp(0, len as isize - 1);
        self.select(next as usize);
    }

    /// Puts the marker on `index`, never past the ends.
    pub fn select(&mut self, index: usize) {
        let last = self.len().saturating_sub(1);
        let index = index.min(last);
        match self {
            Self::Type { selected, .. }
            | Self::Scope { selected, .. }
            | Self::Reuse { selected, .. } => *selected = index,
        }
    }

    /// The rows the box lists: a number for the first nine entries, then the
    /// label. The number is the digit that picks the entry directly.
    pub fn rows(&self, emoji: bool, width: usize) -> Vec<String> {
        match self {
            Self::Type { items, .. } => items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let icon = if emoji {
                        item.emoji
                            .as_deref()
                            .map(|icon| format!("{icon} "))
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    format!(
                        "{}{:<10} {icon}{}",
                        number(index),
                        item.name,
                        item.description
                    )
                })
                .collect(),
            Self::Scope { items, .. } => items
                .iter()
                .enumerate()
                .map(|(index, scope)| format!("{}{scope}", number(index)))
                .collect(),
            Self::Reuse { commits, .. } => {
                commits.iter().map(|commit| commit.label(width)).collect()
            }
        }
    }
}

/// `1 ` … `9 ` for the first nine rows, two spaces after that.
fn number(index: usize) -> String {
    if index < 9 {
        format!("{} ", index + 1)
    } else {
        "  ".to_string()
    }
}

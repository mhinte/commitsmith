//! The new-branch popup: what it holds, how a name is built from it, and the
//! keys it takes.

use crate::application::Effect;
use crate::application::input;
use crate::domain::branch;
use crate::domain::prefill;
use crate::domain::slug::BranchSlug;
use crate::domain::ticket::TicketId;

use super::{App, edit_text};

/// Which line of the new-branch popup takes the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchField {
    Type,
    Ticket,
    Name,
}

impl BranchField {
    fn next(self) -> Self {
        match self {
            Self::Type => Self::Ticket,
            Self::Ticket => Self::Name,
            Self::Name => Self::Type,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Type => Self::Name,
            Self::Ticket => Self::Type,
            Self::Name => Self::Ticket,
        }
    }
}

/// Why a new-branch name could not be built, and the line it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    /// The description is empty or has nothing usable in it.
    Description,
    /// The ticket input does not parse; the message says why.
    Ticket(String),
}

impl NameError {
    /// What the footer says.
    pub fn message(&self) -> String {
        match self {
            Self::Description => "write a description for the branch name".to_string(),
            Self::Ticket(message) => message.clone(),
        }
    }

    /// The line `Enter` puts the keyboard back on, so the next keystrokes fix
    /// the thing the message complains about.
    pub fn field(&self) -> BranchField {
        match self {
            Self::Description => BranchField::Name,
            Self::Ticket(_) => BranchField::Ticket,
        }
    }
}

/// The new-branch popup: a conventional type, an optional ticket and a
/// description. `Enter` creates `<type>[/<TICKET-n>]/<slug>` — the description
/// always goes through the slug, so spaces become dashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBranch {
    /// Index into [`branch::BranchKind::ALL`].
    pub kind: usize,
    pub focus: BranchField,
    /// The ticket segment, as typed; empty means no ticket segment.
    pub ticket: String,
    pub ticket_cursor: usize,
    pub text: String,
    /// Cursor position, counted in characters.
    pub cursor: usize,
}

impl NewBranch {
    /// The type prefix, e.g. `feat/`.
    pub fn prefix(&self) -> &'static str {
        branch::BranchKind::ALL[self.kind % branch::BranchKind::ALL.len()].as_str()
    }

    /// Which line the popup is typing into.
    pub fn focus_field(&self) -> BranchField {
        self.focus
    }

    /// The branch name `Enter` would create, or why it cannot together with the
    /// line the popup should put the keyboard back on.
    pub fn name(&self, ticket_prefix: &str) -> Result<String, NameError> {
        let slug = BranchSlug::from_text(self.text.trim()).map_err(|_| NameError::Description)?;
        let mut parts = vec![self.prefix().to_string()];
        let ticket = self.ticket.trim();
        if !ticket.is_empty() {
            let id = TicketId::parse(ticket, ticket_prefix)
                .map_err(|error| NameError::Ticket(error.to_string()))?;
            parts.push(id.to_string());
        }
        parts.push(slug.as_str().to_string());
        Ok(parts.join("/"))
    }

    /// The `feat/` or `feat/TICKET-12/` in front of the typed description; the
    /// ticket shows in its canonical spelling when it parses.
    pub fn lead(&self, ticket_prefix: &str) -> String {
        let ticket = self.ticket.trim();
        match TicketId::parse(ticket, ticket_prefix) {
            Ok(id) if !ticket.is_empty() => format!("{}/{id}/", self.prefix()),
            _ => format!("{}/", self.prefix()),
        }
    }
}

impl App {
    /// `n`: start a new branch: a conventional type, a description.
    pub(super) fn open_new_branch(&mut self) {
        let kind = prefill::context(self.branch())
            .kind
            .and_then(|kind| {
                branch::BranchKind::ALL
                    .iter()
                    .position(|candidate| candidate.commit_type() == kind)
            })
            .unwrap_or(0);
        self.new_branch = Some(NewBranch {
            kind,
            focus: BranchField::Name,
            ticket: String::new(),
            ticket_cursor: 0,
            text: String::new(),
            cursor: 0,
        });
    }

    /// The keys of the new-branch popup: `Tab`/`Shift+Tab` change the line,
    /// `←`/`→` cycle the type in its line, Enter creates, Esc cancels.
    pub(super) fn handle_new_branch_key(&mut self, key: input::Key) {
        let Some(mut field) = self.new_branch.take() else {
            return;
        };
        let kinds = branch::BranchKind::ALL.len();
        match key.code {
            input::Code::Esc => return,
            input::Code::Tab => field.focus = field.focus.next(),
            input::Code::BackTab => field.focus = field.focus.prev(),
            input::Code::Enter => match field.name(&self.composer.config().ticket_prefix) {
                Ok(name) => {
                    self.effects.push_back(Effect::CreateBranch(name));
                    return;
                }
                Err(error) => {
                    field.focus = error.field();
                    self.message = Some(error.message());
                }
            },
            input::Code::Left | input::Code::Right if field.focus == BranchField::Type => {
                let right = key.code == input::Code::Right;
                field.kind = if right {
                    (field.kind + 1) % kinds
                } else {
                    (field.kind + kinds - 1) % kinds
                };
            }
            input::Code::Up | input::Code::Down if field.focus == BranchField::Type => {
                let down = key.code == input::Code::Down;
                field.kind = if down {
                    (field.kind + 1) % kinds
                } else {
                    (field.kind + kinds - 1) % kinds
                };
            }
            _ => match field.focus {
                BranchField::Ticket => edit_text(&mut field.ticket, &mut field.ticket_cursor, &key),
                BranchField::Name => edit_text(&mut field.text, &mut field.cursor, &key),
                BranchField::Type => {}
            },
        }
        self.new_branch = Some(field);
    }
}

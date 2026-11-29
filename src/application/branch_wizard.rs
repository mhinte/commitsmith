//! The conventional branch wizard of tab 2.
//!
//! It turns three inputs — type, ticket, description — into a branch name from
//! the template in the config. The naming rules live in the domain; this holds
//! what the user typed and what went wrong.

use std::fmt;

use commitsmith::domain::branch::{
    BranchError, BranchKind, BranchTemplate, ConventionalBranchName,
};
use commitsmith::domain::errors::GitError;
use commitsmith::domain::ports::GitBranch;
use commitsmith::domain::ticket::TicketId;

/// Which input has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardField {
    Kind,
    Ticket,
    Description,
}

impl WizardField {
    pub const ALL: [Self; 3] = [Self::Kind, Self::Ticket, Self::Description];

    pub fn label(self) -> &'static str {
        match self {
            Self::Kind => "type",
            Self::Ticket => "ticket",
            Self::Description => "description",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|field| *field == self)
            .unwrap_or(0)
    }

    /// The next field, wrapping at the end.
    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// State of the wizard. Closed means tab 2 shows the list alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchWizard {
    pub open: bool,
    pub field: WizardField,
    /// Caret position per field, counted in characters like the composer's.
    cursors: [usize; 2],
    pub kind: BranchKind,
    pub ticket: String,
    pub description: String,
    /// Set when the last attempt failed, shown under the preview.
    pub error: Option<String>,
}

impl Default for BranchWizard {
    fn default() -> Self {
        Self {
            open: false,
            field: WizardField::Kind,
            cursors: [0, 0],
            kind: BranchKind::Feat,
            ticket: String::new(),
            description: String::new(),
            error: None,
        }
    }
}

/// What to tell the user when the name cannot be built yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardPreview {
    pub name: String,
    pub is_complete: bool,
}

impl BranchWizard {
    /// Open with the defaults; closing keeps nothing.
    pub fn start(&mut self) {
        self.open = true;
        self.field = WizardField::Kind;
        self.cursors = [0, 0];
        self.kind = BranchKind::Feat;
        self.ticket.clear();
        self.description.clear();
        self.error = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.error = None;
    }

    /// The name the current inputs produce.
    ///
    /// `template` comes from the config and may be nonsense; then the standard
    /// template is used instead of refusing to work.
    pub fn preview(
        &self,
        author: Option<&str>,
        ticket_prefix: &str,
        template: &str,
    ) -> Result<WizardPreview, BranchError> {
        let author = author.unwrap_or_default();
        if author.trim().is_empty() {
            return Err(BranchError::Part(
                "author",
                "no author yet · run `commitsmith init`".to_string(),
            ));
        }
        let ticket = match self.ticket.trim() {
            "" => None,
            value => Some((value, ticket_prefix)),
        };
        let configured =
            BranchTemplate::parse(template).unwrap_or_else(|_| BranchTemplate::standard());
        // Without a ticket the four-part template would leave an empty path
        // segment; the shorter form is used instead.
        let template = if ticket.is_none() && configured.uses_ticket() {
            BranchTemplate::without_ticket()
        } else {
            configured
        };

        // An empty description is not an error, it is an unfinished form: show
        // the shape the name will have instead of scolding the user.
        if self.description.trim().is_empty() {
            // The same renderer the real name uses, so the shape on screen
            // cannot drift from what Enter would create.
            let ticket = match ticket {
                Some((value, prefix)) => Some(TicketId::parse(value, prefix)?.to_string()),
                None => None,
            };
            let name = template.fill(&commitsmith::domain::branch::BranchParts {
                kind: self.kind.as_str(),
                author,
                slug: "<description>",
                ticket: ticket.as_deref(),
            });
            return Ok(WizardPreview {
                name,
                is_complete: false,
            });
        }

        let problem = ConventionalBranchName::from_parts(
            self.kind,
            author,
            ticket,
            self.description.as_str(),
        )?;
        let rendered = problem.render(&template)?;
        Ok(WizardPreview {
            is_complete: !rendered.contains("//"),
            name: rendered,
        })
    }

    /// Create the branch and check it out. On success the wizard closes.
    pub fn create(
        &mut self,
        repo: &(impl GitBranch + ?Sized),
        author: Option<&str>,
        ticket_prefix: &str,
        template: &str,
    ) -> Result<String, String> {
        let preview = self
            .preview(author, ticket_prefix, template)
            .map_err(|error| describe(&error))?;
        if !preview.is_complete {
            let message = "describe the change first".to_string();
            self.error = Some(message.clone());
            return Err(message);
        }
        let checkout_failure = repo
            .create_branch(&preview.name)
            .map_err(|error| describe_git(&error))
            .and_then(|()| {
                repo.checkout(&preview.name)
                    .map_err(|error| describe_git(&error))
            });
        if let Err(message) = checkout_failure {
            self.error = Some(message.clone());
            return Err(message);
        }
        self.close();
        Ok(preview.name)
    }

    /// Caret position inside the focused text field.
    pub fn cursor(&self) -> usize {
        match self.field {
            WizardField::Kind => 0,
            WizardField::Ticket => self.cursors[0],
            WizardField::Description => self.cursors[1],
        }
    }

    fn cursor_slot(&self) -> Option<usize> {
        match self.field {
            WizardField::Kind => None,
            WizardField::Ticket => Some(0),
            WizardField::Description => Some(1),
        }
    }

    /// Move the caret inside the focused field, like the composer does.
    pub fn move_cursor(&mut self, delta: isize) {
        let Some(slot) = self.cursor_slot() else {
            return;
        };
        let len = self
            .current_text()
            .map(|text| text.chars().count())
            .unwrap_or(0);
        let cursor = self.cursors[slot];
        self.cursors[slot] = if delta < 0 {
            cursor.saturating_sub(delta.unsigned_abs())
        } else {
            (cursor + delta as usize).min(len)
        };
    }

    pub fn push_char(&mut self, c: char) {
        let Some(slot) = self.cursor_slot() else {
            self.error = None;
            return;
        };
        let cursor = self.cursors[slot];
        let text = match self.field {
            WizardField::Ticket => &mut self.ticket,
            _ => &mut self.description,
        };
        let mut chars: Vec<char> = text.chars().collect();
        chars.insert(cursor.min(chars.len()), c);
        *text = chars.into_iter().collect();
        self.cursors[slot] = (cursor + 1).min(text.chars().count());
        self.error = None;
    }

    /// The text of the focused field, when it is one that takes text.
    pub fn current_text(&self) -> Option<&str> {
        match self.field {
            WizardField::Kind => None,
            WizardField::Ticket => Some(&self.ticket),
            WizardField::Description => Some(&self.description),
        }
    }

    /// Move to the next or previous field.
    pub fn step(&mut self, delta: isize) {
        self.field = if delta < 0 {
            self.field.previous()
        } else {
            self.field.next()
        };
    }

    pub fn backspace(&mut self) {
        let Some(slot) = self.cursor_slot() else {
            return;
        };
        let cursor = self.cursors[slot];
        if cursor == 0 {
            return;
        }
        let text = match self.field {
            WizardField::Ticket => &mut self.ticket,
            _ => &mut self.description,
        };
        let mut chars: Vec<char> = text.chars().collect();
        chars.remove(cursor - 1);
        *text = chars.into_iter().collect();
        self.cursors[slot] = cursor - 1;
        self.error = None;
    }

    /// Delete the character under the caret.
    pub fn delete(&mut self) {
        let Some(slot) = self.cursor_slot() else {
            return;
        };
        let cursor = self.cursors[slot];
        let text = match self.field {
            WizardField::Ticket => &mut self.ticket,
            _ => &mut self.description,
        };
        let mut chars: Vec<char> = text.chars().collect();
        if cursor < chars.len() {
            chars.remove(cursor);
            *text = chars.into_iter().collect();
            self.error = None;
        }
    }

    /// Caret to the start or the end of the field.
    pub fn jump(&mut self, to_end: bool) {
        let Some(slot) = self.cursor_slot() else {
            return;
        };
        let len = self
            .current_text()
            .map(|text| text.chars().count())
            .unwrap_or(0);
        self.cursors[slot] = if to_end { len } else { 0 };
    }

    pub fn cycle_kind(&mut self, forward: bool) {
        let kinds = BranchKind::ALL;
        let index = kinds
            .iter()
            .position(|kind| *kind == self.kind)
            .unwrap_or(0);
        let next = if forward {
            (index + 1) % kinds.len()
        } else {
            (index + kinds.len() - 1) % kinds.len()
        };
        self.kind = kinds[next];
        self.error = None;
    }
}

/// Show a domain error in the wizard without the enum wrapper.
fn describe(error: &BranchError) -> String {
    error.to_string()
}

/// Same for the git error: the message is what the user reads.
fn describe_git(error: &GitError) -> String {
    error.to_string()
}

impl fmt::Display for WizardField {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> BranchWizard {
        let mut wizard = BranchWizard::default();
        wizard.start();
        wizard
    }

    fn standard() -> (&'static str, &'static str) {
        ("hima", "{type}/{author}/{ticket}/{slug}")
    }

    #[test]
    fn the_name_is_built_from_kind_author_ticket_and_slug() {
        let mut wizard = open();
        wizard.ticket = "1".to_string();
        wizard.description = "Add a thing".to_string();
        let (author, template) = standard();
        let preview = wizard.preview(Some(author), "TICKET", template).unwrap();
        assert_eq!(preview.name, "feat/hima/TICKET-1/add-a-thing");
        assert!(preview.is_complete);
    }

    #[test]
    fn without_a_ticket_the_shorter_template_is_used() {
        let mut wizard = open();
        wizard.description = "Add a thing".to_string();
        let (author, template) = standard();
        let preview = wizard.preview(Some(author), "TICKET", template).unwrap();
        assert_eq!(preview.name, "feat/hima/add-a-thing", "no empty segment");
        assert!(!preview.name.contains("//"));
    }

    #[test]
    fn a_missing_author_says_what_to_do() {
        let mut wizard = open();
        wizard.description = "x".to_string();
        let error = wizard
            .preview(None, "TICKET", "{type}/{author}/{slug}")
            .unwrap_err();
        assert!(error.to_string().contains("commitsmith init"), "{error}");
    }

    #[test]
    fn a_nameless_description_is_not_complete() {
        let wizard = open();
        let preview = wizard
            .preview(Some("hima"), "TICKET", "{type}/{author}/{slug}")
            .unwrap();
        assert!(!preview.is_complete);
    }

    #[test]
    fn a_broken_template_falls_back_to_the_standard_one() {
        let mut wizard = open();
        wizard.ticket = "9".to_string();
        wizard.description = "Fix it".to_string();
        let preview = wizard
            .preview(Some("hima"), "TICKET", "{nonsense}/{slug}")
            .unwrap();
        assert_eq!(preview.name, "feat/hima/TICKET-9/fix-it");
    }

    #[test]
    fn the_kind_cycles_through_all_branch_kinds() {
        let mut wizard = open();
        assert_eq!(wizard.kind, BranchKind::Feat);
        wizard.cycle_kind(true);
        assert_eq!(wizard.kind, BranchKind::Fix);
        wizard.cycle_kind(false);
        assert_eq!(wizard.kind, BranchKind::Feat);
        for _ in 0..BranchKind::ALL.len() {
            wizard.cycle_kind(false);
        }
        assert_eq!(wizard.kind, BranchKind::Feat, "wraps around");
    }

    #[test]
    fn creating_without_a_description_refuses_and_explains() {
        use crate::application::test_support::RecordingGit;
        let repo = RecordingGit::new(&["main"], "main");
        let mut wizard = open();
        let error = wizard
            .create(&repo, Some("hima"), "TICKET", "{type}/{author}/{slug}")
            .unwrap_err();
        assert!(error.contains("describe"), "{error}");
        assert_eq!(wizard.error.as_deref(), Some(error.as_str()));
        assert!(repo.calls().borrow().is_empty(), "nothing reached git");
    }
}

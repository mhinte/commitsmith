//! The terminal-free part of the use cases: the six fields of a message, the
//! effects an interface asks for, and the state of forms, lists and windows.
//!
//! Nothing here knows a terminal or a key: the TUI crate turns keys into these
//! states, a server would turn requests into them.

pub mod composer;
pub mod form;
pub mod history;
pub mod input;
pub mod overlay;
pub mod repo;
pub mod window;
pub mod workspace;

/// The six parts of a commit message, in reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Type,
    Scope,
    Subject,
    Body,
    Footer,
    Breaking,
}

impl Field {
    /// In the order the form shows them.
    pub const ALL: [Self; 6] = [
        Self::Type,
        Self::Scope,
        Self::Subject,
        Self::Body,
        Self::Footer,
        Self::Breaking,
    ];

    /// The label the form shows in front of the value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Scope => "scope",
            Self::Subject => "subject",
            Self::Body => "body",
            Self::Footer => "footer",
            Self::Breaking => "breaking",
        }
    }

    /// The hint an empty field shows.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Type => "Enter: pick",
            // No "Enter: pick" here: the picker only exists when the config
            // names scopes; the footer says so then.
            Self::Scope => "optional, the part it touches",
            Self::Subject => "imperative, no period",
            Self::Body => "why and what, optional",
            Self::Footer => "Refs ABC-12, optional",
            Self::Breaking => "what breaks, optional",
        }
    }

    /// Fields that accept line breaks.
    pub fn multiline(self) -> bool {
        matches!(self, Self::Body | Self::Footer | Self::Breaking)
    }

    /// The field an issue names, when the form has one of that name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.label() == name)
    }

    /// Where this field sits in [`Field::ALL`].
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|field| *field == self)
            .unwrap_or(0)
    }
}

/// What the app asks the git side to do; the application never runs git itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Re-read branches and files, close the diff.
    Refresh,
    Checkout(String),
    CreateBranch(String),
    Stage(Vec<String>),
    Unstage(Vec<String>),
    /// Read the diff of one file and open the pane.
    LoadDiff {
        path: String,
        staged: bool,
    },
    /// Build the release plan for `basis` (measured against `base` when
    /// branching); `note` puts the headline into the footer — `b` wants that,
    /// entering the section does not.
    Plan {
        basis: history::Basis,
        base: Option<String>,
        tag_prefix: String,
        note: bool,
    },
    /// Write the release section to `root/name`.
    Export {
        name: String,
    },
}

//! The use cases and their state.
//!
//! Nothing in here names the terminal: keys arrive as [`input::Key`], and the
//! drawing layer reads what [`App`] exposes.

pub mod input;
pub mod repo;

use crate::infrastructure::config::Config;

/// The three places the sidebar leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Commit,
    Branches,
    History,
}

impl Section {
    /// In sidebar order.
    pub const ALL: [Self; 3] = [Self::Commit, Self::Branches, Self::History];

    /// The label the sidebar shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Branches => "branches",
            Self::History => "history",
        }
    }

    /// Where this section sits in [`Section::ALL`].
    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or(0)
    }
}

/// Where the keys go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Content,
}

/// Everything the terminal shows and every decision it makes.
pub struct App {
    config: Config,
    repo: Option<repo::RepoInfo>,
    section: Section,
    focus: Focus,
    should_quit: bool,
}

impl App {
    pub fn new(config: Config, repo: Option<repo::RepoInfo>) -> Self {
        Self {
            config,
            repo,
            section: Section::Commit,
            focus: Focus::Sidebar,
            should_quit: false,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn repo(&self) -> Option<&repo::RepoInfo> {
        self.repo.as_ref()
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// One key press. Modifiers are not consulted: the skeleton has no chords.
    pub fn handle_key(&mut self, key: input::Key) {
        match (self.focus, key.code) {
            (Focus::Sidebar, input::Code::Up) => self.step_section(-1),
            (Focus::Sidebar, input::Code::Down) => self.step_section(1),
            (Focus::Sidebar, input::Code::Enter) => self.focus = Focus::Content,
            (Focus::Content, input::Code::Esc) => self.focus = Focus::Sidebar,
            (Focus::Sidebar, input::Code::Esc) => self.should_quit = true,
            (_, input::Code::Tab | input::Code::BackTab) => self.focus = toggle(self.focus),
            _ => {}
        }
    }

    /// Moves the section by `delta`, stopping at the ends of the sidebar.
    fn step_section(&mut self, delta: isize) {
        let position = self.section.index();
        let last = Section::ALL.len() - 1;
        let next = position.saturating_add_signed(delta).min(last);
        self.section = Section::ALL[next];
    }
}

fn toggle(focus: Focus) -> Focus {
    match focus {
        Focus::Sidebar => Focus::Content,
        Focus::Content => Focus::Sidebar,
    }
}

#[cfg(test)]
mod tests;

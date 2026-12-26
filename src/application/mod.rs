//! The use cases and their state.
//!
//! Nothing in here names the terminal: keys arrive as [`input::Key`], and the
//! drawing layer reads what [`App`] exposes.

pub mod form;
pub mod input;
pub mod overlay;
pub mod repo;

use crate::domain::commit;
use crate::domain::history::PastCommit;
use crate::domain::prefill;
use crate::domain::repair;
use crate::domain::validate::{self, Issue, Rules, Severity};
use crate::infrastructure::config::Config;
use form::Form;
use overlay::Overlay;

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
            Self::Scope => "Enter: pick",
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
    pub(crate) fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|field| *field == self)
            .unwrap_or(0)
    }
}

/// Where the keys go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Field(Field),
    Reuse,
    Checks,
}

/// What the composer hands back to the CLI when it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Print the message (the default mode, like V1 without `--commit`).
    Write(String),
    /// Hand the message to `git commit -m`.
    Commit(String),
}

/// The stops of the `commit` section in reading order; the preview is display
/// only and has no stop.
const COMMIT_STOPS: [Focus; 9] = [
    Focus::Sidebar,
    Focus::Field(Field::Type),
    Focus::Field(Field::Scope),
    Focus::Field(Field::Subject),
    Focus::Field(Field::Body),
    Focus::Field(Field::Footer),
    Focus::Field(Field::Breaking),
    Focus::Reuse,
    Focus::Checks,
];

/// Sections that have nothing focusable yet keep the sidebar as their only stop.
const SIDEBAR_ONLY: [Focus; 1] = [Focus::Sidebar];

/// Everything the terminal shows and every decision it makes.
pub struct App {
    config: Config,
    repo: Option<repo::RepoInfo>,
    commit_mode: bool,
    section: Section,
    focus: Focus,
    form: Form,
    rules: Rules,
    issues: Vec<Issue>,
    /// What the repair corrected on the last commit attempt.
    fixes: Vec<String>,
    history: Vec<PastCommit>,
    overlay: Option<Overlay>,
    outcome: Option<Outcome>,
    should_quit: bool,
}

impl App {
    pub fn new(config: Config, repo: Option<repo::RepoInfo>, commit_mode: bool) -> Self {
        let kind = config
            .types()
            .first()
            .map(|kind| kind.name.clone())
            .unwrap_or_default();
        let rules = Rules::new(
            config.type_names(),
            config.max_subject,
            config.recommended_subject,
        );
        let mut app = Self {
            config,
            repo,
            commit_mode,
            section: Section::Commit,
            focus: Focus::Sidebar,
            form: Form::with_kind(kind),
            rules,
            issues: Vec::new(),
            fixes: Vec::new(),
            history: Vec::new(),
            overlay: None,
            outcome: None,
            should_quit: false,
        };
        app.seed_type();
        app.seed_footer();
        app.revalidate();
        app
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn repo(&self) -> Option<&repo::RepoInfo> {
        self.repo.as_ref()
    }

    pub fn commit_mode(&self) -> bool {
        self.commit_mode
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn form(&self) -> &Form {
        &self.form
    }

    /// Value of a field, for rendering.
    pub fn value(&self, field: Field) -> &str {
        self.form.value(field)
    }

    /// Cursor of a field, counted in characters.
    pub fn cursor(&self, field: Field) -> usize {
        self.form.cursor(field)
    }

    /// What the checks pane lists for the current form.
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// The line the checks pane shows for the finishing key.
    pub fn prompt(&self) -> &'static str {
        if self.commit_mode {
            "Enter: commit"
        } else {
            "Enter: write"
        }
    }

    /// The keys the footer names for the current focus, most important first.
    pub fn key_hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.overlay.is_some() {
            return vec![("↑↓", "select"), ("Enter", "take"), ("Esc", "close")];
        }
        match self.focus {
            Focus::Sidebar if self.section != Section::Commit => {
                vec![("↑↓", "section"), ("Esc", "quit")]
            }
            Focus::Sidebar => vec![
                ("↑↓", "section"),
                ("Tab", "focus"),
                ("Enter", "open"),
                ("Esc", "quit"),
            ],
            Focus::Field(field) => match field {
                Field::Type => vec![
                    ("Tab", "next"),
                    ("←→", "type"),
                    ("Enter", "pick"),
                    ("Esc", "back"),
                ],
                Field::Scope if !self.config.scopes.is_empty() => {
                    vec![("Tab", "next"), ("Enter", "pick"), ("Esc", "back")]
                }
                Field::Subject | Field::Scope => {
                    vec![("Tab", "next"), ("Enter", "next"), ("Esc", "back")]
                }
                _ => vec![("Tab", "next"), ("Enter", "new line"), ("Esc", "back")],
            },
            Focus::Reuse => vec![("Enter", "pick"), ("Tab", "next"), ("Esc", "back")],
            Focus::Checks => vec![
                ("Tab", "next"),
                ("Enter", if self.commit_mode { "commit" } else { "write" }),
                ("Esc", "back"),
            ],
        }
    }

    /// What the repair corrected on the last commit attempt.
    pub fn fixes(&self) -> &[String] {
        &self.fixes
    }

    /// What the composer hands back when it closes, if it finished.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// The commits the `reuse` list offers.
    pub fn history(&self) -> &[PastCommit] {
        &self.history
    }

    /// The commits read before the app was built.
    pub fn set_history(&mut self, commits: Vec<PastCommit>) {
        self.history = commits;
    }

    /// The open list, when one is.
    pub fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }

    /// The rows of the open list, as the box shows them.
    pub fn overlay_rows(&self) -> Vec<String> {
        self.overlay
            .as_ref()
            .map(|overlay| overlay.rows(self.config.emoji, 48))
            .unwrap_or_default()
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// One key press. Modifiers are not consulted except to keep chords out of
    /// the text; the grammar is Tab, Enter, arrows, Esc, typing.
    pub fn handle_key(&mut self, key: input::Key) {
        if self.overlay.is_some() {
            self.handle_overlay_key(key);
            return;
        }
        if matches!(key.code, input::Code::Tab | input::Code::BackTab) {
            self.step_focus(key.code == input::Code::Tab);
            return;
        }
        match self.focus {
            Focus::Sidebar => self.handle_sidebar_key(key),
            Focus::Field(field) => self.handle_field_key(field, key),
            Focus::Reuse => match key.code {
                input::Code::Enter => self.open_reuse(),
                input::Code::Esc => self.focus = Focus::Sidebar,
                _ => {}
            },
            Focus::Checks => match key.code {
                input::Code::Enter => self.finish(),
                input::Code::Esc => self.focus = Focus::Sidebar,
                _ => {}
            },
        }
    }

    /// The sidebar: arrows change the section, Enter walks into it, Esc quits.
    fn handle_sidebar_key(&mut self, key: input::Key) {
        match key.code {
            input::Code::Up => self.step_section(-1),
            input::Code::Down => self.step_section(1),
            input::Code::Enter if self.section == Section::Commit => {
                self.focus = Focus::Field(Field::Type);
            }
            input::Code::Enter => {}
            input::Code::Esc => self.should_quit = true,
            _ => {}
        }
    }

    /// The keys of one field: text, cursor, Enter and the arrows that leave it.
    fn handle_field_key(&mut self, field: Field, key: input::Key) {
        match key.code {
            input::Code::Esc => self.focus = Focus::Sidebar,
            input::Code::Enter => self.enter_field(field),
            input::Code::Left => self.left_right(field, -1),
            input::Code::Right => self.left_right(field, 1),
            input::Code::Home => self.form.home(field),
            input::Code::End => self.form.end(field),
            input::Code::Up => self.up_down(field, -1),
            input::Code::Down => self.up_down(field, 1),
            input::Code::Backspace => {
                if self.form.backspace(field) {
                    self.edited(field);
                }
            }
            input::Code::Delete => {
                if self.form.delete(field) {
                    self.edited(field);
                }
            }
            input::Code::Char(c) if Self::is_text_key(key, c) => self.type_char(field, c),
            _ => {}
        }
    }

    /// True when the key is printable text and no chord is held.
    fn is_text_key(key: input::Key, c: char) -> bool {
        c >= ' '
            && !key.modifiers.contains(input::Modifiers::CONTROL)
            && !key.modifiers.contains(input::Modifiers::ALT)
    }

    /// Inserts one typed character and takes the consequences.
    fn type_char(&mut self, field: Field, c: char) {
        let inserted = self.form.insert(field, c);
        if inserted {
            self.edited(field);
        }
    }

    /// Enter on the checks pane: repair what is unambiguous, refuse while an
    /// error is left, otherwise hand the message back to the CLI.
    fn finish(&mut self) {
        self.fixes.clear();
        self.repair_message();
        self.revalidate();
        if let Some(issue) = self
            .issues
            .iter()
            .find(|issue| issue.severity == Severity::Error)
        {
            let field = Field::from_name(issue.field).unwrap_or(Field::Subject);
            self.focus_on(field);
            return;
        }
        let message = self.form.commit.render();
        self.outcome = Some(if self.commit_mode {
            Outcome::Commit(message)
        } else {
            Outcome::Write(message)
        });
        self.should_quit = true;
    }

    /// Runs the repair over the rendered message and loads the result back into
    /// the form, recording what was fixed. A message that does not parse stays
    /// as the user wrote it.
    fn repair_message(&mut self) {
        let rendered = self.form.commit.render();
        let repaired = repair::repair(&rendered);
        if repaired.fixes.is_empty() {
            return;
        }
        let parsed = commit::parse(&repaired.text);
        if parsed.header_ok {
            self.form.load(parsed.commit);
            self.fixes = repaired.fixes.into_iter().map(|fix| fix.what).collect();
        }
    }

    /// Enter: pick on the type and the scope, a line break in a multiline
    /// field, the next stop everywhere else.
    fn enter_field(&mut self, field: Field) {
        match field {
            Field::Type => self.open_type_picker(),
            Field::Scope if !self.config.scopes.is_empty() => self.open_scope_picker(),
            Field::Subject | Field::Scope => self.step_focus(true),
            Field::Body | Field::Footer | Field::Breaking => {
                if self.form.insert(field, '\n') {
                    self.edited(field);
                }
            }
        }
    }

    /// The type picker, with the marker on the current type.
    fn open_type_picker(&mut self) {
        let items = self.config.types().to_vec();
        if items.is_empty() {
            return;
        }
        let selected = items
            .iter()
            .position(|item| item.name == self.form.commit.kind)
            .unwrap_or(0);
        self.overlay = Some(Overlay::Type { items, selected });
    }

    /// The scope picker; only offered when the config names scopes.
    fn open_scope_picker(&mut self) {
        let items = self.config.scopes.clone();
        if items.is_empty() {
            return;
        }
        let current = self.form.commit.scope.trim();
        let selected = items.iter().position(|scope| scope == current).unwrap_or(0);
        self.overlay = Some(Overlay::Scope { items, selected });
    }

    /// The reuse list; empty history opens nothing.
    fn open_reuse(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.overlay = Some(Overlay::Reuse {
            commits: self.history.clone(),
            selected: 0,
        });
    }

    /// The keys of an open overlay: arrows, Enter, Esc and the digits 1–9,
    /// which pick their row directly.
    fn handle_overlay_key(&mut self, key: input::Key) {
        match key.code {
            input::Code::Up => self.step_overlay(-1),
            input::Code::Down => self.step_overlay(1),
            input::Code::Enter => self.take_overlay(),
            input::Code::Esc => self.overlay = None,
            input::Code::Char(c) if ('1'..='9').contains(&c) => {
                let index = (c as u8 - b'1') as usize;
                let present = self
                    .overlay
                    .as_ref()
                    .is_some_and(|overlay| index < overlay.len());
                if present {
                    if let Some(overlay) = self.overlay.as_mut() {
                        overlay.select(index);
                    }
                    self.take_overlay();
                }
            }
            _ => {}
        }
    }

    fn step_overlay(&mut self, delta: isize) {
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.step(delta);
        }
    }

    /// Applies the highlighted entry and closes the list.
    fn take_overlay(&mut self) {
        let Some(overlay) = self.overlay.take() else {
            return;
        };
        self.fixes.clear();
        match overlay {
            Overlay::Type { items, selected } => {
                if let Some(item) = items.get(selected) {
                    self.form.set(Field::Type, item.name.clone());
                    self.focus_on(Field::Scope);
                    self.revalidate();
                }
            }
            Overlay::Scope { items, selected } => {
                if let Some(scope) = items.get(selected) {
                    self.form.set(Field::Scope, scope.clone());
                    self.focus_on(Field::Subject);
                    self.revalidate();
                }
            }
            Overlay::Reuse { commits, selected } => {
                if let Some(past) = commits.get(selected) {
                    let commit = past.reused();
                    self.form.load(commit);
                    self.form.footer_seed = None;
                    self.form.set(Field::Footer, String::new());
                    self.seed_footer();
                    self.form.type_touched = true;
                    self.focus_on(Field::Subject);
                    self.revalidate();
                }
            }
        }
    }

    /// Moves the focus into a field, with that field's cursor clamped to its text.
    fn focus_on(&mut self, field: Field) {
        self.focus = Focus::Field(field);
        self.form.focus(field);
    }

    /// Left and right: the cursor in text, the next type in the type field.
    fn left_right(&mut self, field: Field, delta: isize) {
        if field == Field::Type {
            let types = self.config.type_names();
            if self.form.cycle_type(&types, delta > 0) {
                self.revalidate();
            }
        } else {
            self.form.move_cursor(field, delta);
        }
    }

    /// Up and down: along the lines of a multiline field, else to the next stop.
    fn up_down(&mut self, field: Field, delta: isize) {
        if self.form.line_move(field, delta) {
            return;
        }
        self.step_focus(delta > 0);
    }

    /// Something in `field` changed: revalidate, and bring the footer's
    /// suggestion back when the field was emptied.
    fn edited(&mut self, field: Field) {
        self.fixes.clear();
        if field == Field::Footer && self.form.commit.footer.trim().is_empty() {
            self.form.footer_seed = None;
            self.seed_footer();
            return;
        }
        self.revalidate();
    }

    /// The type the branch implies, as long as the user has not chosen one.
    fn seed_type(&mut self) {
        if self.form.type_touched {
            return;
        }
        let Some(kind) = prefill::context(self.branch()).kind else {
            return;
        };
        if !self.config.type_names().iter().any(|name| name == kind) {
            return;
        }
        self.form.commit.kind = kind.to_string();
    }

    /// The footer the branch implies: its ticket as the reference and, unless
    /// switched off, the co-author line.
    fn suggested_footer(&self) -> Option<String> {
        let co_author = self
            .config
            .co_author
            .then(|| self.co_author_name())
            .flatten();
        let lines =
            prefill::footer_lines(self.branch(), &self.config.reference, co_author.as_deref());
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Who the co-author line names: the configured text, else the handle.
    fn co_author_name(&self) -> Option<String> {
        self.config
            .co_author_name
            .clone()
            .or_else(|| self.config.prefix.clone())
            .filter(|name| !name.trim().is_empty())
    }

    /// Seeds the footer from the branch while it is empty or still holds the
    /// earlier suggestion; typed text is never overwritten.
    fn seed_footer(&mut self) {
        let untouched = self.form.commit.footer.trim().is_empty()
            || self.form.footer_seed.as_deref() == Some(self.form.commit.footer.as_str());
        if !untouched {
            return;
        }
        match self.suggested_footer() {
            Some(footer) => {
                self.form.set(Field::Footer, footer.clone());
                self.form.footer_seed = Some(footer);
            }
            None => {
                if self.form.footer_seed.is_some() {
                    self.form.set(Field::Footer, String::new());
                    self.form.footer_seed = None;
                }
            }
        }
        self.revalidate();
    }

    /// The branch the repository is on, or an empty string without one.
    fn branch(&self) -> &str {
        self.repo
            .as_ref()
            .map(|repo| repo.branch.as_str())
            .unwrap_or_default()
    }

    /// Recomputes the issues the checks pane shows.
    fn revalidate(&mut self) {
        self.issues = validate::validate_with(&self.form.commit, &self.rules);
    }

    /// The stops the focus can reach in the current section.
    fn stops(&self) -> &'static [Focus] {
        match self.section {
            Section::Commit => &COMMIT_STOPS,
            Section::Branches | Section::History => &SIDEBAR_ONLY,
        }
    }

    /// Moves the focus to the next (or previous) stop, wrapping around.
    pub(crate) fn step_focus(&mut self, forward: bool) {
        let stops = self.stops();
        let position = stops
            .iter()
            .position(|stop| *stop == self.focus)
            .unwrap_or(0);
        let len = stops.len();
        let next = if forward {
            (position + 1) % len
        } else {
            (position + len - 1) % len
        };
        self.focus = stops[next];
        if let Focus::Field(field) = self.focus {
            self.form.focus(field);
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

#[cfg(test)]
mod tests;

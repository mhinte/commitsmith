//! The key grammar of the terminal app: the composer, the lists and the
//! drawing layer's state. The terminal-free half lives in
//! `commitsmith_core::application`.

use std::collections::{HashMap, VecDeque};

use crate::application::form::Form;
use crate::application::history::{self, HistoryView, LogMark};
use crate::application::input;
use crate::application::overlay::Overlay;
use crate::application::repo;
use crate::application::window::{self, Viewport};
use crate::application::workspace::{BranchList, DiffPane, Staging};
use crate::application::{Effect, Field};
use crate::domain::branch;
use crate::domain::commit;
use crate::domain::history::PastCommit;
use crate::domain::prefill;
use crate::domain::release;
use crate::domain::repair;
use crate::domain::slug::BranchSlug;
use crate::domain::ticket::TicketId;
use crate::domain::validate::{self, Issue, Rules, Severity};
use crate::domain::workspace::{BranchOverview, ChangedFile, FileState};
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
    Field(Field),
    Reuse,
    Branches,
    Files,
    Diff,
    Log,
    Details,
    Release,
}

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

/// What the composer hands back to the CLI when it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Print the message (the default mode, like V1 without `--commit`).
    Write(String),
    /// Hand the message to `git commit -m`.
    Commit(String),
}

/// The stops of the `commit` section in reading order; the preview and the
/// checks are display only and have no stop. The sidebar is not one of them
/// either: `Esc` goes back out and `Enter` opens the section.
const COMMIT_STOPS: [Focus; 7] = [
    Focus::Field(Field::Type),
    Focus::Field(Field::Scope),
    Focus::Field(Field::Subject),
    Focus::Field(Field::Body),
    Focus::Field(Field::Footer),
    Focus::Field(Field::Breaking),
    Focus::Reuse,
];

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
    history_view: HistoryView,
    /// The verdict per commit id, judged once in `set_history`.
    marks: HashMap<String, LogMark>,
    /// The formatted log rows, built once in `set_history` so drawing neither
    /// lints nor allocates.
    log_rows: Vec<String>,
    overlay: Option<Overlay>,
    outcome: Option<Outcome>,
    branch_list: BranchList,
    staging: Staging,
    diff: Option<DiffPane>,
    new_branch: Option<NewBranch>,
    message: Option<String>,
    effects: VecDeque<Effect>,
    viewport: Viewport,
    overlay_offset: usize,
    should_quit: bool,
}

impl App {
    pub fn new(config: Config, repo: Option<repo::RepoInfo>, commit_mode: bool) -> Self {
        let kind = config
            .types()
            .first()
            .map(|kind| kind.name.clone())
            .unwrap_or_default();
        let rules = config.rules();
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
            history_view: HistoryView::default(),
            marks: HashMap::new(),
            log_rows: Vec::new(),
            overlay: None,
            outcome: None,
            branch_list: BranchList::default(),
            staging: Staging::default(),
            diff: None,
            new_branch: None,
            message: None,
            effects: VecDeque::new(),
            viewport: Viewport::default(),
            overlay_offset: 0,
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
            "Ctrl+C: commit"
        } else {
            "Ctrl+C: write"
        }
    }

    /// The finishing key with its label, as the hints name it.
    fn finish_hint(&self) -> (&'static str, &'static str) {
        if self.commit_mode {
            ("Ctrl+C", "commit")
        } else {
            ("Ctrl+C", "write")
        }
    }

    /// The keys the footer names for the current focus, most important first.
    pub fn key_hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.overlay.is_some() {
            return vec![("↑↓", "select"), ("Enter", "take"), ("Esc", "close")];
        }
        if self.new_branch.is_some() {
            return vec![("Tab", "line"), ("Enter", "create"), ("Esc", "cancel")];
        }
        let finish = self.finish_hint();
        match self.focus {
            Focus::Sidebar if self.section != Section::Commit => {
                vec![("↑↓", "section"), ("Enter", "open"), ("Esc", "quit")]
            }
            Focus::Sidebar => vec![
                ("↑↓", "section"),
                ("Enter", "open"),
                finish,
                ("Esc", "quit"),
            ],
            Focus::Field(field) => match field {
                Field::Type => vec![
                    ("Tab", "next"),
                    ("←→", "type"),
                    ("Enter", "pick"),
                    finish,
                    ("Esc", "back"),
                ],
                Field::Scope if !self.config.scopes.is_empty() => {
                    vec![("Tab", "next"), ("Enter", "pick"), finish, ("Esc", "back")]
                }
                Field::Subject | Field::Scope => {
                    vec![("Tab", "next"), ("Enter", "next"), finish, ("Esc", "back")]
                }
                _ => vec![
                    ("Tab", "next"),
                    ("Enter", "new line"),
                    finish,
                    ("Esc", "back"),
                ],
            },
            Focus::Reuse => vec![("Enter", "pick"), ("Tab", "next"), finish, ("Esc", "back")],
            Focus::Branches => vec![
                ("↑↓", "pick"),
                ("Enter", "checkout"),
                ("n", "new"),
                ("Esc", "back"),
            ],
            Focus::Files => vec![
                ("↑↓", "pick"),
                ("Enter", "diff"),
                ("space", "stage/unstage"),
                ("Esc", "back"),
            ],
            Focus::Diff => vec![("↑↓", "scroll"), ("Esc", "close")],
            Focus::Log => vec![
                ("↑↓", "pick"),
                ("b", "basis"),
                ("e", "export"),
                ("Esc", "back"),
            ],
            Focus::Release => vec![("↑↓", "scroll"), ("Esc", "back")],
            Focus::Details => vec![("↑↓", "scroll"), ("Esc", "back")],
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

    /// The commits read before the app was built; the lint marks and the
    /// formatted rows for all of them are computed here once, so drawing never
    /// lints and never allocates.
    pub fn set_history(&mut self, commits: Vec<PastCommit>) {
        self.marks = commits
            .iter()
            .map(|commit| (commit.id.clone(), history::judge(commit, &self.rules)))
            .collect();
        self.log_rows = commits
            .iter()
            .map(|commit| {
                let severity = if commit.merge {
                    Severity::Info
                } else {
                    self.marks
                        .get(&commit.id)
                        .map_or(Severity::Info, |mark| mark.severity)
                };
                log_row(commit, severity)
            })
            .collect();
        self.history = commits;
        let last = self.history.len().saturating_sub(1);
        self.history_view.selected = self.history_view.selected.min(last);
        self.settle_lists();
    }

    /// The log's selection, the basis and the plan.
    pub fn history_view(&self) -> &HistoryView {
        &self.history_view
    }

    /// The release plan, once built.
    pub fn plan(&self) -> Option<&release::ReleasePlan> {
        self.history_view.plan.as_ref()
    }

    /// Stores a fresh plan; a `note` puts the headline into the footer.
    pub fn set_plan(
        &mut self,
        plan: release::ReleasePlan,
        resolved: Option<history::Basis>,
        note: bool,
    ) {
        if let Some(basis) = resolved {
            if self.history_view.basis == history::Basis::Auto {
                self.history_view.basis = basis;
            }
        }
        if note {
            self.message = Some(plan.headline());
        }
        self.history_view.plan = Some(plan);
        self.history_view.scroll = 0;
    }

    /// The heights the panes showed at the last draw.
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// The first row the overlay shows.
    pub fn overlay_offset(&self) -> usize {
        self.overlay_offset
    }

    /// The ui writes the pane heights here when it draws, so the scroll keys
    /// clamp against the window that is really on screen.
    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    /// The branch this one was forked from: `release_base_branch` from the
    /// config when set, else `main`, `master` or their remote counterparts —
    /// the first that the branch list knows.
    pub fn base_branch(&self) -> Option<String> {
        if let Some(configured) = self.config.release_base_branch.clone() {
            return Some(configured);
        }
        ["main", "master", "origin/main", "origin/master"]
            .into_iter()
            .find(|candidate| {
                self.branch_list
                    .branches
                    .iter()
                    .any(|branch| branch.name == *candidate)
            })
            .map(str::to_string)
    }

    /// Brings every list window along to its selection.
    fn settle_lists(&mut self) {
        self.branch_list.settle(self.viewport.branches);
        self.staging.settle(self.viewport.files);
        self.history_view
            .settle_log(self.history.len(), self.viewport.log);
    }

    /// The plan request for the current basis and config; `note` shows the
    /// headline in the footer.
    fn plan_effect(&self, note: bool) -> Effect {
        Effect::Plan {
            basis: self.history_view.basis,
            base: self.base_branch(),
            tag_prefix: self.config.release_tag_prefix.clone(),
            note,
        }
    }

    /// How a past commit is marked: its cached verdict, a merge is never red.
    pub fn log_mark(&self, commit: &PastCommit) -> Severity {
        if commit.merge {
            return Severity::Info;
        }
        self.marks
            .get(&commit.id)
            .map(|mark| mark.severity)
            .unwrap_or_else(|| history::severity_of(&self.log_issues(commit)))
    }

    /// The findings for a past commit, so the details pane can say what broke.
    pub fn log_issues(&self, commit: &PastCommit) -> Vec<Issue> {
        if commit.merge {
            return Vec::new();
        }
        self.marks
            .get(&commit.id)
            .map(|mark| mark.issues.clone())
            .unwrap_or_else(|| validate::lint_with(&history::lint_text(commit), &self.rules))
    }

    /// The formatted log rows, built once in `set_history`: mark, short id,
    /// type with scope, summary.
    pub fn log_rows(&self) -> &[String] {
        &self.log_rows
    }

    /// What the details pane shows for the selected commit.
    pub fn detail_lines(&self) -> Vec<String> {
        let Some(commit) = self.history_view.selected_commit(&self.history) else {
            return Vec::new();
        };
        let mut lines = vec![commit.header(), String::new()];
        if !commit.body.trim().is_empty() {
            let total = commit.body.lines().count();
            for line in commit.body.lines().take(12) {
                lines.push(line.to_string());
            }
            if total > 12 {
                lines.push(format!("… {} more lines", total - 12));
            }
            lines.push(String::new());
        }
        lines.push(format!("{} · {}", commit.author, commit.date));
        let findings: Vec<Issue> = self
            .log_issues(commit)
            .into_iter()
            .filter(|issue| issue.severity != Severity::Info)
            .collect();
        if findings.is_empty() {
            lines.push("✓ would pass the hook today".to_string());
        } else {
            for issue in findings.iter().take(6) {
                let mark = match issue.severity {
                    Severity::Error => '✗',
                    Severity::Warning => '▲',
                    Severity::Info => '·',
                };
                lines.push(format!("{mark} {}: {}", issue.field, issue.message));
            }
        }
        if !commit.files.is_empty() {
            lines.push(String::new());
            for file in commit.files.iter().take(8) {
                lines.push(file.clone());
            }
        }
        lines
    }

    /// The release pane: the headline, then the rendered section.
    pub fn release_lines(&self) -> Vec<String> {
        let Some(plan) = &self.history_view.plan else {
            return Vec::new();
        };
        let mut lines = vec![plan.headline(), String::new()];
        if plan.commits.is_empty() {
            lines.push("nothing new in this window".to_string());
            return lines;
        }
        lines.extend(
            release::render_section(plan, None)
                .lines()
                .map(str::to_string),
        );
        lines
    }

    /// The branches the list shows.
    pub fn branches(&self) -> &BranchList {
        &self.branch_list
    }

    /// The changed files the files list shows.
    pub fn staging(&self) -> &Staging {
        &self.staging
    }

    /// The open diff, when one is.
    pub fn diff(&self) -> Option<&DiffPane> {
        self.diff.as_ref()
    }

    /// The last message for the footer.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The open new-branch input, when one is.
    pub fn new_branch(&self) -> Option<&NewBranch> {
        self.new_branch.as_ref()
    }

    /// The next thing to ask git for, if anything is waiting.
    pub fn take_effect(&mut self) -> Option<Effect> {
        self.effects.pop_front()
    }

    /// Fresh branches from `git for-each-ref`; keeps the selection by name.
    pub fn set_branches(&mut self, overview: BranchOverview) {
        self.branch_list.set(overview);
        self.settle_lists();
    }

    /// Fresh changes from `git status`; keeps the selection by path and closes
    /// the diff when its file is gone.
    pub fn set_files(&mut self, files: Vec<ChangedFile>) {
        self.staging.set(files);
        self.settle_lists();
        let gone = self
            .diff
            .as_ref()
            .is_some_and(|diff| !self.staging.files.iter().any(|file| file.path == diff.path));
        if gone {
            self.close_diff();
        }
    }

    /// A loaded diff opens the pane and takes the focus. When a pane is already
    /// open under a moved selection, the content changes and the focus stays
    /// in the files list — the diff is being reloaded, not opened.
    pub fn set_diff(&mut self, path: &str, staged: bool, text: &str) {
        let keep_focus = self.diff.is_some() && self.focus == Focus::Files;
        self.diff = Some(DiffPane::new(path, staged, text));
        if !keep_focus {
            self.focus = Focus::Diff;
        }
    }

    /// Closes the diff pane; the focus falls back to the files list.
    pub fn close_diff(&mut self) {
        if self.focus == Focus::Diff {
            self.focus = Focus::Files;
        }
        self.diff = None;
    }

    /// A message for the footer; the next key press clears it.
    pub fn set_message(&mut self, text: impl Into<String>) {
        self.message = Some(text.into());
    }

    /// The branch changed (checkout, create): type and footer follow the branch
    /// again as far as the user has not touched them.
    pub fn set_branch(&mut self, branch: String) {
        if let Some(repo) = self.repo.as_mut() {
            repo.branch = branch;
        }
        self.seed_type();
        self.seed_footer();
    }

    /// Rows of the branch list: head marker, name, and how far a local branch
    /// with an upstream is from it (`✓`, `↑n`, `↓n`). A branch without an
    /// upstream shows no label — the `–` confused more than it told.
    pub fn branch_rows(&self) -> Vec<String> {
        self.branch_list
            .branches
            .iter()
            .map(|branch| {
                let head = if branch.is_head { "● " } else { "  " };
                let sync = if branch.is_remote || branch.upstream.is_none() {
                    String::new()
                } else {
                    match branch::sync_label(self.branch_list.sync_of(&branch.name)) {
                        Some(label) => format!(" {label}"),
                        None => String::new(),
                    }
                };
                format!("{head}{}{sync}", branch.name)
            })
            .collect()
    }

    /// How a branch row is coloured: the HEAD branch stands out, remotes look
    /// different from locals.
    pub fn branch_states(&self) -> Vec<BranchState> {
        self.branch_list
            .branches
            .iter()
            .map(|branch| match (branch.is_head, branch.is_remote) {
                (true, _) => BranchState::Head,
                (false, true) => BranchState::Remote,
                (false, false) => BranchState::Local,
            })
            .collect()
    }

    /// Rows of the files list: the two state letters and the path.
    pub fn file_rows(&self) -> Vec<String> {
        self.staging
            .files
            .iter()
            .map(|file| {
                let codes = if file.worktree == Some(FileState::Untracked) {
                    "??".to_string()
                } else {
                    format!(
                        "{}{}",
                        file.index.map(FileState::code).unwrap_or(' '),
                        file.worktree.map(FileState::code).unwrap_or(' ')
                    )
                };
                format!("{codes} {}", file.label())
            })
            .collect()
    }

    /// How a files row is coloured: the index holds the change, or only the
    /// worktree does.
    pub fn file_states(&self) -> Vec<StagedState> {
        self.staging
            .files
            .iter()
            .map(|file| match (file.is_staged(), file.is_unstaged()) {
                (true, true) => StagedState::Partial,
                (true, false) => StagedState::Staged,
                _ => StagedState::Unstaged,
            })
            .collect()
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

    /// One key press. Modifiers are only consulted for `Ctrl+C`, which creates
    /// the message; every other chord stays out of the text.
    pub fn handle_key(&mut self, key: input::Key) {
        self.message = None;
        if self.overlay.is_some() {
            self.handle_overlay_key(key);
            return;
        }
        if self.new_branch.is_some() {
            self.handle_new_branch_key(key);
            return;
        }
        self.focus_visible();
        if key.code == input::Code::Char('c')
            && key.modifiers.contains(input::Modifiers::CONTROL)
            && self.section == Section::Commit
        {
            self.finish();
            return;
        }
        if matches!(key.code, input::Code::Tab | input::Code::BackTab) {
            // The sidebar only opens with Enter; Tab stays where it is.
            if self.focus != Focus::Sidebar {
                self.step_focus(key.code == input::Code::Tab);
            }
            return;
        }
        match self.focus {
            Focus::Sidebar => self.handle_sidebar_key(key),
            Focus::Field(field) => self.handle_field_key(field, key),
            Focus::Reuse => match key.code {
                input::Code::Enter => self.open_reuse(),
                input::Code::Up => self.step_focus_clamped(-1),
                input::Code::Down => self.step_focus_clamped(1),
                input::Code::Esc => self.focus = Focus::Sidebar,
                _ => {}
            },
            Focus::Branches => self.handle_branches_key(key),
            Focus::Files => self.handle_files_key(key),
            Focus::Diff => self.handle_diff_key(key),
            Focus::Log => self.handle_log_key(key),
            Focus::Details => self.handle_details_key(key),
            Focus::Release => self.handle_release_key(key),
        }
    }

    /// The keys of the log: pick, switch the basis, export, back.
    fn handle_log_key(&mut self, key: input::Key) {
        let last = self.history.len().saturating_sub(1) as isize;
        let current = self.history_view.selected as isize;
        match key.code {
            input::Code::Esc => self.focus = Focus::Sidebar,
            input::Code::Up => self.select_log(current - 1),
            input::Code::Down => self.select_log(current + 1),
            input::Code::PageUp => self.select_log(current - 10),
            input::Code::PageDown => self.select_log(current + 10),
            input::Code::Home => self.select_log(0),
            input::Code::End => self.select_log(last),
            input::Code::Char('b') => {
                self.history_view.basis = self.history_view.basis.next();
                self.history_view.scroll = 0;
                let effect = self.plan_effect(true);
                self.effects.push_back(effect);
            }
            input::Code::Char('e') => self.export_release(),
            _ => {}
        }
    }

    /// Moves the log selection (clamped), brings the window along and puts the
    /// details back to the top for the new commit.
    fn select_log(&mut self, index: isize) {
        let next = clamp_index(index, self.history.len());
        if next != self.history_view.selected {
            self.history_view.selected = next;
            self.history_view.details = 0;
        }
        self.history_view
            .settle_log(self.history.len(), self.viewport.log);
    }

    /// `e`: the release section goes into a file named after its window; an
    /// empty plan has nothing to write and says so.
    fn export_release(&mut self) {
        let Some(plan) = &self.history_view.plan else {
            self.message = Some("nothing to export yet".to_string());
            return;
        };
        if plan.commits.is_empty() {
            self.message = Some("nothing to export · nothing new in this window".to_string());
            return;
        }
        let window = self
            .history_view
            .basis
            .window(self.base_branch().as_deref(), plan.last_tag.as_deref());
        self.effects.push_back(Effect::Export {
            name: release::note_name(&window),
        });
    }

    /// The keys of the release pane: scroll and leave.
    fn handle_release_key(&mut self, key: input::Key) {
        let delta = match key.code {
            input::Code::Esc => {
                self.focus = Focus::Log;
                None
            }
            input::Code::Up => Some(-1),
            input::Code::Down => Some(1),
            input::Code::PageUp => Some(-10),
            input::Code::PageDown => Some(10),
            input::Code::Home => Some(isize::MIN / 2),
            input::Code::End => Some(isize::MAX / 2),
            _ => None,
        };
        if let Some(delta) = delta {
            self.scroll_release(delta);
        }
    }

    fn scroll_release(&mut self, delta: isize) {
        let total = self.release_lines().len();
        self.history_view.scroll = window::step(
            self.history_view.scroll,
            delta,
            total,
            self.viewport.release,
        );
    }

    /// The keys of the details pane: the same scrolling as the release pane;
    /// `Esc` goes back to the log, not out of the section.
    fn handle_details_key(&mut self, key: input::Key) {
        match key.code {
            input::Code::Esc => self.focus = Focus::Log,
            input::Code::Up => self.scroll_details(-1),
            input::Code::Down => self.scroll_details(1),
            input::Code::PageUp => self.scroll_details(-10),
            input::Code::PageDown => self.scroll_details(10),
            input::Code::Home => self.scroll_details(isize::MIN / 2),
            input::Code::End => self.scroll_details(isize::MAX / 2),
            _ => {}
        }
    }

    fn scroll_details(&mut self, delta: isize) {
        let total = self.detail_lines().len();
        self.history_view.details = window::step(
            self.history_view.details,
            delta,
            total,
            self.viewport.details,
        );
    }

    /// The keys of the branch list: pick, check out, new, back.
    fn handle_branches_key(&mut self, key: input::Key) {
        let last = self.branch_list.branches.len().saturating_sub(1) as isize;
        let current = self.branch_list.selected as isize;
        match key.code {
            input::Code::Esc => self.focus = Focus::Sidebar,
            input::Code::Up => {
                self.branch_list.selected =
                    clamp_index(current - 1, self.branch_list.branches.len())
            }
            input::Code::Down => {
                self.branch_list.selected =
                    clamp_index(current + 1, self.branch_list.branches.len())
            }
            input::Code::PageUp => {
                self.branch_list.selected =
                    clamp_index(current - 10, self.branch_list.branches.len())
            }
            input::Code::PageDown => {
                self.branch_list.selected =
                    clamp_index(current + 10, self.branch_list.branches.len())
            }
            input::Code::Home => self.branch_list.selected = 0,
            input::Code::End => {
                self.branch_list.selected = clamp_index(last, self.branch_list.branches.len())
            }
            input::Code::Enter => self.checkout_selected(),
            input::Code::Char('n') => self.open_new_branch(),
            _ => {}
        }
        self.branch_list.settle(self.viewport.branches);
    }

    /// Enter on a branch row checks it out; the head row does nothing (remote
    /// rows go out by their short name, git creates the tracking branch).
    fn checkout_selected(&mut self) {
        let Some(branch) = self.branch_list.selected() else {
            return;
        };
        if branch.is_head {
            return;
        }
        let name = branch.checkout_name();
        self.effects.push_back(Effect::Checkout(name));
    }

    /// The keys of the files list: pick, diff, stage/unstage, back.
    fn handle_files_key(&mut self, key: input::Key) {
        let last = self.staging.files.len().saturating_sub(1) as isize;
        let current = self.staging.selected as isize;
        let before = self.staging.selected;
        match key.code {
            input::Code::Esc => self.focus = Focus::Sidebar,
            input::Code::Up => {
                self.staging.selected = clamp_index(current - 1, self.staging.files.len())
            }
            input::Code::Down => {
                self.staging.selected = clamp_index(current + 1, self.staging.files.len())
            }
            input::Code::PageUp => {
                self.staging.selected = clamp_index(current - 10, self.staging.files.len())
            }
            input::Code::PageDown => {
                self.staging.selected = clamp_index(current + 10, self.staging.files.len())
            }
            input::Code::Home => self.staging.selected = 0,
            input::Code::End => self.staging.selected = clamp_index(last, self.staging.files.len()),
            input::Code::Enter | input::Code::Char('v') => self.open_diff(),
            input::Code::Char(' ') => self.toggle_stage(),
            _ => {}
        }
        self.staging.settle(self.viewport.files);
        if self.staging.selected != before && self.diff.is_some() {
            self.reload_diff();
        }
    }

    /// Keeps an open diff in step with the selection: the new row is loaded
    /// into the pane, a row without a change closes it.
    fn reload_diff(&mut self) {
        let Some(file) = self.staging.selected() else {
            self.close_diff();
            return;
        };
        if !file.is_staged() && !file.is_unstaged() {
            self.close_diff();
            return;
        }
        self.effects.push_back(Effect::LoadDiff {
            path: file.path.clone(),
            staged: file.is_staged(),
        });
    }

    /// Space: stage what is still in the worktree, otherwise take the staged
    /// change back out of the index.
    fn toggle_stage(&mut self) {
        let Some(file) = self.staging.selected() else {
            return;
        };
        if file.is_unstaged() {
            self.effects.push_back(Effect::Stage(paths_of(file)));
        } else if file.is_staged() {
            self.effects.push_back(Effect::Unstage(paths_of(file)));
        }
    }

    /// Asks for the diff of the selected file; a staged change is preferred when
    /// the file has both.
    fn open_diff(&mut self) {
        let Some(file) = self.staging.selected() else {
            return;
        };
        if !file.is_staged() && !file.is_unstaged() {
            return;
        }
        self.effects.push_back(Effect::LoadDiff {
            path: file.path.clone(),
            staged: file.is_staged(),
        });
    }

    /// The keys of the diff pane: scroll and leave; `v` leaves like `Esc`.
    fn handle_diff_key(&mut self, key: input::Key) {
        match key.code {
            input::Code::Esc | input::Code::Char('v') => self.close_diff(),
            input::Code::Up => self.scroll_diff(-1),
            input::Code::Down => self.scroll_diff(1),
            input::Code::PageUp => self.scroll_diff(-10),
            input::Code::PageDown => self.scroll_diff(10),
            input::Code::Home => self.scroll_diff(isize::MIN / 2),
            input::Code::End => self.scroll_diff(isize::MAX / 2),
            _ => {}
        }
    }

    fn scroll_diff(&mut self, delta: isize) {
        let height = self.viewport.diff;
        if let Some(diff) = self.diff.as_mut() {
            diff.offset = window::step(diff.offset, delta, diff.lines.len(), height);
        }
    }

    /// `n`: start a new branch: a conventional type, a description.
    fn open_new_branch(&mut self) {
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
    fn handle_new_branch_key(&mut self, key: input::Key) {
        let Some(mut field) = self.new_branch.take() else {
            return;
        };
        let kinds = branch::BranchKind::ALL.len();
        match key.code {
            input::Code::Esc => return,
            input::Code::Tab => field.focus = field.focus.next(),
            input::Code::BackTab => field.focus = field.focus.prev(),
            input::Code::Enter => match field.name(&self.config.ticket_prefix) {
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

    /// The sidebar: arrows change the section, Enter walks into it, Esc quits.
    fn handle_sidebar_key(&mut self, key: input::Key) {
        match key.code {
            input::Code::Up => self.step_section(-1),
            input::Code::Down => self.step_section(1),
            input::Code::Enter => match self.section {
                Section::Commit => self.focus = Focus::Field(Field::Type),
                Section::Branches => self.focus = Focus::Branches,
                Section::History => self.focus = Focus::Log,
            },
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

    /// `Ctrl+C` finishes: repair what is unambiguous, refuse while an error is
    /// left, otherwise hand the message back to the CLI.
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
        self.overlay_offset = 0;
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
        self.overlay_offset = 0;
        self.overlay = Some(Overlay::Scope { items, selected });
    }

    /// The reuse list; an empty history says so in the footer instead of
    /// leaving the key without any answer.
    fn open_reuse(&mut self) {
        if self.history.is_empty() {
            self.message = Some(if self.repo.is_none() {
                "no git repository to reuse commits from".to_string()
            } else {
                "no earlier commits to reuse".to_string()
            });
            return;
        }
        self.overlay_offset = 0;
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
            input::Code::PageUp => self.step_overlay(-10),
            input::Code::PageDown => self.step_overlay(10),
            input::Code::Home => self.step_overlay(isize::MIN / 2),
            input::Code::End => self.step_overlay(isize::MAX / 2),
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
        let (len, selected) = match &self.overlay {
            Some(overlay) => (overlay.len(), overlay.selected()),
            None => (0, 0),
        };
        self.overlay_offset = window::follow(self.overlay_offset, selected, self.viewport.overlay)
            .min(window::max_offset(len, self.viewport.overlay));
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
                    self.seed_type();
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
    /// The arrows stop at the ends of the section — `Tab` is the one that wraps.
    fn up_down(&mut self, field: Field, delta: isize) {
        if self.form.line_move(field, delta) {
            return;
        }
        if delta < 0 && field == Field::Type {
            return;
        }
        self.step_focus_clamped(delta);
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
    /// An empty or unknown type (after `reuse` of a plain commit, or a profile
    /// that does not know the branch's kind) falls back to the first item.
    fn seed_type(&mut self) {
        let names = self.config.type_names();
        let current = self.form.commit.kind.clone();
        if !names.contains(&current) {
            if let Some(first) = names.first() {
                self.form.commit.kind.clone_from(first);
            }
        }
        if self.form.type_touched {
            return;
        }
        let Some(kind) = prefill::context(self.branch()).kind else {
            return;
        };
        if !names.iter().any(|name| name == kind) {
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

    /// The stops the focus can reach in the current section; the sidebar is
    /// where `Esc` returns to and `Enter` enters from, not a stop of its own.
    /// Panes the last frame hid for being too small are skipped.
    fn stops(&self) -> Vec<Focus> {
        match self.section {
            Section::Commit => COMMIT_STOPS.to_vec(),
            Section::Branches => {
                let mut stops = vec![Focus::Branches];
                if !self.viewport.files_hidden {
                    stops.push(Focus::Files);
                    if self.diff.is_some() && !self.viewport.diff_hidden {
                        stops.push(Focus::Diff);
                    }
                }
                stops
            }
            Section::History => {
                let mut stops = vec![Focus::Log];
                if !self.viewport.history_split_hidden {
                    stops.push(Focus::Details);
                    stops.push(Focus::Release);
                }
                stops
            }
        }
    }

    /// When a resize hid the pane the focus was in, the focus moves to the first
    /// pane of the section that is still drawn.
    fn focus_visible(&mut self) {
        let hidden = match self.focus {
            Focus::Files => self.viewport.files_hidden,
            Focus::Diff => {
                self.viewport.files_hidden
                    || self.viewport.diff_hidden
                    || self.diff.is_none()
                    || self.diff.as_ref().is_some_and(|diff| diff.lines.is_empty())
            }
            Focus::Details | Focus::Release => self.viewport.history_split_hidden,
            _ => false,
        };
        if hidden {
            self.focus = self.stops().first().copied().unwrap_or(Focus::Sidebar);
            if let Focus::Field(field) = self.focus {
                self.form.focus(field);
            }
        }
    }

    /// Moves the focus to the next (or previous) stop, wrapping around: `Tab`
    /// inside a section. On the sidebar nothing moves — `Enter` opens it.
    pub(crate) fn step_focus(&mut self, forward: bool) {
        if self.focus == Focus::Sidebar {
            return;
        }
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

    /// Moves the focus by `delta` stops without wrapping: the arrows stop at
    /// the first and the last station of the section.
    fn step_focus_clamped(&mut self, delta: isize) {
        let stops = self.stops();
        let position = stops
            .iter()
            .position(|stop| *stop == self.focus)
            .unwrap_or(0);
        let next = (position as isize + delta).clamp(0, stops.len() as isize - 1) as usize;
        self.focus = stops[next];
        if let Focus::Field(field) = self.focus {
            self.form.focus(field);
        }
    }

    /// Moves the section by `delta`, stopping at the ends of the sidebar. A
    /// change closes the diff, and entering `branches` asks for fresh lists.
    fn step_section(&mut self, delta: isize) {
        let position = self.section.index();
        let last = Section::ALL.len() - 1;
        let next = position.saturating_add_signed(delta).min(last);
        let changed = Section::ALL[next] != self.section;
        self.section = Section::ALL[next];
        if changed {
            self.close_diff();
            match self.section {
                Section::Branches => self.effects.push_back(Effect::Refresh),
                Section::History => {
                    self.history_view.scroll = 0;
                    let effect = self.plan_effect(false);
                    self.effects.push_back(effect);
                }
                Section::Commit => {}
            }
        }
    }
}

/// Text editing for one of the popup's inputs: insert at the cursor, delete,
/// move; chords never type.
fn edit_text(text: &mut String, cursor: &mut usize, key: &input::Key) {
    let len = text.chars().count();
    *cursor = (*cursor).min(len);
    match key.code {
        input::Code::Backspace => {
            if *cursor > 0 {
                let mut chars: Vec<char> = text.chars().collect();
                chars.remove(*cursor - 1);
                *text = chars.into_iter().collect();
                *cursor -= 1;
            }
        }
        input::Code::Delete => {
            let mut chars: Vec<char> = text.chars().collect();
            if *cursor < chars.len() {
                chars.remove(*cursor);
                *text = chars.into_iter().collect();
            }
        }
        input::Code::Left => *cursor = cursor.saturating_sub(1),
        input::Code::Right => *cursor = (*cursor + 1).min(len),
        input::Code::Home => *cursor = 0,
        input::Code::End => *cursor = len,
        input::Code::Char(c) if App::is_text_key(*key, c) => {
            let mut chars: Vec<char> = text.chars().collect();
            chars.insert(*cursor, c);
            *text = chars.into_iter().collect();
            *cursor += 1;
        }
        _ => {}
    }
}

/// How a files row is coloured: fully staged, staged and still changed in the
/// worktree, or only in the worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedState {
    Staged,
    Partial,
    Unstaged,
}

/// How a branch row is coloured: the checked-out branch, a remote-tracking
/// branch, or a plain local one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchState {
    Head,
    Remote,
    Local,
}

/// Both sides of a move, the path otherwise, as owned strings for an effect.
fn paths_of(file: &ChangedFile) -> Vec<String> {
    file.paths().into_iter().map(str::to_string).collect()
}

/// One formatted log row: the mark, the short id, the type (scope) padded to a
/// fixed column, the summary.
fn log_row(commit: &PastCommit, severity: Severity) -> String {
    let mark = match severity {
        Severity::Error => '✗',
        Severity::Warning => '▲',
        Severity::Info => '✓',
    };
    let kind = match (&commit.kind, &commit.scope) {
        _ if commit.merge => "merge".to_string(),
        (Some(kind), Some(scope)) => format!("{kind}({scope})"),
        (Some(kind), None) => kind.clone(),
        _ => "plain".to_string(),
    };
    format!("{mark} {} {kind:<9} {}", commit.short_id, commit.summary)
}

/// A selection index moved by `delta`, clamped into `0..len`.
fn clamp_index(index: isize, len: usize) -> usize {
    let last = len.saturating_sub(1) as isize;
    index.clamp(0, last.max(0)) as usize
}

#[cfg(test)]
mod tests;

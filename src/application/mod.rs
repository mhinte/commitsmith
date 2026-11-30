//! Application layer: state, tabs and the use cases the surface triggers.
//!
//! Key events come in as `crossterm` key codes — that is input, not rendering —
//! but no widget, frame or terminal type appears here.

use crate::application::input::{Code as KeyCode, Key as KeyEvent, Modifiers as KeyModifiers};

pub mod branch_wizard;
pub mod branches;
pub mod branches_view;
pub mod composer;
pub mod form;
pub mod history_view;
pub mod input;
pub mod keys;
pub mod log;
pub mod navigation;
pub mod picker;
pub mod release_cmds;
pub mod release_view;
mod repo;
pub mod staging;
mod sync;
pub mod tabs;
#[cfg(test)]
#[cfg(test)]
pub mod test_support;

use std::collections::HashMap;

use crate::commit::Commit;

use branches_view::BranchesView;
use form::Form;
use history_view::History;
use release_view::Release;
use repo::RepoState;

/// Reads a commit's file list when the history preview needs it.
use crate::config::Config;
use crate::git::{PastCommit, ScopeInfo};
use crate::validate::{self, Issue, Rules, Severity};
use branch_wizard::BranchWizard;
use branches::BranchList;
use commitsmith::domain::ports::{ConfigStore, GitRead, GitRepository};
use log::LogState;
use staging::Staging;

/// Order of the form fields, top to bottom.
pub const FIELDS: [Field; 6] = [
    Field::Type,
    Field::Scope,
    Field::Subject,
    Field::Body,
    Field::Breaking,
    Field::Footer,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Type,
    Scope,
    Subject,
    Body,
    Breaking,
    Footer,
}

impl Field {
    /// Body, breaking and footer can be folded away; type, scope and subject
    /// carry the commit and are always on screen.
    pub fn label(self) -> &'static str {
        match self {
            Field::Type => "type",
            Field::Scope => "scope",
            Field::Subject => "subject",
            Field::Body => "body",
            Field::Breaking => "breaking",
            Field::Footer => "footer",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Field::Type => "←/→ switch · Space pick",
            Field::Scope => "Ctrl+P: config, history, branch",
            Field::Subject => "imperative, no period",
            Field::Body => "why and what, optional",
            Field::Breaking => "what breaks, optional",
            Field::Footer => "Refs: #12, optional",
        }
    }

    /// Fields that accept line breaks.
    pub fn multiline(self) -> bool {
        matches!(self, Field::Body | Field::Breaking | Field::Footer)
    }
}

/// A modal list layered over the form.
pub struct Picker {
    pub kind: PickerKind,
    /// Items as shown, e.g. `feat  ✨  a new feature`.
    pub items: Vec<String>,
    /// Raw values behind the items, e.g. `feat`.
    pub values: Vec<String>,
    pub selected: usize,
    pub filter: String,
    /// Text shown next to the list while an entry is highlighted.
    pub previews: Vec<String>,
    /// What accepting an entry does. A suggestion fills the field it was opened
    /// from; Ctrl+R replaces the whole form. Same list, two meanings — choosing
    /// a subject used to wipe the scope that was already typed.
    pub full_reuse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Type,
    Scope,
    Profile,
    /// Recent commits, reuseable as a template.
    History,
    /// Every action that does not need its own key.
    Palette,
}

impl Picker {
    pub fn filtered(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| needle.is_empty() || item.to_lowercase().contains(&needle))
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn current(&self) -> Option<&String> {
        let visible = self.filtered();
        visible
            .get(self.selected.min(visible.len().saturating_sub(1)))
            .and_then(|idx| self.values.get(*idx))
    }

    /// Preview text of the highlighted entry, if the picker has any.
    pub fn preview(&self) -> Option<&str> {
        let visible = self.filtered();
        let idx = *visible.get(self.selected.min(visible.len().saturating_sub(1)))?;
        self.previews.get(idx).map(std::string::String::as_str)
    }

    /// `1`..`9` jump straight to that entry, `0` to the last one. Only while the
    /// filter is empty, otherwise digits belong to the search term.
    fn by_digit(&self, digit: char) -> Option<usize> {
        if !self.filter.is_empty() || !digit.is_ascii_digit() {
            return None;
        }
        let visible = self.filtered();
        let index = match digit.to_digit(10)? {
            0 => visible.len().checked_sub(1)?,
            n => (n as usize).checked_sub(1)?,
        };
        visible.get(index).copied()
    }

    fn move_by(&mut self, delta: isize) {
        let len = self.filtered().len();
        if len == 0 {
            return;
        }
        let next = if delta < 0 {
            self.selected.saturating_sub(delta.unsigned_abs())
        } else {
            (self.selected + delta as usize).min(len - 1)
        };
        self.selected = next;
    }
}

fn plural(count: usize) -> &'static str {
    commitsmith::domain::text::plural_suffix(count)
}

/// Git says what happened in its own words; the footer has room for one line that
/// says what to do about it.
fn explain_sync_error(
    error: &commitsmith::domain::errors::GitError,
    pull: bool,
    branch: &str,
) -> String {
    let text = error.to_string();
    let lower = text.to_lowercase();
    if !pull
        && (lower.contains("non-fast-forward")
            || lower.contains("rejected")
            || lower.contains("fetch first"))
    {
        return format!("push rejected · {branch} is behind its upstream · pull first");
    }
    if pull
        && (lower.contains("not possible to fast-forward")
            || lower.contains("diverg")
            || lower.contains("would be overwritten")
            || lower.contains("local changes"))
    {
        return format!(
            "pull stopped · {branch} diverged or has local changes · commit, then pull --rebase"
        );
    }
    if lower.contains("no such remote") || lower.contains("does not appear to be a git repository")
    {
        return "remote not reachable · check `git remote -v`".to_string();
    }
    let first = text.lines().next().unwrap_or("").trim();
    format!("{} failed · {first}", if pull { "pull" } else { "push" })
}

/// A blocking call that waits for its own frame.
///
/// The key sets it, the loop draws the popup, the next tick runs it. Without
/// this a `git fetch` would freeze the screen with the old frame on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    Fetch,
}

/// Which pane has the keyboard on tab 2: branches, the file list, or the diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    #[default]
    Branches,
    Files,
    Diff,
}

pub struct App {
    pub config: Config,
    /// The repository: branch, summary line, sync state.
    pub repo: RepoState,
    /// The commits the tool knows about.
    pub history: History,
    /// Tab 3: the log and the release toolbox.
    pub release: Release,
    /// Tab 2: branches, panes, wizard.
    pub branches: BranchesView,
    pub rules: Rules,
    pub scopes: ScopeInfo,
    /// The commit being written and where the cursor sits.
    pub form: Form,
    pub issues: Vec<Issue>,
    pub picker: Option<Picker>,
    pub status: String,
    /// True when `status` is a passing note (a key was pressed, a plan was
    /// rebuilt) rather than an answer the user has to act on. Notes clear on the
    /// next keypress, problems stay until something replaces them — one rule for
    /// all three tabs instead of each tab deciding for itself.
    pub status_is_note: bool,
    /// Set when the user asks to hand the message to git.
    pub output: Option<String>,
    /// True when the program was started with `--commit`, so Ctrl+S really
    /// commits. The footer says which of the two happens.
    pub commit_mode: bool,
    /// Set by `S`: the caller runs the setup dialog and starts over with the
    /// new config, which is what makes the change take effect immediately.
    pub setup_request: bool,
    /// Which of the three surfaces is showing.
    pub tab: tabs::Tab,
    /// Where the toggle is written, once the caller supplied one.
    config_store: Option<Box<dyn ConfigStore>>,
    pub should_quit: bool,
    pub show_help: bool,
    /// A long call is running: the popup shows this line. Any module that
    /// blocks may set it — `fetch` is the first, `push` and `pull` the obvious
    /// next ones.
    pub busy: Option<String>,
    /// Short ids of the commits that are only local (`@{upstream}..HEAD`), read
    /// when tab 3 opens. Empty means everything here is published.
    pub local_commits: Vec<String>,
    /// The queued call to run once the popup is on screen. `None` = nothing
    /// waiting, which is the normal state.
    pub(crate) pending: Option<Pending>,
}

impl Default for App {
    fn default() -> Self {
        Self::with_config(Config::conventional(), Vec::new())
    }
}

impl App {
    pub fn with_config(config: Config, warnings: Vec<String>) -> Self {
        let rules = crate::validate::rules_from_config(&config);
        let scopes = crate::git::empty_scope_info(&config.scopes);
        let kind = config
            .types()
            .first()
            .map(|t| t.name.clone())
            .unwrap_or_default();
        let mut app = Self {
            form: Form::with_kind(kind),
            config,
            repo: RepoState::default(),
            history: History::default(),
            release: Release::default(),
            branches: BranchesView::default(),
            rules,
            scopes,
            config_store: None,
            issues: Vec::new(),
            picker: None,
            status: warnings.join(" · "),
            status_is_note: false,
            output: None,
            commit_mode: false,
            setup_request: false,
            tab: tabs::Tab::Commit,
            should_quit: false,
            show_help: false,
            busy: None,
            local_commits: Vec::new(),
            pending: None,
        };
        app.revalidate();
        app.seed_footer();
        app
    }

    /// Fill the footer with the suggestion while it is still untouched.
    ///
    /// "Untouched" means empty or exactly what an earlier suggestion wrote, so
    /// switching branches updates the reference but never overwrites typing.
    /// Say something that is only worth reading until the next keypress.
    pub fn note(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_is_note = true;
    }

    /// Say something the user has to act on: it stays until it is replaced.
    pub fn problem(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_is_note = false;
    }

    /// What the header shows about the repository on the right.
    pub fn set_repo_line(&mut self, line: String) {
        self.repo.line = line;
    }

    /// Replace the available scopes, usually after reading git history.
    pub fn set_scopes(&mut self, scopes: ScopeInfo) {
        self.scopes = scopes;
    }

    /// Replace the list of recent commits offered as templates.
    pub fn set_history(&mut self, history: Vec<PastCommit>) {
        self.history.commits = history;
        self.history.rebuild_marks(&self.rules);
    }

    /// Hand the application the repository it may act on, and fill the branch
    /// list from it. Called once at startup.
    pub fn set_git(&mut self, git: Box<dyn GitRepository>) {
        self.repo.git = Some(git);
        self.reload_branches();
        self.reload_staging();
        self.refresh_sync();
        self.refresh_plan();
    }

    /// Short state for the footer: `↑2 ↓1`, `in sync`, or `no upstream`.
    pub fn sync_label(&self) -> Option<String> {
        self.repo.git.as_ref()?;
        commitsmith::domain::branch::sync_label(self.repo.sync)
    }

    /// Record whether a repository was found. Called once at startup.
    /// Say that the repository's hooks are missing. Appended to whatever is
    /// already there: knowing that nothing checks a commit matters more than a
    /// note about the branch. Stays until something replaces it.
    pub fn set_hooks_missing(&mut self, missing: &[&str]) {
        if missing.is_empty() {
            return;
        }
        // Short on purpose: the footer cuts from the right, and a hint nobody can
        // read is the same as no hint. Which hooks are missing is the installer's
        // business, not the status bar's.
        let hint = "hooks not installed · `commitsmith hooks install`".to_string();
        self.status = match self.status.is_empty() {
            true => hint,
            false => format!("{} · {hint}", self.status),
        };
        self.status_is_note = false;
    }

    pub fn set_in_repository(&mut self, found: bool) {
        self.repo.in_repository = found;
        if !found {
            let hint = "not a git repository · `check` works here, committing needs one";
            self.status = if self.status.is_empty() {
                hint.to_string()
            } else {
                format!("{} · {hint}", self.status)
            };
        }
    }

    /// Read the file list for the highlighted history entry, once.
    fn refresh_history_preview(&mut self) {
        let Some(picker) = self.picker.as_ref() else {
            return;
        };
        if picker.kind != PickerKind::History {
            return;
        }
        let visible = picker.filtered();
        let Some(&index) = visible.get(picker.selected.min(visible.len().saturating_sub(1))) else {
            return;
        };
        let Some(id) = picker.values.get(index).cloned() else {
            return;
        };

        if !self.history.cache.contains_key(&id) {
            // The repository the tab already holds answers this; the closure is
            // only for an `App` built without one (tests, the CLI).
            let Some(git) = self.repo.git.as_deref() else {
                return;
            };
            let files = match git.commit_files(&id) {
                Ok(files) => files,
                Err(error) => {
                    self.status = error.to_string();
                    Vec::new()
                }
            };
            self.history.cache.insert(id.clone(), files);
        }
        let files = self.history.cache.get(&id).cloned().unwrap_or_default();
        let Some(commit) = self.history.commits.iter().find(|commit| commit.id == id) else {
            return;
        };
        let mut enriched = commit.clone();
        enriched.files = files;
        if let Some(picker) = self.picker.as_mut() {
            if let Some(slot) = picker.previews.get_mut(index) {
                *slot = enriched.preview();
            }
        }
    }

    /// Tell the UI whether Ctrl+S commits or only prints.
    pub fn set_commit_mode(&mut self, commit: bool) {
        self.commit_mode = commit;
    }

    pub fn revalidate(&mut self) {
        self.issues = validate::validate_with(&self.form.commit, &self.rules);
    }

    /// The emoji of a commit type, when the config wants emojis. One lookup for
    /// both places that show a type: the header on tab 1 and the branch wizard.
    pub fn kind_emoji(&self, kind: &str) -> Option<String> {
        if !self.config.emoji {
            return None;
        }
        self.config
            .types()
            .iter()
            .find(|t| t.name == kind)
            .and_then(|t| t.emoji.clone())
    }

    /// Name, emoji and description of the current type, for the header.
    pub fn type_label(&self) -> String {
        let commit = &self.form.commit;
        let found = self.config.types().iter().find(|t| t.name == commit.kind);
        match found {
            Some(t) if self.config.emoji => match &t.emoji {
                Some(emoji) => format!("{emoji} {:<9} {}", t.name, t.description),
                None => format!("  {:<9} {}", t.name, t.description),
            },
            Some(t) => format!("  {:<9} {}", t.name, t.description),
            None => format!("  {}", commit.kind),
        }
    }

    /// One-line hint shown in narrow terminals.
    pub fn field_hint(&self) -> &'static str {
        self.active_field().hint()
    }

    /// Ctrl+Space asks the field that has the keyboard what it has to offer:
    /// types in the type field, scopes in the scope field, earlier commits in
    /// the subject. Anywhere else it says so instead of opening the wrong list.
    /// `Ctrl+P`: every action that has no collision-free key of its own.
    ///
    /// It is the same list the table advertises, so a key that disappears from the
    /// footer is still reachable — with a character every terminal sends.
    pub(crate) fn open_palette(&mut self) {
        let entries = crate::application::keys::palette_entries(self.tab);
        let items: Vec<String> = entries.iter().map(|(label, _)| label.clone()).collect();
        let values: Vec<String> = entries.iter().map(|(_, key)| key.clone()).collect();
        self.open_picker(PickerKind::Palette, items, values);
    }

    /// Run the action behind a palette entry.
    fn run_palette_entry(&mut self, key: &str) {
        use crate::application::keys::Action;
        if let Some(action) = Action::from_key(key) {
            self.run_action(action);
            return;
        }
        // A letter of tab 2 or 3: the palette presses the key it advertises, so
        // a command has one implementation, not two.
        if let Some(press) = crate::application::keys::press_for(key) {
            match self.tab {
                tabs::Tab::Branches => self.branch_key(press),
                tabs::Tab::History => self.history_key(press),
                tabs::Tab::Commit => {}
            }
        }
    }

    /// Do what an action means. `false` when it does not apply here, so the key
    /// falls through to the tab's own handler instead of being swallowed.
    ///
    /// This is the one place a command is executed: the keyboard
    /// (`keys::from_event`) and the palette (`run_palette_entry`) both end here.
    pub(crate) fn run_action(&mut self, action: crate::application::keys::Action) -> bool {
        use crate::application::keys::Action;
        if !action.available(self.tab) {
            return false;
        }
        // Everything but quitting and help needs an undivided screen.
        if action != Action::Quit
            && action != Action::Help
            && (self.picker.is_some() || self.show_help)
        {
            return false;
        }
        match action {
            Action::Quit => self.should_quit = true,
            Action::Palette => self.open_palette(),
            Action::Help => self.show_help = true,
            Action::ClearField => self.clear_field(),
            Action::Finish => self.finish(),
            Action::NewCommit => self.start_new_commit(),
            Action::Amend => self.begin_amend(),
            Action::Suggest => self.open_suggestions(),
            Action::Reuse => self.open_history_picker(true),
            Action::TypePicker => self.open_type_picker(),
            Action::ProfilePicker => self.open_profile_picker(),
            Action::Setup => {
                self.setup_request = true;
                self.should_quit = true;
            }
        }
        true
    }

    fn open_suggestions(&mut self) {
        match self.active_field() {
            Field::Type => {
                self.status =
                    "type: Enter or Space opens the list, ←/→ switches without it".to_string();
            }
            Field::Scope => self.open_scope_picker(),
            Field::Subject => self.open_history_picker(false),
            Field::Body | Field::Breaking | Field::Footer => {
                self.status = format!(
                    "no suggestions for {} · Ctrl+P offers types, scopes and earlier subjects",
                    self.active_field().label()
                );
            }
        }
    }

    fn confirm_picker(&mut self) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        let Some(choice) = picker.current().cloned() else {
            self.status = "nothing selected".to_string();
            return;
        };
        // Read the mode before the picker goes away: it decides whether the
        // choice fills one field or the whole form.
        let full = picker.full_reuse;
        self.apply_picker_choice(picker.kind, choice, full);
    }

    /// The caller hands in the store that writes the user config.
    pub fn set_config_store(&mut self, store: Box<dyn ConfigStore>) {
        self.config_store = Some(store);
    }

    /// Digits switch tabs, but not while a text field is taking characters:
    /// `1` belongs in a subject like "1st try" more than it belongs to the tab bar.
    /// Move to `tab` and do what coming into view costs.
    ///
    /// One place, because three keys lead here (the digits, `Ctrl+PageUp/Dn` and
    /// `Alt+1-3`), and each of them used to carry its own copy of the reloads.
    pub(crate) fn switch_tab(&mut self, tab: tabs::Tab) {
        // A real tab change hands the keyboard back to tab 3's commit list
        // (E13-14): an Esc on the new tab must quit there instead of quietly
        // relieving a pane the user cannot see. `Alt+3` while already on tab 3
        // is not a change and keeps the focus.
        if self.tab != tab {
            self.release.release_focus = false;
        }
        self.tab = tab;
        match tab {
            tabs::Tab::History => {
                // The plan is about the current HEAD, so it is read when the tab
                // is opened, not once at startup.
                self.refresh_plan();
                // Which commits are local only: one read per visit, because a
                // push elsewhere changes the answer and the list is what a user
                // looks at before deciding whether a message can still be
                // rewritten (E13-6).
                self.local_commits = self
                    .repo
                    .git
                    .as_deref()
                    .and_then(|git| git.local_commits().ok())
                    .unwrap_or_default();
            }
            tabs::Tab::Branches => {
                // Files change outside the program; the list is read again
                // whenever it comes into view.
                self.reload_staging();
                // `refresh_sync` costs two more `git` calls; the arrows are read
                // when a branch action needs them, not for a tab that is merely
                // being looked at. Every tab opens on its main pane, never on
                // whatever was focused the last time it was looked at.
                self.branches.panel = Panel::Branches;
            }
            tabs::Tab::Commit => {}
        }
    }

    fn tab_key(&mut self, key: KeyEvent) -> bool {
        if self.show_help || self.picker.is_some() {
            return false;
        }
        // Digits are text while a field is being typed into — in the composer
        // and in the branch wizard, where a ticket number starts with one.
        let typing =
            (self.tab == tabs::Tab::Commit && self.is_editing()) || self.branches.wizard.open;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char(digit @ '1'..='3') if !ctrl && !typing => {
                if let Some(tab) = tabs::Tab::from_digit(digit) {
                    self.switch_tab(tab);
                    return true;
                }
            }
            KeyCode::PageUp if ctrl => {
                self.switch_tab(self.tab.previous());
                return true;
            }
            KeyCode::PageDown if ctrl => {
                self.switch_tab(self.tab.next());
                return true;
            }
            _ => {}
        }
        false
    }

    /// Ctrl+S. Errors keep the composer open: committing `feat:` because the
    /// subject was forgotten is a mistake the linter exists to prevent.
    fn finish(&mut self) {
        if let Some(issue) = self
            .issues
            .iter()
            .find(|issue| issue.severity == Severity::Error)
        {
            let more = self
                .issues
                .iter()
                .filter(|issue| issue.severity == Severity::Error)
                .count()
                .saturating_sub(1);
            // The field belongs in the line: the composer shows it in its own
            // column, a status line has none.
            let where_ = format!("{}: {}", issue.field, issue.message);
            self.status = if more > 0 {
                format!("not yet: {where_} · {more} more error(s) on the right")
            } else {
                format!("not yet: {where_}")
            };
            return;
        }
        if self.form.amend {
            if self.form.confirm_amend {
                self.form.confirm_amend = false;
                self.output = Some(self.form.commit.render());
                self.should_quit = true;
                self.status = "replacing the last commit".to_string();
                return;
            }
            if self.head_is_published() {
                self.form.confirm_amend = true;
                self.status = "HEAD is already pushed · Enter or y replaces it anyway, Esc cancels"
                    .to_string();
                return;
            }
        }
        self.output = Some(self.form.commit.render());
        self.should_quit = true;
        self.status = "handing the message over".to_string();
    }

    /// One Esc, one layer. Closes whatever is on top and says whether it handled
    /// the key; only when nothing is open does Esc leave the program.
    fn escape(&mut self) -> bool {
        // The release pane with the keyboard is the innermost layer on tab 3:
        // Esc hands the keyboard back to the commit list.
        if self.release.release_focus {
            self.release.release_focus = false;
            return true;
        }
        // A destructive action waiting for its second press is the next
        // layer: Esc cancels it and keeps the program.
        if self.branches.list.confirming.take().is_some() {
            self.note("cancelled");
            return true;
        }
        // A message being rewritten in place is a text line on top of tab 3.
        if self.release.reword.take().is_some() {
            self.note("reword cancelled · history untouched");
            return true;
        }
        if self.branches.wizard.open {
            self.branches.wizard.close();
            return true;
        }
        // Tab 3: the filter line first, then the filter itself.
        if self.release.log.input.is_some() {
            self.release.log.cancel_filter();
            self.note("filter line closed · / reopens it");
            return true;
        }
        if !self.release.log.filter.is_empty() {
            self.release.log.clear_filter();
            self.note("filter cleared");
            return true;
        }
        // Tab 2: the diff closes, then the pane steps back to the branches.
        if self.branches.files.show_diff {
            self.branches.files.show_diff = false;
            self.branches.panel = Panel::Files;
            return true;
        }
        if self.tab == tabs::Tab::Branches && self.branches.panel != Panel::Branches {
            self.branches.panel = Panel::Branches;
            return true;
        }
        false
    }

    /// Every key the program sees, in the order the layers sit.
    ///
    /// It read as one 134-line function with fourteen returns; each step is a
    /// question now ("does a tab key want this?"), and the answer is a bool.
    /// The order is the rule: the innermost layer gets the key first.
    pub fn handle_key(&mut self, key: KeyEvent) {
        self.clear_note_on_key();
        if self.alt_tab_key(key) {
            return;
        }
        if self.amend_question(key) {
            return;
        }
        if self.sync_key(key) {
            return;
        }
        if self.picker_key(key) {
            return;
        }
        if self.command_key(key) {
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.tab_key(key) {
            return;
        }
        if self.help_key(key) {
            return;
        }
        if key.code == KeyCode::Esc {
            // Nothing left to close: Esc leaves, as it always did.
            if !self.escape() {
                self.should_quit = true;
            }
            return;
        }
        match self.tab {
            tabs::Tab::History => self.history_key(key),
            tabs::Tab::Commit => self.composer_key(key, ctrl),
            // Typing a subject on the branch list would be a surprise, so the
            // composer never sees these events.
            tabs::Tab::Branches => self.branch_key(key),
        }
    }

    /// A note has done its job once the next key arrives; a problem stays.
    fn clear_note_on_key(&mut self) {
        if self.status_is_note {
            self.status.clear();
            self.status_is_note = false;
        }
    }

    /// `Alt+1/2/3` switches the tab wherever the keyboard is — including inside
    /// a field, where a bare digit is text (Marc, 29.11.2026).
    fn alt_tab_key(&mut self, key: KeyEvent) -> bool {
        if !key.modifiers.contains(KeyModifiers::ALT) {
            return false;
        }
        let KeyCode::Char(digit @ '1'..='3') = key.code else {
            return false;
        };
        match tabs::Tab::from_digit(digit) {
            Some(tab) => {
                self.switch_tab(tab);
                true
            }
            None => false,
        }
    }

    /// Replacing a published commit asks once: `y`/`Enter` go ahead, every other
    /// key is "no" and drops the question — the same rule as the destructive
    /// staging actions.
    fn amend_question(&mut self, key: KeyEvent) -> bool {
        if !self.form.confirm_amend || self.show_help || self.picker.is_some() {
            return false;
        }
        self.form.confirm_amend = false;
        match key.code {
            KeyCode::Enter | KeyCode::Char('y') => {
                self.output = Some(self.form.commit.render());
                self.should_quit = true;
                self.status = "replacing the last commit".to_string();
            }
            _ => {
                self.status = "amend cancelled · nothing was rewritten".to_string();
                self.form.amend = false;
            }
        }
        true
    }

    /// `Alt+P` pulls (fast-forward only), `Alt+U` pushes. Letters alone belong
    /// to the composer, so the sync keys need a modifier.
    fn sync_key(&mut self, key: KeyEvent) -> bool {
        if self.tab != tabs::Tab::Commit
            || !key.modifiers.contains(KeyModifiers::ALT)
            || self.show_help
            || self.picker.is_some()
        {
            return false;
        }
        match key.code {
            KeyCode::Char('p' | 'P') => self.sync_with_remote(true),
            KeyCode::Char('u' | 'U') => self.sync_with_remote(false),
            _ => return false,
        }
        true
    }

    /// Command keys come from the one table (`keys::from_event`): a combination
    /// means here exactly what the footer advertises. An action that does not
    /// apply to this tab is not consumed, so the key falls through to the tab's
    /// own handler.
    fn command_key(&mut self, key: KeyEvent) -> bool {
        match crate::application::keys::from_event(key) {
            Some(action) => self.run_action(action),
            None => false,
        }
    }

    /// The help overlay takes only the two keys that close it.
    fn help_key(&mut self, key: KeyEvent) -> bool {
        if !self.show_help {
            return false;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('?')) {
            self.show_help = false;
        }
        true
    }

    /// The composer's own keys: what depends on the field under the cursor.
    ///
    /// The command combinations were handled before this, straight from
    /// `keys::from_event`; `Esc` too, one layer up.
    fn composer_key(&mut self, key: KeyEvent, ctrl: bool) {
        match key.code {
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char('S') => {
                self.setup_request = true;
                self.should_quit = true;
            }
            KeyCode::Tab => self.next_field(),
            KeyCode::BackTab => self.previous_field(),
            // The type list: Enter (and Space) open it, Ctrl+N is for the things
            // one has to think about.
            KeyCode::Enter if self.active_field() == Field::Type => self.open_type_picker(),
            KeyCode::Enter => self.enter(),
            KeyCode::Up | KeyCode::Down => self.vertical(key),
            KeyCode::Char(' ') if self.active_field() == Field::Type => self.open_type_picker(),
            KeyCode::Left | KeyCode::Right => self.arrow(key),
            KeyCode::Home => self.home(),
            KeyCode::End => self.end(),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete(),
            KeyCode::Char(c) if !ctrl => self.insert(c),
            _ => {}
        }
    }
}

enum PickerAction {
    Cancel,
    History,
    Confirm,
    Move(isize),
    Backspace,
    Filter(char),
    Pick(usize),
}

#[cfg(test)]
mod tests;

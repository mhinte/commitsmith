//! The application state and its initial configuration.

use super::{Pending, rules_from_config, tabs};
use super::{
    branches_view::BranchesView, form::Form, history_view::History, release_view::Release,
    repo::RepoState,
};
use crate::domain::history::ScopeInfo;
use crate::domain::ports::ConfigStore;
use crate::domain::validate::{Issue, Rules};
use crate::infrastructure::config_toml::Config;

/// Shared state for the composer, branch explorer and history views.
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
    pub picker: Option<super::Picker>,
    pub status: String,
    /// True when `status` is a passing note rather than an answer to act on.
    pub status_is_note: bool,
    /// Set when the user asks to hand the message to git.
    pub output: Option<String>,
    /// True when the finish action commits instead of printing.
    pub commit_mode: bool,
    /// Set when the caller should run the setup dialog and start over.
    pub setup_request: bool,
    /// Which of the three surfaces is showing.
    pub tab: tabs::Tab,
    /// Where the toggle is written, once the caller supplied one.
    pub(super) config_store: Option<Box<dyn ConfigStore>>,
    pub should_quit: bool,
    pub show_help: bool,
    /// A long call is running; the popup shows this line.
    pub busy: Option<String>,
    /// Short ids of the commits that are only local (`@{upstream}..HEAD`).
    pub local_commits: Vec<String>,
    /// The queued call to run once the popup is on screen.
    pub(crate) pending: Option<Pending>,
}

impl Default for App {
    fn default() -> Self {
        Self::with_config(Config::conventional(), Vec::new())
    }
}

impl App {
    pub fn with_config(config: Config, warnings: Vec<String>) -> Self {
        let rules = rules_from_config(&config);
        let scopes = crate::infrastructure::gix_repo::empty_scope_info(&config.scopes);
        let kind = config
            .types()
            .first()
            .map(|kind| kind.name.clone())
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
}

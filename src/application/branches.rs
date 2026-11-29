//! The branch list of tab 2.
//!
//! The list itself holds no git knowledge: it is filled through the port, and
//! the actions live in [`crate::application::App`], which owns the repository.

use commitsmith::domain::errors::GitError;
use commitsmith::domain::ports::{BranchInfo, GitRead};

use super::*;
use crate::application::input::{Code as KeyCode, Key as KeyEvent, Modifiers as KeyModifiers};

/// Branches in the explorer: locals first with `HEAD` on top, then remotes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BranchList {
    pub items: Vec<BranchInfo>,
    pub selected: usize,
    /// `name -> (ahead, behind)` for branches that have an upstream.
    pub sync: std::collections::HashMap<String, (usize, usize)>,
    /// Set by the first `d`: the second press deletes this branch.
    pub confirming: Option<String>,
}

impl BranchList {
    /// Read the branches from the repository.
    ///
    /// The selection follows the branch it was on, not the row number: after a
    /// checkout the list is re-sorted, and jumping to whatever happens to be at
    /// the old index would feel like the list scrolled on its own.
    pub fn reload<T: GitRead + ?Sized>(&mut self, repo: &T) -> Result<(), GitError> {
        let keep = self.current().map(|branch| branch.name.clone());
        // One read answers both: the list and how far each branch is from its
        // upstream. Two `for-each-ref` processes per reload were felt.
        let overview = repo.branch_overview()?;
        self.sync = overview
            .sync
            .into_iter()
            .map(|(name, ahead, behind)| (name, (ahead, behind)))
            .collect();
        let mut items = overview.branches;
        items.sort_by(|a, b| {
            (a.is_remote, !a.is_head, a.name.as_str()).cmp(&(
                b.is_remote,
                !b.is_head,
                b.name.as_str(),
            ))
        });
        self.items = items;
        self.selected = keep
            .and_then(|name| self.items.iter().position(|branch| branch.name == name))
            .or_else(|| self.items.iter().position(|branch| branch.is_head))
            .unwrap_or(0);
        self.confirming = None;
        Ok(())
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    pub fn jump_to_start(&mut self) {
        self.selected = 0;
    }

    pub fn jump_to_end(&mut self) {
        self.selected = self.items.len().saturating_sub(1);
    }

    /// How far a local branch is from its upstream, in the shortest form that
    /// still says something: `↑2 ↓1`, `✓` or `no upstream`.
    pub fn sync_label(&self, branch: &BranchInfo) -> Option<String> {
        if branch.is_remote {
            return None;
        }
        if branch.upstream.is_none() {
            // "no upstream" was truncated to "no u…" in the narrow pane; a dash
            // says the same without the noise.
            return Some("–".to_string());
        }
        let pair = self.sync.get(&branch.name).copied();
        Some(match pair {
            Some((0, 0)) | None => "✓".to_string(),
            other => commitsmith::domain::branch::sync_label(other).unwrap_or_default(),
        })
    }

    pub fn current(&self) -> Option<&BranchInfo> {
        self.items.get(self.selected)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl App {
    /// Keys of the second and third tab. The composer's keys must not fire here.
    pub(crate) fn branch_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if self.branches.wizard.open {
            self.wizard_key(key);
            return;
        }
        // Tab and Shift+Tab walk the panes: branches, files, diff. The same key on
        // every tab, so the hand learns one gesture.
        if key.code == KeyCode::Tab || key.code == KeyCode::BackTab {
            let back = key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT);
            if self.branches.panel == Panel::Branches {
                // Coming back to the files: they may have changed in the editor.
                self.reload_staging();
            }
            self.branches.panel = match (self.branches.panel, back) {
                (Panel::Branches, false) | (Panel::Diff, true) => Panel::Files,
                (Panel::Files, false) => {
                    if self.branches.files.show_diff {
                        Panel::Diff
                    } else {
                        Panel::Branches
                    }
                }
                (Panel::Branches, true) => {
                    if self.branches.files.show_diff {
                        Panel::Diff
                    } else {
                        Panel::Files
                    }
                }
                (Panel::Diff, false) | (Panel::Files, true) => Panel::Branches,
            };
            return;
        }
        if self.branches.panel == Panel::Files {
            self.files_key(key);
            return;
        }
        if self.branches.panel == Panel::Diff {
            let page = 10usize;
            match key.code {
                KeyCode::Esc | KeyCode::Char('v') => {
                    self.branches.files.show_diff = false;
                    self.branches.panel = Panel::Files;
                }
                KeyCode::Down => self.branches.files.scroll_diff(1, page),
                KeyCode::Up => self.branches.files.scroll_diff(-1, page),
                KeyCode::PageDown => self.branches.files.scroll_diff(page as isize, page),
                KeyCode::PageUp => self.branches.files.scroll_diff(-(page as isize), page),
                KeyCode::Home => self.branches.files.diff_offset = 0,
                KeyCode::End => self.branches.files.scroll_diff(isize::MAX / 2, page),
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char('c' | 'q') if ctrl => self.should_quit = true,
            KeyCode::Char('?') => self.show_help = true,
            // Only the arrows move through the list: `j`/`k` and `g`/`G` were a
            // second vocabulary nobody asked for.
            KeyCode::Down => {
                self.branches.list.confirming = None;
                self.status.clear();
                self.branches.list.move_by(1);
            }
            KeyCode::Up => {
                self.branches.list.confirming = None;
                self.status.clear();
                self.branches.list.move_by(-1);
            }
            KeyCode::Home => {
                self.branches.list.confirming = None;
                self.branches.list.jump_to_start();
            }
            KeyCode::End => {
                self.branches.list.confirming = None;
                self.branches.list.jump_to_end();
            }
            KeyCode::Enter => self.checkout_selected(),
            KeyCode::Char('m') => self.merge_selected(),
            KeyCode::Char('d') => self.delete_selected(),
            KeyCode::Char('r') => self.reload_branches(),
            KeyCode::Char('f') => self.fetch_remote(),
            KeyCode::Char('n') => self.branches.wizard.start(),
            _ => {}
        }
    }

    /// Keys inside the wizard: typing wins over every list shortcut.
    pub(crate) fn wizard_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            // `Ctrl+C` no longer quits: in the wizard it cancels the wizard,
            // which is what the user meant when the draft was going wrong.
            KeyCode::Char('c') if ctrl => {
                self.branches.wizard.close();
                self.note("branch wizard cancelled");
            }
            KeyCode::Tab => self.branches.wizard.field = self.branches.wizard.field.next(),
            KeyCode::BackTab => self.branches.wizard.field = self.branches.wizard.field.previous(),
            // The same rules as in the composer: `←`/`→` are the text, `↑`/`↓`
            // walk the fields, `Tab` does both the obvious way.
            KeyCode::Left | KeyCode::Right => {
                let has_text = self.branches.wizard.current_text().is_some();
                match navigation::horizontal(key.code, has_text) {
                    Some(navigation::Horizontal::Caret(delta)) => {
                        self.branches.wizard.move_cursor(delta)
                    }
                    Some(navigation::Horizontal::Value(delta)) => {
                        self.branches.wizard.cycle_kind(delta > 0)
                    }
                    None => {}
                }
            }
            KeyCode::Up => self.branches.wizard.step(-1),
            KeyCode::Down => self.branches.wizard.step(1),
            KeyCode::Home => self.branches.wizard.jump(false),
            KeyCode::End => self.branches.wizard.jump(true),
            KeyCode::Delete => self.branches.wizard.delete(),
            KeyCode::Backspace => self.branches.wizard.backspace(),
            KeyCode::Enter => self.create_branch(),
            KeyCode::Char(c) if !ctrl => self.branches.wizard.push_char(c),
            _ => {}
        }
    }

    fn create_branch(&mut self) {
        let author = self
            .config
            .author
            .clone()
            .or_else(|| self.config.prefix.clone());
        let prefix = self.config.ticket_prefix.clone();
        let template = self.config.branch_template.clone();
        let (git, wizard) = (&self.repo.git, &mut self.branches.wizard);
        let Some(git) = git.as_deref() else {
            self.status = "no repository".to_string();
            return;
        };
        match wizard.create(git, author.as_deref(), &prefix, &template) {
            Ok(name) => {
                self.status = format!("created and checked out {name}");
                self.reload_branches();
            }
            Err(message) => self.status = message,
        }
    }

    pub(crate) fn selected_branch(&mut self) -> Option<commitsmith::domain::ports::BranchInfo> {
        self.branches.list.current().cloned()
    }

    fn checkout_selected(&mut self) {
        let Some(branch) = self.selected_branch() else {
            return;
        };
        let Some(git) = self.repo.git.as_deref() else {
            self.status = "no repository".to_string();
            return;
        };
        // A remote branch is checked out by its short name: `git checkout
        // feature` finds `origin/feature` and creates the tracking branch
        // itself. Refusing it, as this did until E13-4, was caution without a
        // reason — the work tree is exactly where the user wanted to go.
        let (target, created) = match branch.is_remote {
            true => (short_name(&branch.name).to_string(), true),
            false => (branch.name.clone(), false),
        };
        match git.checkout(&target) {
            Ok(()) => {
                self.status = match created {
                    true => format!("checked out {} and tracking {}", target, branch.name),
                    false => format!("checked out {target}"),
                };
                self.reload_branches();
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn merge_selected(&mut self) {
        let Some(branch) = self.selected_branch() else {
            return;
        };
        if branch.is_head {
            self.status = format!("{} is already checked out", branch.name);
            return;
        }
        let Some(git) = self.repo.git.as_deref() else {
            self.status = "no repository".to_string();
            return;
        };
        match git.merge(&branch.name) {
            Ok(()) => {
                self.status = format!("merged {} into the current branch", branch.name);
                self.reload_branches();
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn delete_selected(&mut self) {
        let Some(branch) = self.selected_branch() else {
            return;
        };
        if branch.is_head {
            self.status = format!("{} is checked out · switch first", branch.name);
            return;
        }
        if branch.is_remote {
            self.status = format!(
                "{} lives on the remote · delete it with push --delete",
                branch.name
            );
            return;
        }
        if self.branches.list.confirming.as_deref() != Some(branch.name.as_str()) {
            self.branches.list.confirming = Some(branch.name.clone());
            self.status = format!("press d again to delete {}", branch.name);
            return;
        }
        let Some(git) = self.repo.git.as_deref() else {
            self.status = "no repository".to_string();
            return;
        };
        self.branches.list.confirming = None;
        match git.delete_branch(&branch.name) {
            Ok(()) => {
                self.status = format!("deleted {}", branch.name);
                self.reload_branches();
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    /// Re-read the branch list, the branch line in the footer, and the context
    /// the composer takes from the branch.
    pub fn reload_branches(&mut self) {
        if let Some(branch) = self
            .branches
            .list
            .items
            .iter()
            .find(|branch| branch.is_head)
        {
            let name = Some(branch.name.clone());
            if self.repo.branch_name != name {
                self.repo.branch_name = name;
                self.seed_footer();
            }
        }
        let failure = {
            let (git, branches) = (&self.repo.git, &mut self.branches.list);
            let Some(git) = git.as_deref() else {
                return;
            };
            branches.reload(git).err()
        };
        // The list just loaded already knows where `HEAD` is; asking the
        // repository again was a second walk over every reference.
        let (head, staged) = {
            let Some(git) = self.repo.git.as_deref() else {
                return;
            };
            (
                self.branches
                    .list
                    .items
                    .iter()
                    .find(|branch| branch.is_head)
                    .map(|branch| branch.name.clone()),
                git.changes()
                    .map(|files| files.iter().filter(|file| file.is_staged()).count())
                    .unwrap_or(0),
            )
        };
        self.repo.branch_name = head;
        self.set_repo_summary(staged);
        if let Some(error) = failure {
            self.status = error.to_string();
        }
        self.apply_branch_type();
        self.seed_footer();
    }

    /// Take the commit type from the branch kind — but only while the user has
    /// not chosen a type themselves.
    pub(crate) fn apply_branch_type(&mut self) {
        if self.form.type_touched {
            return;
        }
        let Some(kind) = self.branch_context().kind.map(str::to_string) else {
            return;
        };
        // A profile may not have that type; then the current one stays.
        if !self.config.type_names().contains(&kind) {
            return;
        }
        if self.form.commit.kind != kind {
            self.form.commit.kind = kind;
            self.revalidate();
        }
    }
}

/// `origin/feature` → `feature`. Everything before the first `/` is the remote
/// as far as git's own shorthand is concerned.
fn short_name(branch: &str) -> &str {
    branch.split_once('/').map_or(branch, |(_, rest)| rest)
}

#[cfg(test)]
mod sync_tests {
    use super::*;

    fn list(sync: &[(&str, usize, usize)]) -> BranchList {
        BranchList {
            sync: sync
                .iter()
                .map(|(name, ahead, behind)| (name.to_string(), (*ahead, *behind)))
                .collect(),
            ..BranchList::default()
        }
    }

    fn branch(name: &str, upstream: Option<&str>, remote: bool) -> BranchInfo {
        BranchInfo {
            name: name.to_string(),
            is_head: false,
            is_remote: remote,
            upstream: upstream.map(std::string::ToString::to_string),
        }
    }

    #[test]
    fn the_sync_label_spells_out_every_state() {
        let list = list(&[
            ("ahead", 2, 0),
            ("behind", 0, 3),
            ("both", 2, 1),
            ("level", 0, 0),
        ]);
        let label = |name: &str, upstream: Option<&str>, remote: bool| {
            list.sync_label(&branch(name, upstream, remote))
        };
        assert_eq!(
            label("ahead", Some("origin/ahead"), false).as_deref(),
            Some("↑2")
        );
        assert_eq!(
            label("behind", Some("origin/behind"), false).as_deref(),
            Some("↓3")
        );
        assert_eq!(
            label("both", Some("origin/both"), false).as_deref(),
            Some("↑2↓1")
        );
        assert_eq!(
            label("level", Some("origin/level"), false).as_deref(),
            Some("✓")
        );
        assert_eq!(label("lonely", None, false).as_deref(), Some("–"));
        assert_eq!(label("origin/main", Some("origin/main"), true), None);
    }
}

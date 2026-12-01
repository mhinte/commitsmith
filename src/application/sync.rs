//! Talking to the remote: pull, push, fetch, and what the footer says about it.
//!
//! Split out of `application/mod.rs`, which had grown past the point where one
//! file could be read in a sitting. Behaviour is unchanged.

use super::*;

fn plural(count: usize) -> &'static str {
    crate::domain::text::plural_suffix(count)
}

/// Git says what happened in its own words; the footer has room for one line that
/// says what to do about it.
fn explain_sync_error(error: &crate::domain::errors::GitError, pull: bool, branch: &str) -> String {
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

impl App {
    /// Read `(ahead, behind)` once, for the footer and for the wording of the
    /// pull/push replies.
    pub(crate) fn refresh_sync(&mut self) {
        let Some(git) = self.repo.git.as_deref() else {
            self.repo.sync = None;
            return;
        };
        self.repo.sync = git.ahead_behind().unwrap_or(None);
    }

    /// Alt+P / Alt+U: fetch and fast-forward, or send. Never merges: a divergent
    /// branch is something to resolve in git, not behind a keypress.
    pub(crate) fn sync_with_remote(&mut self, pull: bool) {
        let Some(git) = self.repo.git.as_deref() else {
            self.status = "not a git repository · nothing to sync".to_string();
            return;
        };
        let branch = self.branch_label();
        if self.repo.sync.is_none() {
            self.status = format!("no upstream for {branch} · git push -u origin {branch}");
            return;
        }
        let (ahead, behind) = self.repo.sync.unwrap_or((0, 0));
        let result = if pull { git.pull() } else { git.push() };
        match result {
            Ok(()) => {
                self.refresh_sync();
                let (new_ahead, new_behind) = self.repo.sync.unwrap_or((0, 0));
                self.status = if pull {
                    match behind {
                        0 => format!("{branch} was already up to date"),
                        count => format!(
                            "pulled {count} commit{} into {branch} · ↑{new_ahead} ↓{new_behind}",
                            plural(count)
                        ),
                    }
                } else {
                    match ahead {
                        0 => format!("nothing to push · {branch} is level with its upstream"),
                        count => format!(
                            "pushed {count} commit{} · {branch} level with upstream",
                            plural(count)
                        ),
                    }
                };
                self.reload_branches();
                self.reload_staging();
            }
            Err(error) => self.status = explain_sync_error(&error, pull, &branch),
        }
    }

    /// `f` on tab 2 asks for a fetch; the work happens on the next tick.
    ///
    /// `git fetch` blocks — it waits for the network, and the frame is only
    /// drawn after the key handler returns. So the key sets the flag, the loop
    /// draws "fetching …", and the tick right after that runs the call. No
    /// thread, no channel: the loop already ticks every 200 ms.
    pub(crate) fn fetch_remote(&mut self) {
        if self.repo.git.is_none() {
            self.status = "not a git repository · nothing to fetch".to_string();
            return;
        }
        self.begin(Pending::Fetch, "fetching …");
    }

    /// Announce a blocking call: the popup is drawn, then the tick runs it.
    pub(crate) fn begin(&mut self, pending: Pending, label: &str) {
        self.busy = Some(label.to_string());
        self.pending = Some(pending);
    }

    /// Whether a queued call is waiting for the next event-loop tick.
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Run whatever was queued. Called by the loop on the tick after the key.
    pub fn run_pending(&mut self) {
        match self.pending.take() {
            Some(Pending::Fetch) => self.run_fetch(),
            None => {}
        }
    }

    /// The call itself, run once the popup is on screen.
    pub(crate) fn run_fetch(&mut self) {
        let Some(git) = self.repo.git.as_deref() else {
            self.busy = None;
            return;
        };
        match git.fetch() {
            Ok(()) => {
                self.reload_branches();
                self.refresh_sync();
                let changed = self
                    .branches
                    .list
                    .items
                    .iter()
                    .filter(|branch| !branch.is_remote)
                    .filter(|branch| {
                        matches!(self.branches.list.sync.get(&branch.name), Some((ahead, behind)) if *ahead > 0 || *behind > 0)
                    })
                    .count();
                self.status = match changed {
                    0 => "fetched · every branch is level with its upstream".to_string(),
                    n => format!("fetched · {n} branch{} with commits to sync", plural(n)),
                };
            }
            Err(error) => self.status = explain_sync_error(&error, true, &self.branch_label()),
        }
        self.busy = None;
    }

    /// The branch name as the user knows it, for messages.
    pub fn branch_label(&self) -> String {
        match self
            .repo
            .branch_name
            .clone()
            .filter(|name| !name.is_empty())
        {
            Some(name) => name,
            // No branch but a commit: detached. Say at which commit, because
            // "HEAD" alone leaves the user guessing where the rewrite will land.
            None => match self.history.commits.first() {
                Some(commit) => format!("detached at {}", commit.short_id),
                None => "HEAD".to_string(),
            },
        }
    }

    /// The short id `HEAD` points at, when there is no branch — for the branch
    /// list's detached line.
    pub fn detached_at(&self) -> Option<String> {
        if self.repo.branch_name.is_some() {
            return None;
        }
        self.history
            .commits
            .first()
            .map(|commit| commit.short_id.clone())
    }

    /// How many files are staged right now, read from the index.
    pub(crate) fn staged_count<T: GitRead + ?Sized>(git: &T) -> usize {
        git.changes()
            .map(|files| files.iter().filter(|file| file.is_staged()).count())
            .unwrap_or(0)
    }

    /// The "branch · N staged" line. One place builds it, so the header cannot
    /// disagree with itself between startup and the first stage.
    pub(crate) fn set_repo_summary(&mut self, staged: usize) {
        let branch = self.branch_label();
        self.repo.line = format!("{branch} · {staged} staged");
    }

    /// Rewrite the "branch · N staged" line after something was staged.
    pub(crate) fn refresh_repo_line(&mut self) {
        let Some(staged) = self.repo.git.as_deref().map(Self::staged_count) else {
            return;
        };
        self.set_repo_summary(staged);
    }
}

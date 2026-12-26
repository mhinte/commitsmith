//! The history section: what the plan counts, and how a past commit is judged.

use crate::domain::history::PastCommit;
use crate::domain::release::ReleasePlan;
use crate::domain::validate::{Issue, Rules, Severity};

/// Which commits the plan counts (ported from V1 `application/release_view.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Basis {
    /// This branch's own work: everything since its merge base with the main
    /// branch. The default, because it needs no tags and answers the question
    /// "what would go into *this* release".
    #[default]
    Branch,
    /// Everything since the last version tag, for a repository that tags.
    Tag,
    /// The last N commits, for a repository that has no tags at all.
    Recent(usize),
}

impl Basis {
    /// `b` walks through these: Tag → Branch → last 20 → last 50 → Tag.
    pub fn next(self) -> Self {
        match self {
            Self::Tag => Self::Branch,
            Self::Branch => Self::Recent(20),
            Self::Recent(20) => Self::Recent(50),
            Self::Recent(_) => Self::Tag,
        }
    }

    /// A label for the cases that are not "since the tag"; the branch case
    /// fills in the base it found, so this takes it.
    pub fn label_for(self, base: Option<&str>) -> Option<String> {
        match self {
            Self::Tag => None,
            Self::Branch => Some(match base {
                Some(base) => format!("on this branch, not on {base}"),
                None => "on this branch".to_string(),
            }),
            Self::Recent(count) => Some(format!("last {count} commits")),
        }
    }

    /// The window the commits came from, for the exported file name:
    /// `branch-main`, `last-20-commits`, `tag-v1.2.0`, `no-tag`.
    pub fn window(self, base: Option<&str>, last_tag: Option<&str>) -> String {
        match self {
            Self::Branch => format!("branch-{}", base.unwrap_or("this")),
            Self::Recent(count) => format!("last-{count}-commits"),
            Self::Tag => match last_tag {
                Some(tag) => format!("tag-{tag}"),
                None => "no-tag".to_string(),
            },
        }
    }
}

/// One past commit's verdict: the worst severity and the findings behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogMark {
    pub severity: Severity,
    pub issues: Vec<Issue>,
}

/// The log's selection, the basis and the release plan beside it.
#[derive(Debug, Default, Clone)]
pub struct HistoryView {
    pub selected: usize,
    pub basis: Basis,
    pub plan: Option<ReleasePlan>,
    /// How far the release text is scrolled, in lines.
    pub scroll: usize,
}

impl HistoryView {
    pub fn selected_commit<'a>(&self, commits: &'a [PastCommit]) -> Option<&'a PastCommit> {
        commits.get(self.selected)
    }
}

/// The message a past commit would be checked as: header, then the body.
pub fn lint_text(commit: &PastCommit) -> String {
    let mut text = commit.header();
    if !commit.body.trim().is_empty() {
        text.push_str("\n\n");
        text.push_str(commit.body.trim_end());
    }
    text
}

/// The worst severity in a finding list: an error outranks a warning, which
/// outranks the optional hints.
pub fn severity_of(issues: &[Issue]) -> Severity {
    if issues.iter().any(|issue| issue.severity == Severity::Error) {
        Severity::Error
    } else if issues
        .iter()
        .any(|issue| issue.severity == Severity::Warning)
    {
        Severity::Warning
    } else {
        Severity::Info
    }
}

/// Judge one past commit; a merge commit has no conventional message to check
/// and is never marked red.
pub fn judge(commit: &PastCommit, rules: &Rules) -> LogMark {
    if commit.merge {
        return LogMark {
            severity: Severity::Info,
            issues: Vec::new(),
        };
    }
    let issues = crate::domain::validate::lint_with(&lint_text(commit), rules);
    let severity = severity_of(&issues);
    LogMark { severity, issues }
}

#[cfg(test)]
mod tests {
    use super::{Basis, severity_of};
    use crate::domain::validate::{Issue, Severity};

    fn issue(severity: Severity) -> Issue {
        Issue {
            field: "subject",
            severity,
            message: "something".to_string(),
        }
    }

    #[test]
    fn the_basis_walks_branch_tag_recent_twenty_and_fifty() {
        assert_eq!(Basis::default(), Basis::Branch);
        assert_eq!(Basis::Tag.next(), Basis::Branch);
        assert_eq!(Basis::Branch.next(), Basis::Recent(20));
        assert_eq!(Basis::Recent(20).next(), Basis::Recent(50));
        assert_eq!(Basis::Recent(50).next(), Basis::Tag);
    }

    #[test]
    fn the_basis_labels_and_windows_read_as_in_v1() {
        assert_eq!(Basis::Tag.label_for(Some("main")), None);
        assert_eq!(
            Basis::Branch.label_for(Some("main")).as_deref(),
            Some("on this branch, not on main")
        );
        assert_eq!(
            Basis::Branch.label_for(None).as_deref(),
            Some("on this branch")
        );
        assert_eq!(
            Basis::Recent(20).label_for(None).as_deref(),
            Some("last 20 commits")
        );
        assert_eq!(Basis::Branch.window(Some("main"), None), "branch-main");
        assert_eq!(Basis::Branch.window(None, None), "branch-this");
        assert_eq!(Basis::Recent(50).window(None, None), "last-50-commits");
        assert_eq!(
            Basis::Tag.window(Some("main"), Some("v1.2.0")),
            "tag-v1.2.0"
        );
        assert_eq!(Basis::Tag.window(Some("main"), None), "no-tag");
    }

    #[test]
    fn the_worst_severity_wins() {
        assert_eq!(severity_of(&[]), Severity::Info);
        assert_eq!(severity_of(&[issue(Severity::Info)]), Severity::Info);
        assert_eq!(
            severity_of(&[issue(Severity::Info), issue(Severity::Warning)]),
            Severity::Warning
        );
        assert_eq!(
            severity_of(&[issue(Severity::Warning), issue(Severity::Error)]),
            Severity::Error
        );
    }
}

//! History and scopes as plain data.
//!
//! These types carry what a repository read produced; they know nothing about
//! `gix`, so the ports and the application can use them directly.

use std::collections::BTreeSet;

use super::commit::Commit;
use super::text;

/// What a scope picker needs to offer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScopeInfo {
    /// Scopes seen in commit history, most recent first.
    pub history: Vec<String>,
    /// Extra scopes from the config file.
    pub configured: Vec<String>,
}

impl ScopeInfo {
    /// Configured scopes first, then history, without duplicates.
    pub fn all(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        self.configured
            .iter()
            .chain(self.history.iter())
            .filter(|scope| !scope.is_empty())
            .filter(|scope| seen.insert((*scope).clone()))
            .cloned()
            .collect()
    }

    /// Scopes matching `prefix`, case-insensitive, prefixes first.
    pub fn matching(&self, prefix: &str) -> Vec<String> {
        let needle = prefix.to_lowercase();
        let mut matches: Vec<(usize, String)> = self
            .all()
            .into_iter()
            .filter_map(|scope| {
                let lower = scope.to_lowercase();
                if needle.is_empty() || lower.starts_with(&needle) {
                    Some((lower.find(&needle).unwrap_or(0), scope))
                } else if lower.contains(&needle) {
                    Some((1, scope))
                } else {
                    None
                }
            })
            .collect();
        matches.sort();
        matches.into_iter().map(|(_, scope)| scope).collect()
    }
}

/// A commit from history, offered as a template for the message being written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PastCommit {
    /// Abbreviated hash, 7 characters.
    pub short_id: String,
    /// Full hash, used to look the commit up again.
    pub id: String,
    pub author: String,
    pub date: String,
    /// First line of the message.
    pub summary: String,
    /// Body, without footer lines and without the summary.
    pub body: String,
    /// Commit type, when the message parses as Conventional Commit.
    pub kind: Option<String>,
    pub scope: Option<String>,
    /// True when the message says so: a `!` in the header or a
    /// `BREAKING CHANGE:` footer (which `body` no longer carries).
    pub breaking: bool,
    /// Files changed, as `M src/app.rs` style lines.
    pub files: Vec<String>,
    /// True for a commit with more than one parent: `git merge`, or the commit
    /// GitLab writes when it merges a request. It carries no conventional
    /// message, so it must not be counted as a rule violation.
    pub merge: bool,
    /// Parent commit ids, first parent first. Empty for a root commit.
    pub parents: Vec<String>,
    /// Decoration labels from `git log --decorate` (`HEAD -> main`,
    /// `origin/main`, `tag: v1.0.0`), for the graph.
    pub refs: Vec<String>,
}

impl PastCommit {
    /// Conventional, scope, breaking marker and summary, or the raw first line.
    pub fn header(&self) -> String {
        let bang = if self.breaking { "!" } else { "" };
        match (&self.kind, &self.scope) {
            (Some(kind), Some(scope)) => format!("{kind}({scope}){bang}: {}", self.summary),
            (Some(kind), None) => format!("{kind}{bang}: {}", self.summary),
            _ => self.summary.clone(),
        }
    }

    /// True when the message is a Conventional Commit.
    pub fn conventional(&self) -> bool {
        self.kind.is_some()
    }

    /// Picker label: hash, type and summary, cropped to `width`.
    pub fn label(&self, width: usize) -> String {
        let kind = match (&self.kind, &self.scope) {
            (Some(kind), Some(scope)) => format!("{kind}({scope})"),
            (Some(kind), None) => kind.clone(),
            _ if self.conventional() => "-".to_string(),
            _ => "plain".to_string(),
        };
        let summary = text::fit(&self.summary, width.saturating_sub(28));
        format!("{} {:<14} {}", self.short_id, kind, summary)
    }

    /// What the preview pane shows for this commit.
    pub fn preview(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.header());
        if !self.body.trim().is_empty() {
            out.push_str("\n\n");
            out.push_str(self.body.trim_end());
        }
        out.push_str(&format!("\n\n{} · {}", self.author, self.date));
        if !self.files.is_empty() {
            out.push('\n');
            for file in self.files.iter().take(8) {
                out.push_str(&format!("  {file}\n"));
            }
            if self.files.len() > 8 {
                out.push_str(&format!("  … {} more\n", self.files.len() - 8));
            }
        }
        out.trim_end().to_string()
    }

    /// The pieces a writer can copy: type, scope, body, breaking change.
    pub fn template(&self) -> Template {
        Template {
            kind: self.kind.clone(),
            scope: self.scope.clone(),
            body: self.body.clone(),
            breaking: String::new(),
        }
    }

    /// The form values a reuse writes: type, scope, summary and body as the old
    /// commit had them, nothing it did not have.
    ///
    /// Breaking goes empty because its text lived in a footer line the walk
    /// drops, and the footer is seeded from the branch again — that is how an
    /// old ticket reference disappears instead of being copied along.
    pub fn reused(&self) -> Commit {
        Commit {
            kind: self.kind.clone().unwrap_or_default(),
            scope: self.scope.clone().unwrap_or_default(),
            subject: self.summary.clone(),
            body: self.body.clone(),
            breaking: String::new(),
            footer: String::new(),
        }
    }
}

/// Remove footer lines such as `BREAKING CHANGE:` or `Refs:` from a body.
///
/// Footers only start after a blank line and at the end of the message, which is
/// what the spec asks for; a body line like `Fixes: the churn` stays.
pub fn clean_body(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let mut start = lines.len();

    for idx in (0..lines.len()).rev() {
        let line = lines[idx];
        if line.trim().is_empty() {
            if start == lines.len() && idx + 1 == lines.len() {
                continue;
            }
            start = idx;
            break;
        }
        if !is_footer_line(line) {
            start = idx + 1;
            break;
        }
        start = idx;
    }

    lines[..start].join("\n").trim().to_string()
}

fn is_footer_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("BREAKING CHANGE:") || upper.starts_with("BREAKING-CHANGE:") {
        return true;
    }
    match trimmed.split_once(": ") {
        Some((token, _)) => {
            !token.is_empty()
                && token.len() <= 24
                && token
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && token
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
        }
        None => false,
    }
}

/// Fields taken over from a past commit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Template {
    pub kind: Option<String>,
    pub scope: Option<String>,
    pub body: String,
    pub breaking: String,
}

#[cfg(test)]
mod tests {
    use super::{PastCommit, clean_body};

    #[test]
    fn reusing_a_commit_keeps_what_it_had_and_clears_the_rest() {
        let past = PastCommit {
            kind: Some("feat".into()),
            scope: Some("api".into()),
            summary: "speed up the diff walk".into(),
            body: "walk once".into(),
            ..PastCommit::default()
        };
        let commit = past.reused();
        assert_eq!(commit.kind, "feat");
        assert_eq!(commit.scope, "api");
        assert_eq!(commit.subject, "speed up the diff walk");
        assert_eq!(commit.body, "walk once");
        assert_eq!(commit.breaking, "");
        assert_eq!(commit.footer, "");
    }

    #[test]
    fn reusing_a_plain_commit_leaves_type_and_scope_empty() {
        let past = PastCommit {
            kind: None,
            scope: None,
            summary: "wip".into(),
            ..PastCommit::default()
        };
        let commit = past.reused();
        assert_eq!(commit.kind, "");
        assert_eq!(commit.scope, "");
        assert_eq!(commit.subject, "wip");
    }

    #[test]
    fn body_cleaning_drops_footers() {
        let body = "why it changed\n\nRefs: #12\nSigned-off-by: Marc <m@example.com>";
        assert_eq!(clean_body(body), "why it changed");
    }
}

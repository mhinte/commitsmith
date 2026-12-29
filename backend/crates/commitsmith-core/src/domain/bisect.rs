//! What `git bisect` prints and writes down, as plain data.
//!
//! The parsers are the rules of this module: the command-line adapter in
//! `infrastructure::git` starts git with `LC_ALL=C`, hands the text over and
//! keeps the session's last parse — the markers on disk are the truth for
//! whether a bisect is still asking (or has settled on a culprit); the output
//! only fills in what git does not store (`roughly N steps`, the subject of a
//! commit it checked out).
//!
//! Git's own vocabulary (English, forced by `LC_ALL=C`):
//!
//! - `Bisecting: 3 revisions left to test after this (roughly 2 steps)`
//! - `[<id>] <subject>` — the commit checked out after that line
//! - `<id> is the first bad commit` — the verdict, and
//! - `BISECT_LOG` carries `# first bad commit: [<id>] <subject>` as its last
//!   note, and `# good: [<id>] <subject>` / `# bad: …` / `# skip: …` as the marks.

/// What a bisect must know to mark a commit: good or bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Bad,
}

impl Verdict {
    /// Parses the wire word (`good` / `bad`) the action carries.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "good" => Some(Self::Good),
            "bad" => Some(Self::Bad),
            _ => None,
        }
    }

    /// The `git bisect <word>` subcommand.
    pub fn command(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Bad => "bad",
        }
    }
}

/// One commit as the bisect state names it: full id, the short form git shows
/// and the subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BisectCommit {
    pub id: String,
    pub short_id: String,
    pub summary: String,
}

/// What the output of the last `git bisect` command in this session said.
/// Every field is optional: a bisect that was started outside the session has
/// no output here — the markers still say it runs, `steps_left` is then `None`
/// as the spec wants after a restart, and `finished` has to come from the
/// markers (a settled bisect has a `# first bad commit:` note in `BISECT_LOG`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BisectOutput {
    /// The `roughly N steps` number of the last `Bisecting:` line.
    pub steps_left: Option<u32>,
    /// The commit `<id> is the first bad commit` named, with git's subject
    /// when a `BISECT_LOG` note carries one. `Some` means the bisect settled.
    pub first_bad: Option<BisectCommit>,
}

impl BisectOutput {
    /// True when the last command settled the bisect on a culprit.
    pub fn finished(&self) -> bool {
        self.first_bad.is_some()
    }
}

/// What `BISECT_START` names: the branch to return to on `git bisect reset`,
/// or the commit a bisect started on a detached HEAD returns to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BisectStart {
    /// `git bisect start` on a branch writes its name here.
    Branch(String),
    /// On a detached HEAD the file holds the commit id instead.
    Detached(String),
}

/// Reads the content of `BISECT_START`: `main` is a branch, `deadbeef…` a
/// detached commit id. Empty content is `None`.
pub fn parse_start(content: &str) -> Option<BisectStart> {
    let text = content.trim();
    if text.is_empty() {
        return None;
    }
    let is_hex =
        (text.len() == 40 || text.len() == 64) && text.chars().all(|ch| ch.is_ascii_hexdigit());
    Some(if is_hex {
        BisectStart::Detached(text.to_string())
    } else {
        BisectStart::Branch(text.to_string())
    })
}

/// Parses the combined output of `git bisect start|good|bad|skip` with
/// `LC_ALL=C`.
///
/// `Bisecting: <n> revisions left to test after this (roughly <m> steps)`
/// gives `steps_left = Some(m)` (git's own singular/plural: 1 step, 2 steps).
/// When git found the culprit it prints `<id> is the first bad commit` (or
/// `… <term> commit` for a custom term) and no `Bisecting:` line; the verdict
/// lands in `first_bad` with an empty subject (git's short display in
/// `BISECT_LOG` carries the subject, see [`parse_log_first_bad`]).
pub fn parse_output(output: &str) -> BisectOutput {
    let mut parsed = BisectOutput::default();
    for line in output.lines().map(str::trim) {
        if let Some(verdict) = parse_first_bad_line(line) {
            parsed.first_bad = Some(verdict);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Bisecting: ") {
            if let Some(steps) = parse_steps(rest) {
                parsed.steps_left = Some(steps);
            }
        }
    }
    parsed
}

/// `roughly 2 steps` / `roughly 1 step` / `roughly 0 steps` from the part after
/// `Bisecting: `; `None` when the line has no such count (for example a
/// bisect that still waits for a good commit says so instead).
pub fn parse_steps(after_colon: &str) -> Option<u32> {
    let rest = after_colon.split_once("roughly ")?.1;
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let after = rest.get(digits.len()..)?.trim_start();
    if !after.starts_with("step") {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// `[<id>] <subject>` — git's display of a commit (in `BISECT_LOG` notes and
/// after the `Bisecting:` line). Only a full hex id (40 or 64 characters)
/// counts, so a reflog-like bracket in a subject never passes for one.
pub fn parse_bracket(line: &str) -> Option<BisectCommit> {
    let rest = line.strip_prefix('[')?;
    let (id, subject) = match rest.split_once("] ") {
        Some((id, subject)) => (id, subject),
        None => (rest.strip_suffix(']')?, ""),
    };
    if !is_full_id(id) {
        return None;
    }
    Some(commit(id, subject))
}

/// `<id> is the first bad commit` — git's verdict line. `<id>` must be a full
/// hex id; the words before `commit` are git's fixed phrase, or a custom term
/// (`is the first schlecht commit`) that starts the same way.
fn parse_first_bad_line(line: &str) -> Option<BisectCommit> {
    let (id, rest) = line.split_once(' ')?;
    if !is_full_id(id) {
        return None;
    }
    let words = rest.trim_end().strip_suffix(" commit")?.trim();
    let custom_term = words
        .split_once("is the first ")
        .is_some_and(|(_, term)| !term.is_empty() && !term.contains(' '));
    (words == "is the first bad" || custom_term).then(|| commit(id, ""))
}

/// The `# first bad commit: [<id>] <subject>` note of `BISECT_LOG` (the last
/// one, because a later `git bisect good` appends another). `None` while the
/// bisect is still going.
pub fn parse_log_first_bad(log: &str) -> Option<BisectCommit> {
    log.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix("# first ")?;
        // Git 2.50+ quotes the term: `# first 'bad' commit:`; older releases
        // write `# first bad commit:`. Custom terms follow the same shape.
        let (term, rest) = rest.split_once(" commit: ")?;
        if term.is_empty() {
            return None;
        }
        parse_bracket(rest)
    })
}

/// The `# good: [<id>] <subject>` / `# bad: […]` / `# skip: […]` notes of
/// `BISECT_LOG`, oldest first: the marks git recorded for this bisect.
pub fn parse_log_marks(log: &str) -> Vec<(String, BisectCommit)> {
    log.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("# ")?;
            let (word, entry) = rest.split_once(": ")?;
            if !matches!(word, "good" | "bad" | "skip") {
                return None;
            }
            parse_bracket(entry).map(|commit| (word.to_string(), commit))
        })
        .collect()
}

/// The commit `BISECT_LOG` recorded as the `<word>` (`good`, `bad`, `skip`)
/// most recently, or `None` when no such mark was made — the starting bad
/// commit's `# bad:` note is not a mark of the current step, so the caller
/// compares against the log before and after its command.
pub fn last_mark_commit(log: &str, word: &str) -> Option<BisectCommit> {
    parse_log_marks(log)
        .into_iter()
        .rev()
        .find(|(kind, _)| kind == word)
        .map(|(_, commit)| commit)
}

fn is_full_id(id: &str) -> bool {
    (id.len() == 40 || id.len() == 64) && id.chars().all(|ch| ch.is_ascii_hexdigit())
}

fn commit(id: &str, subject: &str) -> BisectCommit {
    BisectCommit {
        id: id.to_string(),
        short_id: id.get(..7).unwrap_or(id).to_string(),
        summary: subject.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BisectCommit, BisectOutput, BisectStart, Verdict, last_mark_commit, parse_bracket,
        parse_log_first_bad, parse_log_marks, parse_output, parse_start, parse_steps,
    };

    const ID: &str = "59aad8fc4f8a5093e67a9e4312fe95ab7a8f5dd4";

    #[test]
    fn the_verdict_parses_only_good_and_bad() {
        assert_eq!(Verdict::parse("good"), Some(Verdict::Good));
        assert_eq!(Verdict::parse("bad"), Some(Verdict::Bad));
        assert_eq!(Verdict::parse("skip"), None);
        assert_eq!(Verdict::parse("Good"), None);
        assert_eq!(Verdict::Good.command(), "good");
        assert_eq!(Verdict::Bad.command(), "bad");
    }

    #[test]
    fn the_step_count_reads_singular_and_plural() {
        let line = "3 revisions left to test after this (roughly 2 steps)";
        assert_eq!(parse_steps(line), Some(2));
        assert_eq!(
            parse_steps("0 revisions left to test after this (roughly 1 step)"),
            Some(1)
        );
        assert_eq!(
            parse_steps("0 revisions left to test after this (roughly 0 steps)"),
            Some(0)
        );
        assert_eq!(
            parse_steps("waiting for good commit(s), bad commit known"),
            None
        );
        assert_eq!(parse_steps("roughly steps"), None);
        assert_eq!(parse_steps("roughly 2 apples"), None);
    }

    #[test]
    fn start_output_reports_the_steps_and_no_verdict() {
        let output = format!(
            "Bisecting: 3 revisions left to test after this (roughly 2 steps)\n[{ID}] c4\n"
        );
        let parsed = parse_output(&output);
        assert_eq!(parsed.steps_left, Some(2));
        assert_eq!(parsed.first_bad, None);
        assert!(!parsed.finished());
    }

    #[test]
    fn a_finished_bisect_reports_the_first_bad_commit_by_id() {
        let output = format!(
            "{ID} is the first bad commit\ncommit {ID}\nAuthor: P <p@e.com>\n\n    c4\n\n f.txt | 2 +-\n"
        );
        let parsed = parse_output(&output);
        assert_eq!(parsed.steps_left, None);
        assert!(parsed.finished());
        let first_bad = parsed.first_bad.expect("the verdict");
        assert_eq!(first_bad.id, ID);
        assert_eq!(first_bad.short_id, "59aad8f");
        assert_eq!(
            first_bad.summary, "",
            "the verdict line carries no subject; the log does"
        );
    }

    #[test]
    fn the_start_bad_note_in_the_output_is_not_a_verdict() {
        // `git bisect start` on a revision-argument form prints this when it
        // still waits for the good commit.
        let parsed = parse_output("status: waiting for both good and bad commits\n");
        assert_eq!(parsed, BisectOutput::default());
        assert!(!parsed.finished());
        let output = format!("Some good revs are not ancestors of the bad rev.\n[{ID}] c1\n");
        assert_eq!(parse_output(&output), BisectOutput::default());
    }

    #[test]
    fn the_quoted_first_bad_note_of_newer_git_parses_too() {
        let log = format!(
            "# bad: [{}] c8\n# first 'bad' commit: [{ID}] c4\n",
            "321dd4738dffa9ce0b49455b6efd5c34f8c742c0"
        );
        let parsed = parse_log_first_bad(&log).expect("quoted note");
        assert_eq!(parsed.id, ID);
        assert_eq!(parsed.summary, "c4");
    }

    #[test]
    fn the_log_note_wins_for_the_first_bad_commit_with_its_subject() {
        let log = format!(
            "# bad: [{}] c8\ngit bisect start 'HEAD' 'HEAD~7'\n# bad: [{ID}] c4\ngit bisect good x\n# first bad commit: [{ID}] c4\n",
            "321dd4738dffa9ce0b49455b6efd5c34f8c742c0"
        );
        assert_eq!(
            parse_log_first_bad(&log),
            Some(BisectCommit {
                id: ID.to_string(),
                short_id: "59aad8f".to_string(),
                summary: "c4".to_string(),
            })
        );
        // A second run appends another verdict: the last one counts.
        let log = format!("{log}# first bad commit: [{}] c9\n", "a".repeat(40));
        assert_eq!(
            parse_log_first_bad(&log).map(|commit| commit.summary),
            Some("c9".to_string())
        );
        assert_eq!(parse_log_first_bad("git bisect start 'HEAD'\n"), None);
    }

    #[test]
    fn the_log_marks_carry_good_bad_and_skip_with_subjects() {
        let log = format!(
            "# bad: [{}] c8\n# good: [{ID}] c1\n# skip: [{ID}] c4\ngit bisect good {ID}\n",
            "321dd4738dffa9ce0b49455b6efd5c34f8c742c0"
        );
        let marks = parse_log_marks(&log);
        let words: Vec<(&str, &str)> = marks
            .iter()
            .map(|(word, commit)| (word.as_str(), commit.summary.as_str()))
            .collect();
        assert_eq!(words, [("bad", "c8"), ("good", "c1"), ("skip", "c4")]);
        assert_eq!(
            last_mark_commit(&log, "good").map(|commit| commit.summary),
            Some("c1".to_string())
        );
        assert!(last_mark_commit(&log, "nonsense").is_none());
    }

    #[test]
    fn a_bracket_line_needs_a_full_hex_id() {
        assert_eq!(
            parse_bracket(&format!("[{ID}] subject")),
            Some(BisectCommit {
                id: ID.to_string(),
                short_id: ID[..7].to_string(),
                summary: "subject".to_string(),
            })
        );
        assert!(parse_bracket("[59aad8f] short id is not enough").is_none());
        assert!(parse_bracket("no bracket").is_none());
        assert_eq!(
            parse_bracket(&format!("[{ID}]")),
            Some(BisectCommit {
                id: ID.to_string(),
                short_id: ID[..7].to_string(),
                summary: String::new(),
            })
        );
    }

    #[test]
    fn start_names_a_branch_or_a_detached_commit() {
        assert_eq!(
            parse_start("main\n"),
            Some(BisectStart::Branch("main".to_string()))
        );
        assert_eq!(
            parse_start("feat/TICKET-1/x\n"),
            Some(BisectStart::Branch("feat/TICKET-1/x".to_string()))
        );
        assert_eq!(parse_start(""), None);
        assert_eq!(parse_start("  \n"), None);
        assert_eq!(
            parse_start(&format!("{ID}\n")),
            Some(BisectStart::Detached(ID.to_string()))
        );
        let short = format!("{}\n", "a".repeat(7));
        assert_eq!(
            parse_start(&short),
            Some(BisectStart::Branch("aaaaaaa".to_string())),
            "a short hex string is not a commit id"
        );
    }

    #[test]
    fn a_custom_term_verdict_still_counts_as_finished() {
        let output = format!("{ID} is the first schlecht commit\ncommit {ID}\n");
        let parsed = parse_output(&output);
        assert!(
            parsed.first_bad.is_some(),
            "a custom term verdict is still a verdict: {parsed:?}"
        );
    }
}

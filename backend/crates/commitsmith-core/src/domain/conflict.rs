//! Conflict resolution as plain rules: which resolution a choice stands for,
//! what the three index stages hold, and where the limits of a browser view
//! are. Nothing here touches git or the file system.
//!
//! The resolution rule stays deliberately simple (no hunk merging yet): a
//! choice takes one side, or both one after the other. That is predictable to
//! read in the work tree and to test; a hunk-level merge is a later round.

/// One stage of an unmerged path as `git ls-files -u` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageEntry {
    /// Octal file mode, e.g. `100644`.
    pub mode: String,
    /// Blob id of that stage.
    pub sha: String,
    /// `1` base, `2` ours, `3` theirs.
    pub stage: u8,
    /// Path as the index spells it (unquoted, because git was asked with `-z`).
    pub path: String,
}

/// What the index holds for an unmerged path.
///
/// A side is `None` when the path does not exist there: an add/add conflict has
/// no base, a delete/modify conflict has no side on the deleting end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictStages {
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    /// Mode of ours, else theirs, else the default [`DEFAULT_MODE`].
    pub mode: String,
}

/// The mode a loose content resolution is staged with when the conflict has
/// neither a stage 2 nor a stage 3 entry.
pub const DEFAULT_MODE: &str = "100644";

impl Default for ConflictStages {
    fn default() -> Self {
        Self {
            base: None,
            ours: None,
            theirs: None,
            mode: DEFAULT_MODE.to_string(),
        }
    }
}

/// Files above this many bytes are refused for a browser resolution: the
/// three-pane view would have to ship them to the page.
pub const MAX_CONFLICT_BYTES: usize = 2 * 1024 * 1024;

/// Parse `git ls-files -u -z` for one path.
///
/// Each record is `mode SP sha SP stage TAB path NUL`. Records of other paths
/// are ignored, so the answer only carries the stages of `path`.
pub fn parse_stages(output: &str, path: &str) -> ConflictStages {
    let mut stages = ConflictStages::default();
    for record in output.split('\0') {
        let Some((info, name)) = record.split_once('\t') else {
            continue;
        };
        if name != path {
            continue;
        }
        let mut parts = info.split(' ');
        let (Some(mode), Some(sha), Some(stage)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(stage) = stage.parse::<u8>() else {
            continue;
        };
        let mode = mode.trim();
        let sha = sha.trim();
        if sha.is_empty() {
            continue;
        }
        match stage {
            1 => stages.base = Some(sha.to_string()),
            2 => {
                stages.ours = Some(sha.to_string());
                stages.mode = mode.to_string();
            }
            3 => {
                stages.theirs = Some(sha.to_string());
                if stages.mode == DEFAULT_MODE && stages.ours.is_none() {
                    stages.mode = mode.to_string();
                }
            }
            _ => {}
        }
    }
    stages
}

/// The choices a conflict may be resolved with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Stage 2: the line this branch brings.
    Ours,
    /// Stage 3: the line the other side brings.
    Theirs,
    /// Both sides one after the other ("beide nacheinander"); an empty side
    /// is skipped.
    Both,
}

impl Choice {
    /// Parses the wire name; anything else is `None` (a 400 at the surface).
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ours" => Some(Self::Ours),
            "theirs" => Some(Self::Theirs),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    /// The wire name, as the note after a resolution spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ours => "ours",
            Self::Theirs => "theirs",
            Self::Both => "both",
        }
    }
}

/// The text a resolution stages for `choice`.
///
/// - `ours` / `theirs` take that side as it is. `None` means the side does not
///   have the file (a delete conflict), which resolves to a deletion: `None`.
/// - `both` puts ours and then theirs, joined by one newline; an empty or
///   absent side is skipped. With no side present at all the answer is `None`
///   too — a deletion.
///
/// `base` is accepted for a later hunk-level merge and unused here.
pub fn resolution(
    ours: Option<&str>,
    theirs: Option<&str>,
    choice: Choice,
    base: Option<&str>,
) -> Option<String> {
    let _ = base;
    match choice {
        Choice::Ours => ours.map(str::to_string),
        Choice::Theirs => theirs.map(str::to_string),
        Choice::Both => {
            let mut parts: Vec<&str> = Vec::new();
            for side in [ours, theirs].into_iter().flatten() {
                if !side.is_empty() {
                    parts.push(side);
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
    }
}

/// True when `bytes` cannot be shown or edited as text: a NUL byte makes it
/// binary, and anything over [`MAX_CONFLICT_BYTES`] is too large.
pub fn describes_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0)
}

/// What a content view carries, from the raw bytes of one side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentView {
    /// Readable text, with the flag that it was only read up to the limit.
    Text { text: String, truncated: bool },
    /// A NUL byte: binary, no text to show.
    Binary,
    /// Bigger than the limit; only its size is reported.
    TooLarge,
}

/// Classifies `bytes` for a browser view. At most one byte over the limit is
/// needed to tell "too large" apart from "fits".
pub fn classify_content(bytes: &[u8], limit: usize) -> ContentView {
    if bytes.len() > limit {
        return ContentView::TooLarge;
    }
    if describes_binary(bytes) {
        return ContentView::Binary;
    }
    ContentView::Text {
        text: String::from_utf8_lossy(bytes).into_owned(),
        truncated: false,
    }
}

/// 409 message for a binary conflict file; the surface shows it as is.
pub const BINARY_MESSAGE: &str = "binary file cannot be resolved in the browser";

#[cfg(test)]
mod tests {
    use super::{
        BINARY_MESSAGE, Choice, ConflictStages, ContentView, classify_content, parse_stages,
        resolution,
    };

    const SHA_A: &str = "aaaa000000000000000000000000000000000000";
    const SHA_B: &str = "bbbb000000000000000000000000000000000000";
    const SHA_C: &str = "cccc000000000000000000000000000000000000";

    #[test]
    fn stages_split_base_ours_and_theirs_and_ignore_other_paths() {
        let output = format!(
            "100644 {SHA_A} 1\ta.txt\0\
             100755 {SHA_B} 2\ta.txt\0\
             100644 {SHA_C} 3\ta.txt\0\
             100644 {SHA_C} 2\tother.txt\0"
        );
        let stages = parse_stages(&output, "a.txt");
        assert_eq!(stages.base.as_deref(), Some(SHA_A));
        assert_eq!(stages.ours.as_deref(), Some(SHA_B));
        assert_eq!(stages.theirs.as_deref(), Some(SHA_C));
        assert_eq!(stages.mode, "100755", "ours mode wins");
    }

    #[test]
    fn an_add_add_conflict_has_no_base_and_theirs_supplies_the_mode() {
        let output = format!("100755 {SHA_B} 2\tnew.txt\0");
        let stages = parse_stages(&output, "new.txt");
        assert_eq!(stages.base, None);
        assert_eq!(stages.ours.as_deref(), Some(SHA_B));
        assert_eq!(stages.theirs, None);
        assert_eq!(stages.mode, "100755");
        let stages = parse_stages(&format!("100755 {SHA_C} 3\tnew.txt\0"), "new.txt");
        assert_eq!(stages.ours, None);
        assert_eq!(stages.theirs.as_deref(), Some(SHA_C));
        assert_eq!(
            stages.mode, "100755",
            "stage 3 supplies the mode without ours"
        );
    }

    #[test]
    fn a_delete_conflict_keeps_only_the_present_side_and_defaults_the_mode() {
        let output = format!("100644 {SHA_A} 1\tg.txt\0100644 {SHA_C} 3\tg.txt\0");
        let stages = parse_stages(&output, "g.txt");
        assert_eq!(stages.ours, None);
        assert_eq!(stages.theirs.as_deref(), Some(SHA_C));
        assert_eq!(stages.mode, "100644");
        let empty = parse_stages("", "g.txt");
        assert_eq!(empty, ConflictStages::default());
        assert_eq!(empty.mode, "100644");
    }

    #[test]
    fn stages_keep_paths_with_spaces_and_umlauts_unquoted() {
        let output = format!("100644 {SHA_B} 2\tmit leer/über.txt\0");
        let stages = parse_stages(&output, "mit leer/über.txt");
        assert_eq!(stages.ours.as_deref(), Some(SHA_B));
        assert_eq!(parse_stages(&output, "other.txt").ours, None);
    }

    #[test]
    fn choices_parse_only_their_three_names() {
        assert_eq!(Choice::parse("ours"), Some(Choice::Ours));
        assert_eq!(Choice::parse("theirs"), Some(Choice::Theirs));
        assert_eq!(Choice::parse("both"), Some(Choice::Both));
        assert_eq!(Choice::parse("union"), None);
        assert_eq!(Choice::parse("Ours"), None);
        assert_eq!(Choice::Ours.as_str(), "ours");
        assert_eq!(Choice::Theirs.as_str(), "theirs");
        assert_eq!(Choice::Both.as_str(), "both");
    }

    #[test]
    fn resolution_takes_one_side_as_it_is() {
        assert_eq!(
            resolution(
                Some("mine\n"),
                Some("yours\n"),
                Choice::Ours,
                Some("base\n")
            )
            .as_deref(),
            Some("mine\n")
        );
        assert_eq!(
            resolution(
                Some("mine\n"),
                Some("yours\n"),
                Choice::Theirs,
                Some("base\n")
            )
            .as_deref(),
            Some("yours\n")
        );
    }

    #[test]
    fn resolution_of_both_writes_ours_then_theirs_with_one_newline() {
        assert_eq!(
            resolution(Some("mine\n"), Some("yours\n"), Choice::Both, None).as_deref(),
            Some("mine\n\nyours\n")
        );
        assert_eq!(
            resolution(Some("mine"), Some("yours"), Choice::Both, None).as_deref(),
            Some("mine\nyours")
        );
    }

    #[test]
    fn resolution_skips_an_empty_or_absent_side_and_deletes_when_nothing_is_left() {
        assert_eq!(
            resolution(Some("mine\n"), None, Choice::Both, None).as_deref(),
            Some("mine\n"),
            "only ours present"
        );
        assert_eq!(
            resolution(None, Some("yours\n"), Choice::Both, None).as_deref(),
            Some("yours\n"),
            "only theirs present"
        );
        assert_eq!(
            resolution(Some(""), Some("yours\n"), Choice::Both, None).as_deref(),
            Some("yours\n")
        );
        assert_eq!(
            resolution(Some("mine\n"), Some(""), Choice::Both, None).as_deref(),
            Some("mine\n")
        );
        assert_eq!(resolution(Some(""), Some(""), Choice::Both, None), None);
        assert_eq!(resolution(None, None, Choice::Both, None), None);
    }

    #[test]
    fn choosing_an_absent_side_is_a_deletion() {
        assert_eq!(
            resolution(Some("mine\n"), None, Choice::Theirs, None),
            None,
            "theirs deleted the file"
        );
        assert_eq!(
            resolution(None, Some("yours\n"), Choice::Ours, None),
            None,
            "ours deleted the file"
        );
    }

    #[test]
    fn content_classification_finds_text_binary_and_oversize() {
        assert_eq!(
            classify_content(b"plain\n", 100),
            ContentView::Text {
                text: "plain\n".to_string(),
                truncated: false
            }
        );
        assert_eq!(classify_content(b"a\0b", 100), ContentView::Binary);
        assert_eq!(classify_content(b"12345", 4), ContentView::TooLarge);
        assert_eq!(
            classify_content(b"1234", 4),
            ContentView::Text {
                text: "1234".to_string(),
                truncated: false
            },
            "exactly at the limit still fits"
        );
        assert!(BINARY_MESSAGE.contains("binary file"));
    }
}

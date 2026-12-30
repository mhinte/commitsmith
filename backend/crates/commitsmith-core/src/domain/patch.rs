//! Builds a one-hunk patch from a diff for hunk/line staging.
//!
//! Selection works on the diff in the direction the index will move:
//! `git diff` for staging and `git diff --cached -R` for unstaging. The chosen
//! changed lines stay changed, unselected deletions become context and
//! unselected additions disappear. The result is applied with `git apply
//! --cached` (and no reverse flag).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchError {
    NoHunks,
    HunkOutOfRange,
    NoLines,
}

impl fmt::Display for PatchError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHunks => write!(out, "the diff has no hunks to stage"),
            Self::HunkOutOfRange => write!(out, "the selected hunk no longer exists"),
            Self::NoLines => write!(out, "select at least one changed line"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Context,
    Add,
    Del,
    Meta,
}

#[derive(Debug, Clone)]
struct Line {
    kind: Kind,
    text: String,
    old_no: Option<u32>,
    new_no: Option<u32>,
}

#[derive(Debug, Clone)]
struct Hunk {
    old_start: u32,
    new_start: u32,
    lines: Vec<Line>,
}

fn header_numbers(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let numbers = |part: &str| -> Option<(u32, u32)> {
        let (start, count) = match part.split_once(',') {
            Some((start, count)) => (start, count),
            None => (part, "1"),
        };
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (old_start, old_count) = numbers(old)?;
    let (new_start, new_count) = numbers(new)?;
    Some((old_start, old_count, new_start, new_count))
}

fn parse(diff: &str) -> Result<(Vec<String>, Vec<Hunk>), PatchError> {
    let mut header = Vec::new();
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut current: Option<Hunk> = None;
    let mut old_cursor = 0u32;
    let mut new_cursor = 0u32;
    for raw in diff.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(numbers) = header_numbers(line) {
            if let Some(hunk) = current.take() {
                hunks.push(hunk);
            }
            current = Some(Hunk {
                old_start: numbers.0,
                new_start: numbers.2,
                lines: Vec::new(),
            });
            old_cursor = numbers.0;
            new_cursor = numbers.2;
            continue;
        }
        let Some(hunk) = current.as_mut() else {
            header.push(line.to_string());
            continue;
        };
        let parsed = if line.starts_with('\\') {
            Some((Kind::Meta, line.to_string(), None, None))
        } else if let Some(text) = line.strip_prefix('+') {
            let new_no = Some(new_cursor);
            new_cursor += 1;
            Some((Kind::Add, text.to_string(), None, new_no))
        } else if let Some(text) = line.strip_prefix('-') {
            let old_no = Some(old_cursor);
            old_cursor += 1;
            Some((Kind::Del, text.to_string(), old_no, None))
        } else if let Some(text) = line.strip_prefix(' ') {
            let old_no = Some(old_cursor);
            let new_no = Some(new_cursor);
            old_cursor += 1;
            new_cursor += 1;
            Some((Kind::Context, text.to_string(), old_no, new_no))
        } else if line.is_empty() {
            continue;
        } else {
            // Anything else ends the hunk (for example a trailing signature).
            hunks.push(current.take().expect("current hunk"));
            header.push(line.to_string());
            continue;
        };
        if let Some((kind, text, old_no, new_no)) = parsed {
            hunk.lines.push(Line {
                kind,
                text,
                old_no,
                new_no,
            });
        }
    }
    if let Some(hunk) = current {
        hunks.push(hunk);
    }
    if hunks.is_empty() {
        return Err(PatchError::NoHunks);
    }
    Ok((header, hunks))
}

/// Translate line indexes of a forward diff (what the UI shows) into the
/// indexes of the reverse diff used for unstaging. A forward addition is a
/// deletion on the index side and vice versa; line numbers identify them.
pub fn reverse_selection(
    forward: &str,
    reverse: &str,
    hunk_index: usize,
    selected: &[usize],
) -> Result<Vec<usize>, PatchError> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    let (_, forward_hunks) = parse(forward)?;
    let (_, reverse_hunks) = parse(reverse)?;
    let forward_hunk = forward_hunks
        .get(hunk_index)
        .ok_or(PatchError::HunkOutOfRange)?;
    let reverse_hunk = reverse_hunks
        .get(hunk_index)
        .ok_or(PatchError::HunkOutOfRange)?;
    let mut out = Vec::new();
    for (index, line) in forward_hunk.lines.iter().enumerate() {
        if !selected.contains(&index) {
            continue;
        }
        let mapped = match line.kind {
            Kind::Add => line.new_no.and_then(|number| {
                reverse_hunk.lines.iter().position(|candidate| {
                    candidate.kind == Kind::Del && candidate.old_no == Some(number)
                })
            }),
            Kind::Del => line.old_no.and_then(|number| {
                reverse_hunk.lines.iter().position(|candidate| {
                    candidate.kind == Kind::Add && candidate.new_no == Some(number)
                })
            }),
            Kind::Context | Kind::Meta => None,
        };
        if let Some(position) = mapped {
            out.push(position);
        }
    }
    if out.is_empty() {
        return Err(PatchError::NoLines);
    }
    Ok(out)
}

/// Build the patch for one hunk. `selected` holds line indexes within the
/// hunk as the diff parser numbers them (including context and meta lines);
/// an empty list selects every changed line of the hunk.
pub fn selection_patch(
    diff: &str,
    hunk_index: usize,
    selected: &[usize],
) -> Result<String, PatchError> {
    let (header, hunks) = parse(diff)?;
    let hunk = hunks.get(hunk_index).ok_or(PatchError::HunkOutOfRange)?;
    let choose_all = selected.is_empty();
    let mut out_lines: Vec<String> = Vec::new();
    let mut old_cursor = hunk.old_start;
    let mut new_cursor = hunk.new_start;
    let mut out_old_start: Option<u32> = None;
    let mut out_new_start: Option<u32> = None;
    let mut changed = 0usize;
    let mut last_kept = false;

    for (index, line) in hunk.lines.iter().enumerate() {
        let picked = choose_all || selected.contains(&index);
        match line.kind {
            Kind::Meta => {
                if last_kept {
                    out_lines.push(line.text.clone());
                }
            }
            Kind::Context => {
                out_old_start.get_or_insert(old_cursor);
                out_new_start.get_or_insert(new_cursor);
                out_lines.push(format!(" {}", line.text));
                old_cursor += 1;
                new_cursor += 1;
                last_kept = true;
            }
            Kind::Add => {
                if picked {
                    out_old_start.get_or_insert(old_cursor);
                    out_new_start.get_or_insert(new_cursor);
                    out_lines.push(format!("+{}", line.text));
                    changed += 1;
                    last_kept = true;
                } else {
                    last_kept = false;
                }
                new_cursor += 1;
            }
            Kind::Del => {
                out_old_start.get_or_insert(old_cursor);
                out_new_start.get_or_insert(new_cursor);
                if picked {
                    out_lines.push(format!("-{}", line.text));
                    changed += 1;
                    last_kept = true;
                } else {
                    // Leave the old line in the index: keep it as context.
                    out_lines.push(format!(" {}", line.text));
                    new_cursor += 1;
                    last_kept = true;
                }
                old_cursor += 1;
            }
        }
    }
    if changed == 0 {
        return Err(PatchError::NoLines);
    }

    let old_count = out_lines
        .iter()
        .filter(|line| !line.starts_with('+') && !line.starts_with('\\'))
        .count() as u32;
    let new_count = out_lines
        .iter()
        .filter(|line| !line.starts_with('-') && !line.starts_with('\\'))
        .count() as u32;
    let old_start = out_old_start.unwrap_or(hunk.old_start);
    let new_start = out_new_start.unwrap_or(hunk.new_start);
    let mut patch = header.join("\n");
    patch.push('\n');
    patch.push_str(&format!(
        "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
    ));
    for line in out_lines {
        patch.push_str(&line);
        patch.push('\n');
    }
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,3 +1,4 @@\n a\n-b\n+B\n c\n+D\n";

    #[test]
    fn whole_hunk_keeps_every_change() {
        let patch = selection_patch(DIFF, 0, &[]).unwrap();
        assert!(patch.contains("@@ -1,3 +1,4 @@"), "{patch}");
        assert!(patch.contains("\n-b\n+B\n c\n+D\n"), "{patch}");
    }

    #[test]
    fn one_added_line_leaves_the_other_addition_out() {
        // hunk lines: 0 ' a', 1 '-b', 2 '+B', 3 ' c', 4 '+D'
        let patch = selection_patch(DIFF, 0, &[2]).unwrap();
        assert!(patch.contains("@@ -1,3 +1,4 @@"), "{patch}");
        // `-b` is unselected, so the old `b` stays as context.
        assert!(patch.contains("\n b\n+B\n c\n"), "{patch}");
        assert!(!patch.contains("+D"), "{patch}");
    }

    #[test]
    fn one_deleted_line_keeps_the_other_deletion_as_context() {
        // select only -b (line 1)
        let patch = selection_patch(DIFF, 0, &[1]).unwrap();
        assert!(patch.contains("@@ -1,3 +1,2 @@"), "{patch}");
        assert!(patch.contains("\n-b\n c\n"), "{patch}");
        // B and D were unselected additions and disappear.
        assert!(!patch.contains("\n+B\n"), "{patch}");
        assert!(!patch.contains("+D"), "{patch}");
    }

    #[test]
    fn refuses_missing_hunks_and_empty_selections() {
        assert_eq!(selection_patch("", 0, &[]), Err(PatchError::NoHunks));
        assert_eq!(
            selection_patch(DIFF, 4, &[]),
            Err(PatchError::HunkOutOfRange)
        );
        assert_eq!(selection_patch(DIFF, 0, &[0, 3]), Err(PatchError::NoLines));
    }

    #[test]
    fn keeps_hunk_header_context_suffix() {
        let diff =
            "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -10,2 +10,2 @@ fn main()\n-a\n+b\n c\n";
        let patch = selection_patch(diff, 0, &[1]).unwrap();
        // The old `a` stays as context, `+b` joins it: old 2 lines, new 3.
        assert!(patch.contains("@@ -10,2 +10,3 @@"), "{patch}");
        assert!(patch.contains(" a\n+b\n c\n"), "{patch}");
    }
}

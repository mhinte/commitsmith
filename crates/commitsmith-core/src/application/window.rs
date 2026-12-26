//! One rule for what a pane shows.
//!
//! Every pane scrolls by lines: `↑`/`↓` one line, `PgUp`/`PgDn` ten, `Home`/`End`
//! to the ends. A text pane (diff, details, release) moves its offset; a list
//! (branches, files, log, overlay) moves its selection and drags the offset
//! along only as far as the selection needs to stay in view. In both cases the
//! window is clamped to `total - height`: the last page is full (or the content
//! ends), never a blank tail.
//!
//! Only the ui knows how tall a pane is. It writes the heights into the app's
//! [`Viewport`] when it draws, and the key handlers read them from there.

use std::ops::Range;

/// How many rows each pane showed at the last draw.
///
/// The `*_hidden` flags record panes the last frame did not draw because the
/// terminal was too small; the key grammar skips them instead of moving the
/// focus somewhere nothing can be seen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub branches: usize,
    pub files: usize,
    pub log: usize,
    pub details: usize,
    pub release: usize,
    pub diff: usize,
    pub overlay: usize,
    pub compose_lower_hidden: bool,
    pub files_hidden: bool,
    pub history_split_hidden: bool,
    pub diff_hidden: bool,
}

/// The rows of `total` a pane of `height` rows shows, starting at `offset`
/// and clamped so the window never runs past the content.
pub fn window(total: usize, offset: usize, height: usize) -> Range<usize> {
    if height == 0 || total == 0 {
        return 0..0;
    }
    let start = offset.min(max_offset(total, height));
    start..(start + height).min(total)
}

/// The largest useful offset: past it the pane would show a blank tail.
pub fn max_offset(total: usize, height: usize) -> usize {
    total.saturating_sub(height)
}

/// Moves a text pane's offset by `delta` lines, clamped to `0..=max_offset`.
pub fn step(offset: usize, delta: isize, total: usize, height: usize) -> usize {
    let max = max_offset(total, height) as isize;
    (offset as isize + delta).clamp(0, max.max(0)) as usize
}

/// The offset that keeps `selected` inside a window of `height` rows, moving
/// as little as possible: the view scrolls on the line the selection leaves.
pub fn follow(offset: usize, selected: usize, height: usize) -> usize {
    if height == 0 {
        return offset;
    }
    if selected < offset {
        selected
    } else if selected >= offset + height {
        selected + 1 - height
    } else {
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::{follow, max_offset, step, window};

    #[test]
    fn the_window_never_runs_past_the_content() {
        assert_eq!(window(10, 0, 4), 0..4);
        assert_eq!(window(10, 7, 4), 6..10, "the last page is full");
        assert_eq!(window(10, 99, 4), 6..10, "an overscrolled offset clamps");
        assert_eq!(window(3, 0, 4), 0..3);
        assert_eq!(window(0, 0, 4), 0..0);
        assert_eq!(window(10, 0, 0), 0..0);
    }

    #[test]
    fn stepping_clamps_between_the_ends() {
        assert_eq!(max_offset(10, 4), 6);
        assert_eq!(step(0, -1, 10, 4), 0);
        assert_eq!(step(6, 1, 10, 4), 6, "no blank tail past the end");
        assert_eq!(step(0, 10, 10, 4), 6);
        assert_eq!(step(6, -10, 10, 4), 0);
        assert_eq!(step(0, 1, 0, 4), 0);
        assert_eq!(step(0, 1, 3, 4), 0, "the whole content fits");
    }

    #[test]
    fn following_moves_only_when_the_selection_leaves_the_window() {
        assert_eq!(follow(0, 2, 4), 0, "inside: the view stays");
        assert_eq!(follow(0, 4, 4), 1, "one past the bottom: one line");
        assert_eq!(follow(1, 3, 4), 1, "inside again: the view stays");
        assert_eq!(follow(5, 5, 4), 5);
        assert_eq!(follow(5, 4, 4), 4, "one above the top scrolls to it");
        assert_eq!(follow(2, 0, 0), 2, "no height yet: nothing to follow");
    }
}

# Slice 4 — night shift after Marc's questions (26.12.)

Two things Marc raised after the first build of slice 4:

## One scroll contract for every pane

His rule: *die grundsätzliche Logik für Anzeigen im Pane sollte überall identisch sein* —
if release scrolls by lines, every other scroll does too.

- `application/window.rs` is now the one rule: `window(total, offset, height) -> Range`,
  `max_offset`, `step(offset, delta, total, height)`, `follow(offset, selected, height)` and
  a `Viewport` (the inner heights of every pane).
- `↑↓` one line, `PgUp`/`PgDn` ten, `Home`/`End` to the ends — in every pane, lists
  included (branches, files, log, overlay and the three text panes).
- Text panes (diff, details, release) hold an offset that clamps to `0..=total − height`:
  the last page is full, never a blank tail. Lists hold an offset that follows the
  selection and moves only when the selection would leave the window (`follow`).
- The ui knows the heights. `draw` now takes `&mut App` and writes the heights into
  `app.viewport_mut()`; the key handlers read `app.viewport()`.
- The details pane became a focus stop (`History` stops: Sidebar, Log, Details, Release)
  and scrolls like the release pane; picking another log commit puts it back to the top.
  Details no longer wraps — one line is one row, as in the release and diff panes.

## Release basis

His rule: *Tags als Option, aber auch Branch* — no tags everywhere, and multi-tool repos.

- `Basis` gained `Auto` (the default while the first plan loads). `build_plan` resolves it:
  a version tag reachable from `HEAD` → `Tag`; else a base branch other than `HEAD` →
  `Branch`; else `Recent(20)`. `b` cycles Tag → Branch → last 20 → last 50 → Tag.
- `git::version_tags(root, prefix)` takes only tags merged into `HEAD` and only tags that
  name a version. `domain::release::version_of_tag` accepts `v1.2.3`, `1.2.3` and
  `tool-a-v1.2.3` (the part after the last `-`/`/`), rejects `nightly` and `-rc1`;
  `ReleasePlan::build`/`latest_tag` use it, so a prefixed tag carries its version.
- Config: `release_tag_prefix` (family selector, e.g. `tool-a-`) and
  `release_base_branch` (overrides main/master/origin/main/origin/master).
- An empty plan is not exported: the release pane shows `nothing new in this window`, `e`
  answers `nothing to export · nothing new in this window`.
- `Effect::Plan` carries `tag_prefix`; `set_plan(plan, resolved, note)` stores the resolved
  basis when the app was still on `Auto`.

## After the slice-4 review

- `Branch` is only a window when the base is really behind `HEAD`
  (`git::branch_window_exists`: merge-base with `HEAD` differs from `HEAD`), so
  `release_base_branch = "origin/main"` while on local `main` (or a typo) falls through
  to `Recent(20)` instead of an empty plan.
- `PastCommit.breaking` keeps what `clean_body` would strip: `git::parse_log` parses the
  whole message and notes a `!` in the header too. `is_breaking` reads the flag,
  `header()` renders the `!`, so bump and `### Breaking changes` come out right.
- `Tag` and `Branch` windows are not capped by `history_depth`: `git::log` takes
  `Option<usize>`, `None` reads the whole range. Only `Recent(n)` keeps its count.
  `build_plan(root, basis, base, tag_prefix)` lost the `depth` argument.
- `version_of_tag` cuts a tool prefix only at a `/` or a `-v` boundary.
- Drawing a too-small frame clears the `Viewport`; the details body says
  `… N more lines` when cut at 12; the unused `step` helpers on the lists are gone.
- `Application` keeps `marks: HashMap` and builds the padded `log_rows` once in
  `set_history`; `detail_lines` title counts come from `log_issues`, a merge says
  `details · merge`.

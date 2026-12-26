# commitsmith V2 — Slice 3 (Branches, Staging, Diff) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development, task by task. Steps use checkboxes.

**Goal:** Der Bereich `branches` lebt: Branch-Liste mit Sync-Marken, Checkout und Anlegen; Staging-Liste aus `git status --porcelain=v1 -z` (inkl. Rename-Origin); Diff-Pane (`v`/`Enter`), stagen/unstagen (`space`/`r`).

**Architecture:** Reine Parser und Typen (`FileState`, `ChangedFile`, `BranchInfo`, `BranchOverview`, `parse_*`) kommen nach `domain::workspace` (portiert aus V1 `git_cli.rs`/`domain/ports.rs`). `infrastructure::git` bekommt die Lese-/Schreibaufrufe. `App` hält `BranchList`, `Staging`, `DiffPane`, neue Fokus-Stops und eine **Effect-Warteschlange**; gelesen wird in `main`/`cli`, nie in der Application. `ui::run` nimmt einen Executor entgegen, der nach jedem Effekt die Daten neu lädt.

**Spec:** `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (Scheibe 3, Bedienmodell, „Was aus V1 mitkommt").
**V1-Vorlagen (`v0.37.0`):** `src/infrastructure/git_cli.rs` (`parse_status`, `parse_branch_overview`, `parse_track`, `for-each-ref`, `status`, `diff`, `stage/unstage/checkout/create_branch`), `src/domain/ports.rs` (`FileState`, `ChangedFile`, `BranchInfo`, `BranchOverview`), `src/application/staging.rs` (Auswahl, Diff-Offset), `src/ui/staging.rs` (Zeilen).

## Global Constraints

- Gate je Task bare: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet`.
- `src/domain` pur (kein `std::process`/`std::fs`/`ratatui`); git nur über `infrastructure::process`.
- Fokus-Stops: Commit wie bisher; Branches `[Sidebar, Branches, Files]` (+ `Diff` nur solange die Pane offen ist); History `[Sidebar]`.
- Tasten in Branches: `↑↓` Auswahl, `Enter` Hauptaktion (Branch: checkout; Datei: Diff — bzw. `v`), `space` stagen, `r` unstagen, `n` neuer Branch, `PgUp`/`PgDn` im Diff, `Esc` eine Ebene zurück (`Diff` → Dateien → Sidebar → beenden). Text nur im New-Branch-Feld.
- Keine Modifier; ein Buchstabe = Befehl nur außerhalb von Textfeldern.
- Keine destructive Aktion in dieser Scheibe (`x`/`z`/`Z` bleiben später).
- Commits: Conventional Commits, Englisch, Subjekt ≤ 50 (max 72); ein Commit pro Task.

## Review Focus

1. Pfade mit Leerzeichen/Umlauten/Umbenennung: `status -z`, `add -A -- old new`, `reset -q -- old new`; nichts darf `pathspec did not match` werfen. (Task 1, 2)
2. Leeres Repo ohne HEAD: `unstage` nutzt `rm --cached` (`restore --staged` scheitert dort wirklich); `for-each-ref` ohne Branches → leere Liste, kein Panic. (Task 2)
3. Remote-Zeile checkt mit Kurzname aus (`origin/feature` → `checkout feature`), lokale Zeile mit ihrem Namen; die Kopfzeile wird nicht ausgecheckt. (Task 4)
4. `Esc`/`v` schließt den Diff zuerst, beendet nie das Programm; `Tab` im offenen Diff geht weiter zu Sidebar. (Task 4)
5. Fehler (checkout blockiert, nichts zu stagen) landen als Meldung im Footer und leeren die Listen nicht. (Task 6, 8)
6. `space`/`r` auf der falschen Zeile tun nichts (nichts zu stagen / nichts zu unstagen) und schreiben kein `git`. (Task 4)

---

### Task 1: Domain — `workspace` (Typen + Parser)

**Files:** Create `src/domain/workspace.rs`; Modify `src/domain/mod.rs` (`pub mod workspace;`).

**Interfaces:**
- `pub enum FileState { Modified, Added, Deleted, Renamed, Copied, Untracked, Conflict }` mit `code(self) -> char` (`M A D R C ? U`)
- `pub struct ChangedFile { path: String, origin: Option<String>, index: Option<FileState>, worktree: Option<FileState> }` mit `new`, `with_origin`, `paths() -> Vec<&str>`, `label() -> String` (`old → new`), `is_staged()`, `is_unstaged()`
- `pub struct BranchInfo { name, is_head, is_remote, upstream }` mit `checkout_name(&self) -> String` (remote: `name.split_once('/')` → Rest, sonst `name`)
- `pub struct BranchOverview { branches: Vec<BranchInfo>, sync: Vec<(String, usize, usize)> }` (Default) mit `sync_of(&self, name: &str) -> Option<(usize, usize)>`
- `pub fn parse_status(output: &str) -> Vec<ChangedFile>` (byte-identisch aus V1, sortiert nach Pfad)
- `pub fn parse_branch_overview(output: &str) -> BranchOverview` (V1; `…/HEAD` überspringen, `[gone]`/leer = kein Sync)
- `pub fn parse_track(track: &str) -> (usize, usize)`

**Steps:**
- [ ] Tests (in `workspace.rs`): `status_with_space_and_umlaut_keeps_the_path_unquoted`, `a_rename_parses_both_paths` (Record `R  new\0old\0` → `origin == Some("old")`, `paths() == [old, new]`, `label() == "old → new"`), `untracked_is_not_staged` (`?? x` → index None, worktree Untracked), `a_staged_deletion_has_no_worktree_state`, `the_list_is_sorted_by_path`,
  `branches_carry_head_and_upstream`, `a_remote_row_checks_out_by_its_short_name` (`origin/feature` → `feature`), `the_symbolic_head_row_is_skipped`, `track_parses_ahead_behind_and_gone`, `sync_is_empty_without_an_upstream`.
- [ ] Copy V1 bodies (`parse_status`, `parse_branch_overview`, `parse_track`, types from `ports.rs`); drop the `local()` constructor.
- [ ] Gate, Commit: `feat(domain): parse git status and branch overview`.

---

### Task 2: Infrastructure — Branches, Status, Diff, Schreibaktionen

**Files:** Modify `src/infrastructure/git.rs`.

**Interfaces:**
- `pub fn branches(root: &Path) -> BranchOverview` (`for-each-ref --format=%(refname)%00%(refname:short)%00%(HEAD)%00%(upstream:short)%00%(upstream:track) refs/heads refs/remotes`; Fehler → Default)
- `pub fn changes(root: &Path) -> Vec<ChangedFile>` (`status --porcelain=v1 -z --untracked-files=all`)
- `pub fn diff_for(root: &Path, path: &str, staged: bool) -> String` (`diff [--cached] --no-color --no-ext-diff -- <path>`; Fehler → leer)
- `pub fn checkout(root: &Path, name: &str) -> Result<(), GitError>` (`checkout <name>`)
- `pub fn create_branch(root: &Path, name: &str) -> Result<(), GitError>` (`checkout -b <name>`)
- `pub fn stage(root: &Path, paths: &[String]) -> Result<(), GitError>` (`add -A -- <paths>`)
- `pub fn unstage(root: &Path, paths: &[String]) -> Result<(), GitError>` (`reset -q -- <paths>` mit HEAD, sonst `rm --cached -r -q -- <paths>`)

**Steps:**
- [ ] Tests (Temp-Repo-Helfer `repository`/`git`/`commit_named` gibt es):
  `branches_lists_local_and_remote_with_sync` (zwei Branches, einer mit upstream? ohne Remote: head + upstream None, sync leer),
  `changes_sees_modified_untracked_and_renamed` (Datei ändern, neue Datei, `git mv` → drei Einträge, Rename mit origin),
  `stage_and_unstage_round_trip_for_a_rename` (`stage(paths)` → gestaged; `unstage(paths)` → wieder untracked-Anteil wie vorher; Status zeigt beide Pfade),
  `unstage_works_without_a_head` (init ohne Commit, `add`, `unstage` → Datei unstaged),
  `diff_for_shows_the_change_staged_and_unstaged` (`+` Zeile im Text, `--cached` Version getrennt),
  `checkout_and_create_branch_switch_the_head` (`create_branch("feat/x")` → `open().branch == "feat/x"`; `checkout("main")`).
- [ ] Gate, Commit: `feat(git): read branches, changes and diffs and write index changes`.

---

### Task 3: Application — Zustand, Stops, Effekte

**Files:** Create `src/application/workspace.rs`; Modify `src/application/mod.rs`.

**Interfaces:**
- `pub struct BranchList { pub branches: Vec<BranchInfo>, pub sync: Vec<(String, usize, usize)>, pub selected: usize }` mit `new(BranchOverview)`, `step(isize)` (geklemmt), `selected() -> Option<&BranchInfo>`, `set(BranchOverview)` (Auswahl auf den Branch mit gleichem Namen halten, sonst klemmen)
- `pub struct Staging { pub files: Vec<ChangedFile>, pub selected: usize }` mit `step(isize)`, `selected() -> Option<&ChangedFile>`, `set(Vec<ChangedFile>)` (Auswahl per Pfad halten)
- `pub struct DiffPane { pub path: String, pub staged: bool, pub lines: Vec<String>, pub offset: usize }`
- `pub enum Focus { Sidebar, Field(Field), Reuse, Checks, Branches, Files, Diff }`
- `pub enum Effect { Refresh, Checkout(String), CreateBranch(String), Stage(Vec<String>), Unstage(Vec<String>), LoadDiff { path: String, staged: bool } }`
- `App`: Felder `branch_list: BranchList`, `staging: Staging`, `diff: Option<DiffPane>`, `message: Option<String>`, `new_branch: Option<NewBranch>`, `effects: VecDeque<Effect>`; Setter `set_branches(BranchOverview)`, `set_files(Vec<ChangedFile>)`, `set_diff(path, staged, text)`, `set_message(String)`, `set_branch(String)` (aktualisiert `repo.branch`, seedet Typ/Footer neu), `close_diff()`; Getter `branches()`, `staging()`, `diff()`, `message()`, `new_branch()`, `take_effect() -> Option<Effect>`; `branch_rows() -> Vec<String>`, `file_rows() -> Vec<String>`.

`stops()` wird `Vec<Focus>`: Commit wie bisher, `Branches` = `[Sidebar, Branches, Files]` (+ `Diff` wenn `diff.is_some()`), History = `[Sidebar]`.

- [ ] Tests: `the_branch_section_has_three_stops_and_a_fourth_with_a_diff`, `tab_cycles_to_the_files_and_back_to_the_sidebar`, `moving_the_selection_keeps_it_inside_the_list`, `a_reload_keeps_the_selected_path`, `selecting_the_branches_section_asks_for_a_refresh` (Down → Branches: `take_effect() == Some(Refresh)`), `set_branch_reseeds_the_form` (branch `feature/ABC-12` → Type feat, Footer `Refs ABC-12`), `branch_rows_mark_the_head_and_show_ahead_behind` (`● main ↑2 ↓1`, remote `  origin/x`), `file_rows_show_state_and_rename` (` M a.txt`, `R  old → new`, `?? new.txt`).
- [ ] Gate, Commit: `feat(app): hold the branche and file lists and ask for refreshes`.

---

### Task 4: Application — Tasten für Branches, Dateien, Diff

**Files:** Modify `src/application/mod.rs`, `src/application/tests.rs`.

**Behavior:**
- Sidebar: `Enter` bei `Branches` → `Focus::Branches`; `Down`/`Up` auf `Branches` → `Effect::Refresh` + `close_diff()`.
- `Focus::Branches`: `↑↓` step; `Enter` auf lokaler Nicht-Kopf-Zeile → `Effect::Checkout(name)`; Remote → `Effect::Checkout(checkout_name())`; Kopfzeile → nichts; `n` → New-Branch-Feld (Task 5); `Esc` → Sidebar.
- `Focus::Files`: `↑↓` step; `Enter`/`v` → `Effect::LoadDiff { path, staged: is_staged }` (nur wenn Datei ein Diff hat); `space` → `Effect::Stage(paths)` nur wenn `worktree.is_some()` (bzw. untracked); `r` → `Effect::Unstage(paths)` nur wenn `is_staged()`; `Esc` → Sidebar.
- `Focus::Diff`: `↑↓` Offset ∓1 (0..=len-1), `PgUp`/`PgDn` ±10; `Esc`/`v` → `close_diff()` (Fokus `Files`); alles andere ignoriert.
- `message` wird bei jedem Tastendruck geleert.

- [ ] Tests: `enter_on_a_local_branch_checks_it_out`, `enter_on_the_head_does_nothing`, `enter_on_a_remote_branch_checks_out_its_short_name`, `space_stages_only_when_there_is_worktree_change`, `r_unstages_only_a_staged_file`, `v_opens_the_diff_for_the_selected_file`, `the_diff_scrolls_and_clamps`, `esc_closes_the_diff_before_it_leaves_the_section`, `v_closes_the_diff_from_inside`, `a_new_key_clears_the_message`.
- [ ] Gate, Commit: `feat(app): stage, unstage, checkout and scroll the diff`.

---

### Task 5: Application — neuer Branch (Eingabezeile)

**Files:** Modify `src/application/mod.rs`, `tests.rs`.

**Interfaces:** `pub struct NewBranch { pub text: String, pub cursor: usize }` (chars); `App::new_branch()`, `handle_new_branch_key`: `Char` ohne CONTROL/ALT insert, `Backspace`/`Delete`, `Left`/`Right`, `Home`/`End`, `Enter` (getrimmt nicht leer) → `Effect::CreateBranch(name)` + Feld schließen, `Esc` → schließen; `Tab` ignoriert.

- [ ] Tests: `n_opens_the_new_branch_field`, `typing_and_backspace_edit_the_name`, `enter_creates_the_branch_and_closes_the_field`, `an_empty_name_creates_nothing`, `esc_closes_the_field_and_keeps_the_focus`.
- [ ] Gate, Commit: `feat(app): create a branch from a typed name`.

---

### Task 6: CLI — Effekte ausführen, Listen auffrischen

**Files:** Modify `src/cli/mod.rs` (`perform(app, effect, root)`), `src/ui/mod.rs` (`run(terminal, app, executor: &mut dyn FnMut(&mut App, Effect))`), `src/main.rs` (`ui::run(&mut terminal, &mut app, &mut executor)`, Startdaten setzen: `set_branches`, `set_files`).

**Interfaces:** `cli::perform(app: &mut App, effect: Effect, root: &Path)`:
`LoadDiff` → `git::diff_for` + `app.set_diff`; alle anderen → Aktion ausführen (`Checkout`, `CreateBranch`, `Stage`, `Unstage`), Fehler → `app.set_message(error.to_string())`, dann `set_branches(git::branches(root))`, `set_files(git::changes(root))`, `app.close_diff()`, `git::open(root)` → `app.set_branch(...)`.

`ui::run`: nach jedem Tastendruck `while let Some(effect) = app.take_effect() { executor(app, effect) }`; Effekte auch vor dem ersten Draw abarbeiten.

- [ ] Tests in `src/cli/mod.rs` (Temp-Repo): `performing_a_stage_refreshes_the_file_list`, `performing_a_failed_unstage_leaves_a_message`, `performing_a_checkout_refreshes_the_branch_and_reseeds`, `loading_a_diff_fills_the_pane`.
- [ ] Gate, Commit: `feat(cli): perform the app's git effects and refresh`.

---

### Task 7: UI — Branches, Dateien, Diff zeichnen

**Files:** Modify `src/ui/mod.rs` (`draw` verzweigt `Section::Branches` → `draw_branches`), `tests.rs`.

**Layout:** horizontal `[Percentage(38), Min(0)]`: links Branch-Block (`branches`, Zeilen aus `app.branch_rows()`, Auswahl `▸ `, Fokus-Rahmen bei `Focus::Branches`); rechts vertikal: Datei-Block (`files · {n} staged`, Zeilen aus `app.file_rows()`, Auswahl, Fokus bei `Focus::Files`, sonst füllend) und — wenn `app.diff()` — Diff-Block (`diff · {path}` + ` (staged)` wenn staged, fokussiert bei `Focus::Diff`), split 50/50; Zeilen gefenstert nach Auswahl/Offset (`selected.saturating_sub(h-1)`), Diff-Zeilen gefärbt (`+` ok, `-` bad, `@@` accent, sonst hint). `message` erscheint in der Footer-Mitte (links Branch, dann eine Lücke, dann Meldung in `warn`, sonst wie bisher rechts die Hints).

- [ ] Tests: `the_branches_section_shows_branches_and_files` (`branches`, `files`, `● main`, ` M a.txt`), `a_diff_pane_opens_below_the_files` (set_diff → `diff · a.txt`, `+` Zeile), `the_files_list_scrolls_to_keep_the_selection`, `the_diff_pane_takes_the_focus_style`, `a_message_appears_in_the_footer`, `a_tiny_terminal_keeps_only_the_size_message` (mit geöffnetem Diff).
- [ ] Gate, Commit: `feat(ui): draw the branches, the files and the diff`.

---

### Task 8: UI — New-Branch-Box und Footer-Hinweise

**Files:** Modify `src/ui/mod.rs` (`draw_new_branch`, `key_hints` in `application/mod.rs`), `tests.rs`.

**Interfaces:** zentrierte Box ` new branch ` (Breite `min(area-8, 48)`, Höhe 3), Text mit Cursor (`frame.set_cursor_position`); `key_hints()`: `Focus::Branches` → `↑↓ pick · Enter checkout · n new · Esc back`; `Focus::Files` → `↑↓ pick · Enter diff · space stage · r unstage · Esc back`; `Focus::Diff` → `↑↓ scroll · Esc close`; New-Branch-Feld offen → `Enter create · Esc cancel`.

- [ ] Tests: `the_new_branch_box_shows_the_typed_name`, `the_new_branch_box_places_the_cursor`, `the_footer_names_the_keys_of_the_branches_and_files`.
- [ ] Gate, Commit: `feat(ui): draw the new branch box and its keys`.

---

## Danach

- Plan abhaken; Branch `feat/slice-3-branches`, PR, CI, squash-merge, Branch löschen; frischer Reviewer (wie Scheibe 1/2).
- Offen für später: Sidebar-Live-Zustand, Diff-Scrollbarkeit über umbrochene Zeilen (row-basiert wie V1 `domain::scroll`), `f`/`M`/`d`/`x`/`z`/`Z`, Branch-Wizard (Typ/Ticket/Slug), Confirm bei destruktiven Aktionen.

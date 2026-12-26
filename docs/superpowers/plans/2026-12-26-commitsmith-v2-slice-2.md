# commitsmith V2 — Slice 2 (Composer) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Der Composer funktioniert: sechs Felder mit Fokus-Modell, Typ- und Scope-Picker, `reuse`-Liste, Live-Vorschau, Prüf-Pane mit Validierung + Reparatur, `Enter: commit` → `git commit -m` (bzw. ohne `--commit` die Nachricht auf stdout).

**Architecture:** Die Domain bekommt die zwei fehlenden Regeln (`PastCommit::reused`, `clean_body`). Die Infrastruktur liest die letzten Commits einmal über `git log`. Die Application hält `Field`, `Form` (Bearbeitung, aus V1 portiert), `Overlay` (Picker/Reuse) und `App` (Fokus-Stops, Tasten, Abschluss). Die UI zeichnet Formular, Vorschau, Prüf-Pane und Overlays; `src/cli/mod.rs` führt den Abschluss aus (stdout oder `git commit`).

**Tech Stack:** wie Scheibe 1 (Rust edition 2024, ratatui 0.30, serde/toml, **kein** `gix`, keine Modifier-Tasten).

**Spec:** `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (Bedienmodell, Scheibe 2)

**V1-Vorlagen (Tag `v0.37.0`, `/opt/data/repos/commitsmith`):** `src/application/form.rs` (Bearbeitung),
`src/ui/form.rs` (Feldzeilen, Cursor, Wrap), `src/infrastructure/gix_repo.rs` (`clean_body`),
`src/cli/composer.rs` (`git_commit`), `src/application/mod.rs` (`Field`, `Picker`).

## Global Constraints

- Gate je Task, bar und nicht verkettet: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet`.
- `src/domain` pur (Architekturtest aus Scheibe 1); `src/application` nennt kein `ratatui`/`crossterm`; git nur über `infrastructure::process`.
- Keine `Ctrl`-/`Alt`-Chords. `Tab`/`Shift+Tab` wechselt den Fokus, `Enter` aktiviert, `Esc` geht zurück, tippen tippt.
- Fokus-Stops im Bereich `commit`: Sidebar → `Field::Type` → `Scope` → `Subject` → `Body` → `Footer` → `Breaking` → `Reuse` → `Checks` → Sidebar. `preview` ist nicht fokussierbar.
- `Field`-Reihenfolge exakt: type, scope, subject, body, footer, breaking (V1 hatte breaking vor footer).
- Kein Auto-Abschluss bei Fehlern; Warnungen blockieren nicht.
- Commits: Conventional Commits, Englisch, Subjekt möglichst ≤ 50, höchstens 72 Zeichen; ein Commit pro Task.

## Zwei Produktentscheidungen (im Plan fixiert, in der Übergabe an Marc genannt)

1. **Modus wie V1:** `--commit`/`-c` → `Enter` im Prüf-Pane führt `git commit -m` aus. Ohne Flag → die
   Nachricht geht auf stdout, Hinweis auf stderr, Exit 0. Der Prüf-Pane-Text heißt entsprechend
   `Enter: commit` bzw. `Enter: write` (`App::prompt`).
2. **Reparatur beim Abschluss:** `Enter` im Prüf-Pane rendert die Nachricht, lässt
   `domain::repair::repair` laufen und schreibt das Ergebnis (nur wenn es parst) zurück in die Form
   (`commit::parse`), mit `fixed: …`-Zeilen im Prüf-Pane. Erst danach entscheidet die Validierung.

## Review Focus

1. `Esc` beendet nie direkt: Overlay schließen → Feld verlassen → Sidebar; nur `Esc` auf der Sidebar beendet. (Task 6, 5)
2. Tippen im Feld ist Text; im Typ-Feld ändert nichts den Typ außer Picker und `←`/`→`. (Task 5)
3. Multibyte: `ü`, `ß`, Emoji werden als Zeichen eingefügt/gelöscht, der Cursor zählt Zeichen. (Task 3, 8)
4. Abschluss mit Fehler blockiert und springt ins erste Fehlerfeld; nur Warnungen blockieren nicht. (Task 7)
5. `--commit`-Fehler: Vortext + git-Ausgabe + Nachricht erneut + Exit ≠ 0; ohne Flag: stdout, Exit 0. (Task 10)
6. Overlay/zu kleines Terminal: unter 60×20 weiterhin nur `terminal too small`, kein Panic. (Task 9)
7. `reuse` eines „plain“-Commits leert den Typ (Validierungsfehler), leert Breaking, setzt Scope/Body neu, seedet Footer neu. (Task 1, 6)
8. `history_depth` 500: Reuse-Liste scrollt mit der Auswahl mit, der markierte Eintrag ist sichtbar. (Task 6, 9)

---

### Task 1: Domain — `PastCommit::reused` und `clean_body`

**Files:**
- Modify: `src/domain/history.rs` (add `use crate::domain::commit::Commit;`, `impl PastCommit { pub fn reused(&self) -> Commit }`, `pub fn clean_body(&str) -> String`, privates `is_footer_line`)
- Modify: `src/domain/history.rs` Tests

**Interfaces:**
- Produces: `history::PastCommit::reused(&self) -> commit::Commit`; `history::clean_body(&str) -> String`.

- [x] **Step 1: Tests zuerst (in `mod tests` von `history.rs`)**

```rust
#[test]
fn reusing_a_commit_keeps_what_it_had_and_clears_the_rest() {
    let past = PastCommit {
        kind: Some("feat".into()), scope: Some("api".into()),
        summary: "speed up the diff walk".into(), body: "walk once".into(),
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
    let past = PastCommit { kind: None, scope: None, summary: "wip".into(), ..Default::default() };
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
```

`PastCommit` leitet `Default` ab, die Tests können also fehlende Felder mit `..Default::default()` auffüllen.

- [x] **Step 2: rot sehen** — `cargo test --quiet` → FAIL (Methoden fehlen).

- [x] **Step 3: Implementieren**

`reused`: `Commit { kind: kind.clone().unwrap_or_default(), scope: scope.clone().unwrap_or_default(), subject: summary.clone(), body: body.clone(), footer: String::new(), breaking: String::new() }` (Feldnamen aus `domain/commit.rs` übernehmen).
`clean_body`/`is_footer_line`: wortgleich aus V1 `src/infrastructure/gix_repo.rs` (Zeilen 242–288) übernehmen.

- [x] **Step 4: Gate, Commit** — `test(domain): reuse a past commit and clean its body`

---

### Task 2: Infrastruktur — letzte Commits über `git log`

**Files:**
- Modify: `src/infrastructure/git.rs` (add `pub fn recent_commits(root: &Path, limit: usize) -> Vec<PastCommit>` + `fn parse_log(&str) -> Vec<PastCommit>`)
- Tests in `git.rs` (Temp-Repo-Helfer `repository`/`scratch` gibt es schon)

**Interfaces:**
- Produces: `git::recent_commits(&Path, usize) -> Vec<PastCommit>`; `git::parse_log(&str) -> Vec<PastCommit>` (pur, testbar).

- [x] **Step 1: Tests**

```rust
#[test]
fn recent_commits_reads_kind_scope_body_and_merge() {
    let dir = repository("log");
    commit_named(&dir, "a.txt", "feat(api): speed up the diff walk", "walk once\n\nRefs: ABC-12");
    commit_named(&dir, "b.txt", "wip: half done", "");
    git(&dir, &["checkout", "-q", "-b", "side"]).unwrap();
    commit_named(&dir, "c.txt", "fix: side", "");
    git(&dir, &["checkout", "-q", "main"]).unwrap();
    commit_named(&dir, "d.txt", "docs: main", "");
    git(&dir, &["merge", "-q", "--no-ff", "side", "-m", "Merge branch 'side'"]).unwrap();

    let log = recent_commits(&dir, 10);
    assert_eq!(log.len(), 4);
    let merge = &log[0];
    assert!(merge.merge);
    let feat = log.iter().find(|c| c.summary == "speed up the diff walk").unwrap();
    assert_eq!(feat.kind.as_deref(), Some("feat"));
    assert_eq!(feat.scope.as_deref(), Some("api"));
    assert_eq!(feat.body, "walk once", "the footer line is not body");
    let wip = log.iter().find(|c| c.summary.starts_with("wip")).unwrap();
    assert_eq!(wip.kind, None);
    assert!(log.iter().all(|c| c.short_id.len() == 7 && c.id.starts_with(&c.short_id)));
}

#[test]
fn recent_commits_respects_the_limit_and_survives_an_unborn_repo() {
    let empty = repository("log-empty");
    assert!(recent_commits(&empty, 10).is_empty());
}
```

`commit_named(dir, file, subject, body)`: schreibt `file`, `git add`, `git commit -q -m subject [-m body]`.

- [x] **Step 2: rot sehen**, dann Implementieren:

```
git log -n <limit> --no-color --date=short -z? nein: --format=%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f%P%x1f%b%x1e
```
Sätze an `\x1e` trennen (letztes ist leer), Felder an `\x1f`; `summary` roh = Feld 5; `let parsed = commit::parse(summary)`:
header_ok → `kind = Some(parsed.commit.kind)`, `scope = Some(scope).filter(|s| !s.is_empty())`, `summary = parsed.commit.subject`; sonst `(None, None, roh)`.
`merge = parents.split_whitespace().count() > 1`; `body = history::clean_body(&body)`. Fehler/leerer Repo → `Vec::new()`.

- [x] **Step 3: Test grün, Gate, Commit** — `feat(git): read the recent commits for reuse`

---

### Task 3: Application — `Field`, `Form`, neues `Focus`

**Files:**
- Create: `src/application/form.rs`
- Modify: `src/application/mod.rs` (`Field`, `Focus { Sidebar, Field(Field), Reuse, Checks }`, `stops()`, `step_focus()`; `Focus::Content` fällt weg)
- Modify: `src/application/tests.rs` (Tests aus Scheibe 1 auf das neue `Focus` umstellen)

**Interfaces:**
- Produces:
  - `pub enum Field { Type, Scope, Subject, Body, Footer, Breaking }` mit `ALL`, `label()`, `hint()`, `multiline()`, `from_name(&str) -> Option<Field>`
  - `pub struct Form { commit, cursors, type_touched, footer_seed }` mit `with_kind(String)`, `commit() -> &Commit`, `value(Field) -> &str`, `cursor(Field) -> usize`, `insert(Field, char) -> bool`, `backspace(Field) -> bool`, `delete(Field) -> bool`, `move_cursor(Field, isize)`, `home(Field)`, `end(Field)`, `line_move(Field, isize) -> bool`, `cycle_type(&[String], bool) -> bool`, `set(Field, String)`, `load(Commit)`
  - `App::stops(&self) -> &'static [Focus]` (privat), `App::step_focus(&mut self, forward: bool)`

- [x] **Step 1: `Field`-Tests (in `application/tests.rs`)** — Reihenfolge, Labels, `multiline` nur Body/Footer/Breaking, `from_name("subject") == Some(Field::Subject)`, `from_name("header") == None`.
- [x] **Step 2: Form-Tests (in `form.rs` `mod tests`, aus V1 `application/form.rs` übernehmen und auf `field`-Parameter umstellen):**
  `the_type_is_a_choice_and_takes_no_text`, `typing_lands_at_the_cursor_and_backspace_takes_it_back`,
  `delete_takes_the_character_at_the_cursor_and_stops_at_the_end`, `home_and_end_stay_on_the_current_line`,
  `line_move_walks_lines_in_a_multiline_field`, `cycling_the_type_stops_and_answers_when_there_is_no_list`,
  `cursor_counts_characters_not_bytes` (insert `ü`, `ß`, `😀`; `cursor == 3`; backspace removes the emoji),
  `set_puts_the_cursor_at_the_end`, `load_replaces_every_field`.
- [x] **Step 3: Focus-Tests:** Stop-Reihenfolge für `Section::Commit` = `[Sidebar, Field(Type), Field(Scope), Field(Subject), Field(Body), Field(Footer), Field(Breaking), Reuse, Checks]`; `Section::Branches` = `[Sidebar]`; `step_focus(true)` läuft die Liste herum, `step_focus(false)` rückwärts.
- [x] **Step 4: Implementieren, Scheibe-1-Tests anpassen** (`focus()` heisst jetzt `Focus::Sidebar` / `Focus::Field(Field::Type)`; `Stream`-Tests mit `Enter` erwarten `Focus::Field(Field::Type)`).
- [x] **Step 5: Gate, Commit** — `feat(app): add the fields and the form editing`

---

### Task 4: Application — `App`-Zustand, Regeln, Seeding

**Files:**
- Modify: `src/application/mod.rs`; `src/application/keys.rs` (neu, nur `key_hints` und `prompt`)
- Modify: `src/application/tests.rs`

**Interfaces:**
- Produces: `App::new(config: Config, repo: Option<RepoInfo>, commit_mode: bool)`, `set_history(Vec<PastCommit>)`, `history()`, `commit_mode()`, `form() -> &Form`, `value(Field)`, `cursor(Field)`, `issues() -> &[Issue]`, `fixes() -> &[String]`, `overlay() -> Option<&Overlay>`, `outcome() -> Option<&Outcome>`, `key_hints() -> Vec<(&'static str, &'static str)>`, `prompt() -> &'static str`; `pub enum Outcome { Write(String), Commit(String) }`.
- Regeln: `Rules::new(config.type_names(), config.max_subject, config.recommended_subject)` in `new()`.
- Seeding in `new()`: Start-Typ = erster `config.types()`-Name; wenn `prefill::context(branch).kind` in `config.type_names()` liegt und `!type_touched` → dieser Typ. Footer: `prefill::footer_lines(branch, &config.reference, co_author)` verbunden mit `\n`; `co_author_name = config.co_author_name.clone().or(config.prefix.clone())`, nur wenn `config.co_author`; `footer_seed = Some(...)`.
- `revalidate(&mut self)`: `issues = validate::validate_with(&form.commit, &rules)`.

- [x] **Step 1: Tests**

```rust
#[test]
fn a_new_app_starts_in_commit_on_the_sidebar_with_a_validatable_form() { /* Section::Commit, Focus::Sidebar, issues nicht leer (subject leer), Outcome None */ }
#[test]
fn the_branch_decides_type_and_footer() {
    let app = App::new(Config::conventional(), Some(RepoInfo { root: "/tmp/x".into(), branch: "feature/ABC-12-speed-up".into() }), true);
    assert_eq!(app.value(Field::Type), "feat");
    assert_eq!(app.value(Field::Footer), "Refs ABC-12");
}
#[test]
fn without_a_repository_the_footer_stays_empty() { /* repo None → footer "" */ }
#[test]
fn typing_a_subject_revalidates() {
    // Enter (Sidebar -> type), Tab, Tab -> subject; dann Zeichen tippen.
    // Der „empty"-Fehler des Subjects verschwindet, die übrigen Issues bleiben konsistent
    // mit validate::validate_with auf dem aktuellen Form-Inhalt.
}
```

- [x] **Step 2: implementieren, Gate, Commit** — `feat(app): seed the form from the branch and validate it`

---

### Task 5: Application — Tasten in Sidebar und Feldern

**Files:** Modify `src/application/mod.rs` (`handle_key`, private `handle_sidebar_key`, `handle_field_key`, `step_field_focus`), `tests.rs`.

**Interfaces / Verhalten:**
- `Tab`/`BackTab` → `step_focus`; `Esc` in `Field(..)`, `Reuse`, `Checks` → `Focus::Sidebar` (nie beenden); `Esc` in Sidebar → `should_quit`.
- Sidebar: `↑`/`↓` Sektion (geklemmt), `Enter` → `Section::Commit` ⇒ `Focus::Field(Field::Type)`, sonst nichts.
- Feld:
  - `Type`: `←`/`→` → `cycle_type` (+ `revalidate`), `Enter` → `open_type_picker()` (Task 6), `↑`/`↓` → `step_focus`; `Char` wird ignoriert.
  - `Scope`: `Char` → `insert` (+ `revalidate`); `Enter` → `open_scope_picker()` wenn `!config.scopes.is_empty()`, sonst `step_focus(true)`.
  - `Subject`: `Char` → `insert`; `Enter` → `step_focus(true)`.
  - `Body`, `Footer`, `Breaking`: `Enter` → `insert('\n')`; `Backspace`/`Delete` → `form.backspace/delete` (+ Footer-Keile: wenn Footer leer wird → `seed_footer` erneut); `↑`/`↓` → `line_move`, am Rand `step_focus`.
  - Alle Textfelder: `←`/`→` `move_cursor` ∓1, `Home`/`End` → `form.home/end`.
  - `Char(c)` nur ohne `CONTROL`/`ALT` (`key.modifiers`), nur `c >= ' '`; alles andere ignorieren.
- Keine Buchstaben-Befehle in Scheibe 2.

- [x] **Step 1: Tests** (je ein Test): `tab_walks_every_stop_and_wraps`, `shift_tab_walks_backwards`, `esc_never_quits_from_a_field`, `arrows_move_between_fields_outside_multiline`, `enter_moves_on_in_single_line_fields_and_breaks_lines_in_multiline`,
  `typing_lands_in_the_focused_field`, `typing_in_the_type_field_changes_nothing`, `left_right_cycle_the_type_but_move_the_cursor_in_text`,
  `backspace_and_delete_edit_at_the_cursor`, `ctrl_and_alt_chars_are_ignored`, `emptying_the_footer_seeds_it_again`.

- [x] **Step 2: implementieren, Gate, Commit** — `feat(app): handle keys in the sidebar and the fields`

---

### Task 6: Application — Overlays (Typ, Scope, Reuse)

**Files:** Create `src/application/overlay.rs`; modify `src/application/mod.rs`, `tests.rs`.

**Interfaces:**
- Produces:
  ```rust
  pub enum Overlay {
      Type { items: Vec<CommitType>, selected: usize },
      Scope { items: Vec<String>, selected: usize },
      Reuse { commits: Vec<PastCommit>, selected: usize },
  }
  impl Overlay {
      pub fn title(&self) -> &'static str;        // "type" | "scope" | "reuse"
      pub fn len(&self) -> usize;
      pub fn is_empty(&self) -> bool;
      pub fn selected(&self) -> usize;
      pub fn step(&mut self, delta: isize);       // geklemmt
      pub fn select(&mut self, index: usize);     // geklemmt
      pub fn rows(&self, emoji: bool, width: usize) -> Vec<String>;
  }
  ```
  Zeilen: Typ `"1 feat        ✨ a new feature"` (Emoji nur wenn `emoji` und vorhanden), Scope `"1 api"`,
  Reuse `PastCommit::label(width)`. Nummer nur für die ersten 9 Einträge.
- App: `open_type_picker`, `open_scope_picker`, `open_reuse` (nur wenn `history` nicht leer), `handle_overlay_key(key)`; `overlay_rows()` reicht `config.emoji` und Breite durch (Breite `48`).
- Overlay-Tasten: `↑`/`↓` `step(∓1)` (geklemmt), `Enter` → übernehmen, `Esc` → schließen (Fokus bleibt), `Char('1'..='9')` → `select(n-1)` und sofort übernehmen.
- Übernehmen:
  - Typ: `form.set(Field::Type, name)`; Fokus → nächster Stop (`Field::Scope`); `revalidate`.
  - Scope: `form.set(Field::Scope, scope)`; Fokus → `Field::Subject`; `revalidate`.
  - Reuse: `let commit = commits[n].reused(); form.load(commit); footer_seed = None; seed_footer(); type_touched = true; revalidate;` Fokus → `Field::Subject`.
- `tab`/`backtab` sind im Overlay ohne Wirkung.

- [x] **Step 1: Tests:** `enter_on_type_opens_the_picker`, `picking_a_type_sets_it_and_moves_on`, `digits_pick_directly_in_the_picker`,
  `esc_closes_the_overlay_and_keeps_the_focus`, `scope_picker_opens_only_with_configured_scopes`,
  `enter_on_reuse_lists_the_history_and_fills_the_form`, `reusing_a_plain_commit_empties_type_and_keeps_subject`,
  `reuse_reseeds_the_footer_and_clears_breaking`, `the_overlay_selection_clamps_at_both_ends`,
  `the_overlay_rows_carry_numbers_emoji_and_labels`, `an_empty_history_opens_no_overlay`.

- [x] **Step 2: implementieren, Gate, Commit** — `feat(app): pick the type and scope and reuse a commit`

---

### Task 7: Application — Abschluss (Reparatur, Validierung, Outcome)

**Files:** Modify `src/application/mod.rs`, `tests.rs`.

**Interfaces:**
- `fn finish(&mut self)`:
  1. `let rendered = self.form.commit.render(); let repaired = repair::repair(&rendered);`
     wenn `!repaired.fixes.is_empty()`: `let parsed = commit::parse(&repaired.text);` wenn `parsed.header_ok` → `self.form.load(parsed.commit)`, `self.fixes = repaired.fixes`, `self.revalidate()`.
  2. erster Fehler in `issues` (Severity::Error) → `self.focus = Focus::Field(Field::from_name(&issue.field).unwrap_or(Field::Subject))`, `return`.
  3. `self.outcome = Some(if commit_mode { Outcome::Commit(msg) } else { Outcome::Write(msg) })` mit `msg = self.form.commit.render()`; `self.should_quit = true`.
- `fixes` wird bei jeder Textänderung geleert.
- Prüf-Pane-Enter ruft `finish()`.

- [x] **Step 1: Tests:** `committing_with_errors_stays_open_and_focuses_the_first_error`,
  `warnings_do_not_block`, `a_clean_commit_sets_the_outcome_and_quits`,
  `without_commit_mode_the_outcome_writes`, `the_trailing_period_is_repaired_on_commit` (Subject „Add a thing." → repair → „Add a thing"? Repair senkt nur ab, was? Erwartung an `repair::repair` messen, nicht raten),
  `fixes_are_cleared_by_the_next_edit`.

- [x] **Step 2: implementieren, Gate, Commit** — `feat(app): validate and repair before finishing`

---

### Task 8: UI — Formular, Vorschau, Prüf-Pane

**Files:** Create `src/ui/form.rs` (aus V1 `src/ui/form.rs` adaptiert); modify `src/ui/mod.rs` (`draw` verzweigt nach Sektion; `draw_compose`, `draw_preview`, `draw_checks`), `src/ui/tests.rs`.

**Interfaces / Layout:**
- `draw`: Sektion `Commit` → `draw_compose`; sonst wie bisher (leerer Block mit Sektionstitel).
- `draw_compose(frame, app, area) -> Option<(u16, u16)>`: vertikal `[Length(form_rows + 2), Min(6)]`; unten horizontal `[Percentage(50), Percentage(50)]` (preview, checks). `form_rows` = Summe der Feldzeilen (mehrzeilig: `wrap_field(value, width).len().clamp(1, 3)`, einzeilig: 1) + 1 (reuse-Zeile).
- Formular-Block: Titel `compose`, Rahmen `focused_panel` wenn Fokus ein Feld oder `Reuse` ist, sonst `idle_panel`. Zeilen: `label` (Breite 9), Marker `▌ `, Wert (Typ als `[ feat ]`); fokussierte Zeile `theme::focused_row()`, Label `focused_label`, sonst `hint`. Leere mehrzeilige Felder zeigen `  {field.hint()}`.
- `reuse`-Zeile: Label `reuse`, Wert `pick an earlier commit` (dim), Marker wie ein Feld.
- Subject-Zähler `12/72` rechts auf der Subject-Zeile (wie V1 `draw_subject_counter`).
- Cursor: `frame.set_cursor_position((x, y))` nur wenn Fokus ein Textfeld ist (nicht `Type`) und kein Overlay offen; Spalte = `VALUE_OFFSET + cursor` (Zeichen-Offset im sichtbaren Fenster, wie V1 `window`).
- Vorschau-Block `preview`: `form.commit.render()` mit `Wrap { trim: false }`; wenn `subject` und `scope` leer → `start with a subject` (dim).
- Prüf-Block: Titel `checks · {errors} errors · {warnings} warnings` (V1 `validate::count`); Fokus-Rahmen wenn `Focus::Checks`. Zeilen: `fixed: …` (ok-Stil, `app.fixes()`), Issues als `{✓|✗|!|·} {field:<8} {message}` (Leer → `✓ ready to commit`), letzte Zeile `app.prompt()` (dim; fokussiert `accent` + bold).

- [x] **Step 1: Frame-Tests in `ui/tests.rs`:** `the_commit_section_shows_form_preview_and_checks` (80×24: `compose`, `preview`, `checks`, `type`, `subject`, `reuse`, `ready to commit` bzw. Fehlerzeile), `the_focused_field_is_marked` (Start: Fokus Sidebar, dann `Enter` → Typ-Zeile trägt `▌`), `the_subject_counter_sits_on_the_subject_row`, `the_preview_shows_the_rendered_message` (nach Tippen von Subject), `the_checks_list_names_the_field_and_the_problem`, `the_cursor_is_placed_in_the_focused_text_field` (Buffer/Cursor-Position), `an_empty_composer_shows_the_placeholder`, `a_tiny_terminal_keeps_only_the_size_message` (auch mit 0×0).
- [x] **Step 2: implementieren, Gate, Commit** — `feat(ui): draw the composer, the preview and the checks`

---

### Task 9: UI — Overlays und Footer-Hinweise

**Files:** Modify `src/ui/mod.rs` (`draw_overlay`, `draw_footer` mit `app.key_hints()`), `src/ui/tests.rs`.

**Interfaces:**
- Overlay: zentrierte Box `Clear` + `Block::bordered().border_type(Rounded)`, Titel `overlay.title()`, Breite `min(area.width - 8, 56)`, Höhe `(rows.len() + 2).min(area.height)`, Liste mit Fenster: sichtbarer Ausschnitt ab `selected.saturating_sub(sichtbare_zeilen - 1)`; markierte Zeile `▸ ` + `focused_row`.
- Footer rechts: `key_hints()` als `"{key} {label}"` mit ` · ` verbunden, `right_aligned`; Breite des linken Teils = Rest.

- [x] **Step 1: Tests:** `the_type_picker_lists_types_with_emoji`, `the_reuse_list_shows_commit_labels_and_marks_the_selection`,
  `the_reuse_list_scrolls_to_keep_the_selection_visible` (50 Einträge, `select(40)` → letzte sichtbare Zeile ist markiert),
  `the_footer_names_the_keys_of_the_focused_element` (Feld: `Enter`, `Esc`; Checks: `commit`),
  `a_picker_over_a_tiny_terminal_does_not_panic`.
- [x] **Step 2: implementieren, Gate, Commit** — `feat(ui): draw the pickers and the focus hints in the footer`

---

### Task 10: CLI — `--commit`, Abschluss, Smoke

**Files:** Create `src/cli/mod.rs`; modify `src/main.rs` (`mod cli;`, `Cli { #[arg(short, long)] commit: bool }`, `App::new(..., cli.commit)`, `set_history`, Abschluss über `cli::finish`), `Cargo.toml` (falls nötig keine neuen Deps).

**Interfaces:**
```rust
pub fn finish(outcome: Option<&Outcome>, dir: &Path) -> ExitCode;
pub fn commit_message(dir: &Path, message: &str) -> ExitCode;   // git commit -m, Ausgabe durchgereicht
pub fn failure_text(git_output: &str, message: &str) -> String;  // Vortext + Ausgabe + Nachricht
pub fn write_message(message: &str) -> ExitCode;                 // println! + stderr-Hinweis
```
`failure_text` Format:
```
commitsmith: git commit failed — git says:
<git output, wie es kam>
--- 8< ---
<message>
--- 8< ---
```
`write_message`: `println!("{message}")` und `eprintln!("commitsmith: message written to stdout, nothing committed · use -c/--commit")`, Exit 0. (V1-Wortlaut.)
`commit_message`: `process::run(Some(dir), &["commit", "-m", message], &[])`; Erfolg → stdout/stderr durchreichen, SUCCESS; Fehler → `eprintln!("{}", failure_text(git_stdout+stderr, message))`, FAILURE; Prozessfehler → `commitsmith: cannot run git: …`, FAILURE.

- [x] **Step 1: Tests in `src/cli/mod.rs`:** `failure_text_puts_the_prefix_first_and_ends_with_the_message`,
  `commit_message_commits_what_is_staged` (Temp-Repo, Datei stagen, `commit_message(&dir, "feat: add a thing")` → SUCCESS, `git log -1 --format=%s` = subject),
  `commit_message_fails_without_staged_changes` (zweiter Aufruf ohne Änderung → FAILURE, HEAD unverändert),
  `finish_writes_nothing_without_an_outcome`, `finish_dispatches_write_and_commit`.
- [x] **Step 2: `main.rs`**: `let (config, _warnings) = Config::load(&cwd); let repo = git::open(&cwd); let history = repo.as_ref().map(|r| git::recent_commits(&r.root, config.history_depth)).unwrap_or_default(); let mut app = App::new(config, repo, cli.commit); app.set_history(history);` … nach `ratatui::restore()`: `cli::finish(app.outcome(), &cwd)`.
- [x] **Step 3: Smoke (echtes PTY, Repo `commitsmith-v2`, frische Kopie zum Testen)**
  - `cargo build --quiet`; `./target/debug/commitsmith --version` → `commitsmith 0.1.0`
  - `python3 /opt/data/skills/software-development/commitsmith/scripts/probe_tui.py --bin "$PWD/target/debug/commitsmith" --cwd <throwaway repo mit einem gestagten File> --keys "tab,tab,tab,enter" --expect "compose"` — vorher `--help` des Skripts lesen; Tokens für Text (`fix: …`) notfalls per Einzelzeichen.
  - Manuell/PTY: ohne `--commit` + `Esc`×2 → Exit 0, keine Änderung; mit `--commit`, nichts gestagt, Enter im Prüf-Pane → `commitsmith: git commit failed — git says:` + Nachricht + Exit ≠ 0.
- [x] **Step 4: Gate, Commit** — `feat(cli): commit the finished message or print it`

---

## Danach

- Plan-Kästchen abhaken (`docs: tick the slice 2 plan`), Branch `feat/slice-2-composer` pushen, PR öffnen, CI auf dem Branch abwarten, squash-mergen, Branch löschen.
- Frischer Reviewer über den Branch (wie Scheibe 1); Befunde einarbeiten.
- Nächster Plan: Scheibe 3 (Branches, Staging, Diff).

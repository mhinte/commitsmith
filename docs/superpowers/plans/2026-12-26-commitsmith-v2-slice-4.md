# commitsmith V2 — Slice 4 (History, Detail, Release-Text, Export) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development, task by task. Steps use checkboxes.

**Goal:** Der Bereich `history` lebt: Log-Liste mit Lint-Marken, Detail-Pane des gewählten Commits, Release-Text mit Basis-Umschalter (`b`: Branch → Tag → letzte 20 → letzte 50) und Versionsvorschlag; `e` exportiert die Sektion als `RELEASE-NOTES-<window>.md`.

**Architecture:** Die Regeln liegen schon portiert im Domain (`domain/release.rs`: `ReleasePlan::build/latest_tag/headline/render_section`, `domain::history::PastCommit`, `domain::validate::lint_with`). Neu im Domain: `release::note_name(window)` (Dateiname) — reine Regel, Test zuerst. Infrastructure: `git::tags`, `git::commits_since`, `git::commits_not_on`, `clock::today`. Application: `Basis`, Log-Auswahl, Plan, Release-Scroll, Effekte `Plan`/`Export`, Foki `Log`/`Release`. CLI: `perform` baut den Plan und schreibt die Datei. UI: drei Panes (Log | Details / Release).

**Spec:** `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (Scheibe 4, Buchstaben, „Basis-Umschalter").
**V1-Vorlagen (`v0.37.0`):** `application/release_cmds.rs` (`refresh_plan`, `log_mark`, `log_issues`, `history_key`, `main_branch`, `export_plan`, `note_name`, `scroll_release`), `application/release_view.rs` (`Basis`, `Release`), `application/history_view.rs` (`lint_text`, `severity_of`), `ui/history.rs` (`draw_list`, `commit_row`, `draw_detail`, `draw_release`, `list_title`), `infrastructure/clock.rs`.

**Nicht in dieser Scheibe:** Filter (`/`, `c`), `E`-Reword, `files` je Commit (bleibt leer, der Log-Adapter füllt es nicht), `Tab`-Wechsel Komfort wie V1-Home/End (V2: `Home`/`End` nur in der Log-Liste als Bonus optional).

## Global Constraints

- Gate je Task bare: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet`.
- `src/domain` pur; git nur über `infrastructure::git`; Dateien schreiben nur `cli::perform`.
- Fokus `History`: Stops `[Sidebar, Log, Release]`; `Esc` in `Release` → `Log`, in `Log` → `Sidebar`, in `Sidebar` → beenden.
- Tasten in `Log`: `↑↓` Auswahl, `PgUp`/`PgDn` ±10, `Home`/`End`, `b` Basis weiter, `e` exportieren, `Esc` zurück. In `Release`: `↑↓` ±1, `PgUp`/`PgDn` ±10, `Esc` zurück.
- `Basis::next`: `Tag → Branch → Recent(20) → Recent(50) → Tag` (V1-Reihenfolge, Default `Branch`).
- Marken: `✓` ok, `▲` Warnung, `✗` Fehler; Merge-Commits sind nie rot.
- Exportdatei: `RELEASE-NOTES-<WINDOW>.md` neben `CHANGELOG.md`, also im Repo-Wurzelverzeichnis; Datum `YYYY-MM-DD` (UTC, `clock::today`).
- Ein Commit pro Task; Subjekt ≤ 50 Zeichen.

## Review Focus

1. V1-Parität der Fenster: `Branch` misst gegen `main`/`master`/`origin/main`/`origin/master` (erster Treffer in der Branch-Liste), `git merge-base base HEAD` → `log -n <limit> HEAD ^<base-sha>`; `Tag` → `log -n <limit> <tag>..HEAD` (unbekannter Tag = kein Bereich); `Recent(n)` → `log -n <n>`. Merge-Commits zählen nicht in die Notizen. (Task 1, 2)
2. Kein Repo / kein `HEAD` / keine Tags: Log leer („no commits yet"), Plan `0.1.0` („no tag yet · starting at 0.1.0"), Export schreibt `RELEASE-NOTES-NO-TAG.md` bzw. `…-BRANCH-THIS.md`. (Task 1, 2, 4)
3. Export schreibt nur nach `e` im Log-Fokus und nur mit geladenem Plan; Fehler (z. B. kein Schreibrecht) wird zur Footer-Meldung, nicht zum Panic. (Task 4, 5)
4. Die Log-Liste mit 500 Commits zeichnet ohne Lint pro Frame: Marken/Texte werden einmal beim `set_history` berechnet. (Task 3)
5. Der Release-Text scrollt und klemmt; `b` ersetzt den Plan und setzt den Scroll auf 0. (Task 3, 6)

---

### Task 1: Domain + Clock

**Files:** Modify `src/domain/release.rs` (nur `note_name` + Tests), create `src/infrastructure/clock.rs` (aus V1 `infrastructure/clock.rs`), modify `src/infrastructure/mod.rs`.

**Interfaces:**
- `domain::release::note_name(window: &str) -> String` — `window` wie `branch-main`, `last-20-commits`, `tag-v1.2.0`, `no-tag`, `branch-this`; Slug über `domain::slug::BranchSlug::from_text`, uppercase; Fallback `ALL`.
- `infrastructure::clock::today() -> String`, `civil_from_days(days: i64) -> String` (Hinnant, wie V1).

- [ ] Tests `the_note_name_names_the_window` (5 Fälle wie V1 `release_cmds.rs:379-401`), `the_epoch_and_a_known_day_come_out_right` (V1 `clock.rs`-Test, inkl. Schaltjahr und 2000-02-29).
- [ ] Gate, Commit: `feat(domain): name the exported release notes`.

---

### Task 2: Infrastructure — Tags, Fenster, Log-Bereiche

**Files:** Modify `src/infrastructure/git.rs`.

**Interfaces:**
- `pub fn tags(root: &Path) -> Vec<String>` — `git tag --list`, Zeilen getrimmt, sortiert.
- `pub fn commits_since(root: &Path, since: Option<&str>, limit: usize) -> Vec<PastCommit>` — `git log … -n <limit> <since>..HEAD`, wenn `since` sich zu einem Commit auflöst (`rev-parse --verify --quiet <tag>^{commit}`), sonst ohne Bereich (unbekannter Tag = ganzes Fenster, wie V1).
- `pub fn commits_not_on(root: &Path, base: &str, limit: usize) -> Vec<PastCommit>` — `merge-base base HEAD`; leer/Fehler → leer; sonst `git log … -n <limit> HEAD ^<sha>`.
- Privat: `fn log(root, range: &[&str], limit) -> Vec<PastCommit>` (gemeinsam mit `recent_commits`), Format wie `recent_commits` (`%H%x1f%h%x1f%an%x1f%ad%x1f%s%x1f%P%x1f%b%x1e`, `--no-show-signature`, `--date=short`).

- [ ] Tests: `tags_lists_them_sorted`; `commits_since_a_tag_stops_before_it` (zwei Tags, ein Commit dazwischen); `commits_since_an_unknown_tag_reads_the_window`; `commits_not_on_a_branch_lists_only_its_own_work` (Seitenbranch mit 2 Commits, main 1 → nur die 2); `commits_not_on_without_shared_history_is_empty` (zwei `init`-Repos? einfacher: `base` existiert nicht → leer).
- [ ] Gate, Commit: `feat(git): read tags and ranged commit windows`.

---

### Task 3: Application — Basis, Log, Detail, Plan, Effekte

**Files:** Create `src/application/history.rs`; Modify `src/application/mod.rs`.

**Interfaces (`application/history.rs`):**
- `pub enum Basis { Branch, Tag, Recent(usize) }` (`Default` = Branch) mit `next()`, `label_for(base: Option<&str>) -> Option<String>` (V1: `on this branch, not on {base}` / `on this branch` / `last {n} commits` / `None` für Tag), `window(base: Option<&str>, last_tag: Option<&str>) -> String` (`branch-{base|this}`, `last-{n}-commits`, `tag-{tag}`/`no-tag`).
- `pub struct HistoryView { pub selected: usize, pub basis: Basis, pub plan: Option<ReleasePlan>, pub scroll: usize }`.
- `pub struct LogMark { pub severity: Severity, pub issues: Vec<Issue> }`.

**In `App`:** Felder `history_view: HistoryView`, `marks: Vec<(String, LogMark)>`; `Focus::Log`, `Focus::Release`; `Effect::Plan { basis: Basis, base: Option<String>, note: bool }`, `Effect::Export { name: String }`.

**Methoden:** `history_view()`, `history()` (Commits), `plan()`, `set_plan(plan, note)` (setzt `plan`, `scroll = 0`, bei `note` die Footer-Meldung `plan.headline()`), `log_selected()`, `base_branch() -> Option<String>` (erster Treffer `main`/`master`/`origin/main`/`origin/master` in der Branch-Liste), `set_history` baut zusätzlich `marks` (`lint_text` + `lint_with`, Merge = Info, keine Issues), `log_mark(&PastCommit) -> Severity`, `log_issues(&PastCommit) -> Vec<Issue>`, `log_rows() -> Vec<String>` (`{✓|▲|✗} {short_id} {kind|kind(scope)|merge|plain} {summary}`), `detail_lines() -> Vec<String>` (Header, Body bis 12 Zeilen, `author · date`, ✓/✗-Zeilen der Befunde ohne Info, Dateien), `release_lines() -> Vec<String>` (Headline + leer + `render_section(plan, None)` Zeilen), `stops()` für History = `[Sidebar, Log, Release]`.

- [ ] Tests: `the_basis_walks_branch_tag_recent_twenty_and_fifty` (`Tag.next() == Branch`, `Branch.next() == Recent(20)`, `Recent(20).next() == Recent(50)`, `Recent(50).next() == Tag`), `the_basis_labels_and_windows_read_as_in_v1`, `entering_the_history_section_asks_for_a_plan` (Down, Down → `Effect::Plan { basis: Branch, base: Some("main") or None, note: false }`), `log_rows_mark_and_name_each_commit`, `a_merge_commit_is_never_red`, `detail_lines_show_header_body_author_and_findings`, `release_lines_start_with_the_headline`, `set_history_builds_the_marks_once`.
- [ ] Gate, Commit: `feat(app): hold the history, its marks and the release plan`.

---

### Task 4: Application — Tasten der History

**Files:** Modify `src/application/mod.rs`, `src/application/tests.rs`.

**Behavior:**
- Sidebar `Enter` bei `History` → `Focus::Log`; `step_section` auf History → `Effect::Plan { basis: self.history_view.basis, base: self.base_branch(), note: false }`.
- `Focus::Log`: `↑↓` Auswahl geklemmt, `PgUp`/`PgDn` ±10, `Home` 0, `End` letzter, `b` → `basis.next()` + `Effect::Plan{ basis, base, note: true }` + `scroll = 0`, `e` → bei `plan` `Effect::Export { name: note_name(&basis.window(base, plan.last_tag)) }`, sonst Meldung `nothing to export yet`; `Esc` → Sidebar.
- `Focus::Release`: `↑↓` scroll ±1, `PgUp`/`PgDn` ±10 (klemmt 0..=len-1), `Esc` → `Log`.
- `key_hints`: Sidebar History → `↑↓ section · Enter open · Esc quit`; Log → `↑↓ pick · b basis · e export · Esc back`; Release → `↑↓ scroll · Esc back`.

- [ ] Tests: `enter_on_history_opens_the_log`, `b_cycles_the_basis_and_asks_for_a_new_plan` (Effekt mit `note: true`), `e_exports_the_named_window` (`name == "RELEASE-NOTES-BRANCH-MAIN.md"`), `e_without_a_plan_leaves_a_message`, `the_release_pane_scrolls_and_clamps`, `esc_walks_release_log_sidebar_quit`, `home_and_end_jump_in_the_log`, `the_footer_names_the_history_keys`.
- [ ] Gate, Commit: `feat(app): browse history, switch the basis and export`.

---

### Task 5: CLI — Plan bauen, Datei schreiben

**Files:** Modify `src/cli/mod.rs` (`perform`), `src/main.rs` (nichts außer evtl. Import), `src/cli/mod.rs` Tests.

**Interfaces in `perform`:**
- `Effect::Plan { basis, base, note }` → `tags = git::tags(root)`; `last = ReleasePlan::latest_tag(&tags)`; `limit = app.config().history_depth.min(2000)`; Commits je Basis (`Tag` → `commits_since(root, last.as_deref(), limit)`, `Recent(n)` → `commits_since(root, None, n)`, `Branch` → `base` vorhanden: `commits_not_on(root, &base, limit)`, sonst `commits_since(root, None, limit)`); `plan = ReleasePlan::build(last.as_deref(), commits)`; `plan.basis = basis.label_for(base.as_deref())`; `app.set_plan(plan, note)`.
- `Effect::Export { name }` → `plan = app.plan().cloned()`; `text = render_section(&plan, Some(&clock::today()))`; `std::fs::write(root.join(&name), text)` → Meldung `wrote {name}` / `cannot write {name}: {error}`.

- [ ] Tests (Temp-Repo): `performing_a_plan_reads_the_tag_window`, `performing_a_plan_notes_the_headline_only_when_asked`, `performing_a_plan_on_tag_basis_lists_commits_since_the_tag`, `performing_a_plan_on_branch_basis_skips_what_main_has`, `exporting_writes_the_note_with_todays_date`, `exporting_a_missing_directory_leaves_a_message` (root auf /nonexistent-pfad? besser: Verzeichnis nicht beschreibbar machen via read-only? Einfach: `name` mit `/` Unterordner, der nicht existiert → Fehler).
- [ ] Gate, Commit: `feat(cli): build the release plan and write the notes`.

---

### Task 6: UI — Log, Details, Release

**Files:** Modify `src/ui/mod.rs` (`draw` verzweigt `Section::History` → `draw_history`), `src/ui/tests.rs`.

**Layout:** horizontal `[Percentage(44), Min(0)]`: links Log-Panel (`log · {n}`), Zeilen aus `app.log_rows()`, Auswahl `▸ `, Fenster folgt der Auswahl; rechts vertikal: Details (`details` + ` · {n} issue(s)` bei Befunden, Zeilen aus `app.detail_lines()` gefärbt), Release (`release`, erste Zeile `plan.headline()` in accent, dann Sektion, gefenstert um `app.history_view().scroll`, Fokus-Rahmen bei `Focus::Release`). Leerzustände: `no commits yet` (Log), `nothing selected` (Details), `no plan yet` (Release).

- [ ] Tests: `the_history_section_shows_the_log_details_and_the_release` (`log ·`, `●`-freie Zeile mit `✓`, `details`, `release`), `a_long_log_scrolls_to_keep_the_selection`, `the_release_pane_takes_the_focus_style`, `a_empty_history_says_so` (`no commits yet`), `a_message_appears_over_the_footer` (bestehend, kurz gegenprüfen).
- [ ] Gate, Commit: `feat(ui): draw the history, the details and the release`.

---

## Danach

- Plan abhaken; Branch `feat/slice-4-history`, PR, CI, Reviewer, squash-merge, Branch löschen; Skill-Notizen nachziehen.
- Offen für später: Filter (`/`, `c`), `E`-Reword, `files` je Commit, Syntax-Farben im Release-Text, Sidebar-Live-Zustand.

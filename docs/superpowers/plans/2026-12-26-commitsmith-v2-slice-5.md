# commitsmith V2 — Slice 5 (CLI-Kern: `check`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development, task by task. Steps use checkboxes.

**Goal:** `commitsmith check` prüft eine Commit-Nachricht ohne Terminal: `--file <path>` (z. B. `COMMIT_EDITMSG`), `--message <text>` oder stdin, dazu `--strict` (Warnungen zählen als Fehler) und `--fix` (repariert die Datei vor Ort und prüft dann das Ergebnis). Der Composer bleibt unverändert (`commitsmith [-c|--commit]`).

**Architecture:** Die Prüf- und Reparaturregeln liegen schon im Domain (`domain::validate::{lint_with, count, Rules}`, `domain::repair::repair`, `domain::text::plural`). Neu: `Config::rules()` in `infrastructure/config.rs` (baut `Rules` aus `type_names`/`max_subject`/`recommended_subject`; `App::new` nutzt sie statt der eigenen Zeilen). `src/cli/check.rs` (neu) hält die ganze Prüfung: Eingabe lesen, optional reparieren, linten, Befunde auf stderr, Zusammenfassung auf stdout, Exit-Code. `src/main.rs` bekommt eine Clap-Subcommand-Ebene mit `check`. Integrationstests in `tests/cli.rs` fahren das echte Binary.

**Spec:** `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (Scheibe 5: `check --file/--message/stdin [--fix]`; „V1-Hooks nicht im Einsatz; `prepare`, `branch-hint` später").
**V1-Vorlage (`v0.37.0`):** `src/cli/check.rs` (`run_check`: Reihenfolge Datei → `--message` → stdin, `--fix` braucht `--file`, `error:/warning:/info: [field] message` auf stderr, `commit message is fine` / `N errors, N warnings` auf stdout, Exit 1 bei Fehlern oder `--strict` mit Warnungen); `src/main.rs` (Clap-Aufbau `[--commit] [check …]`).

**Nicht in dieser Scheibe:** `prepare`, `branch-hint`, Hook-Installation, `--install`, `config`-Befehl, V1-Hook-Skripte (kommen später, siehe Spec „Später (nicht V2.0)").

## Global Constraints

- Gate je Task bare: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet` (nicht pipen, Exit-Code direkt lesen).
- `src/domain` pur (Architekturtest); `check` lebt in `src/cli/` und darf Datei/stdin/schreiben; `Config::rules()` ist Infrastruktur → Domain erlaubt.
- Ein Commit pro Task; Subjekt ≤ 50 Zeichen.
- Kein Terminal-Zustand im `check`-Pfad (kein `ratatui::init()`); Ausgabe muss auch in einer Pipe lesbar sein.
- Meldungstexte wie V1, damit Skripte und alte Gewohnheiten passen; nur die Zusammenfassung benutzt `text::plural` („1 error, 0 warnings").

## Review Focus

1. **Exit-Codes:** 0 ohne Befunde oder nur `info`; 1 bei mindestens einem `error` oder (`--strict` und mindestens einer `warning`); unlesbare Datei/stdin und Schreibfehler ebenfalls 1. `--file` zusammen mit `--message` sowie `--fix` ohne `--file` weist clap mit Exit 2 und Usage-Fehler ab (wie V1); der Laufzeit-Wächter `commitsmith: --fix needs --file` in `check::run` bleibt als Rückfall und steht vor dem stdin-Lesen. (Task 2, 3, 4)
2. **Kanäle:** Befunde `error: [field] message` auf stderr in Lint-Reihenfolge, Zusammenfassung (`commit message is fine` bzw. `N error(s), N warning(s)`) auf stdout; Config-Warnungen auf stderr als `warning: …`; `--fix`-Korrekturen auf stderr als `fixed: …`. (Task 2, 4)
3. **Eingabe:** `--file` oder `--message` (schließen sich aus, clap), ohne beide stdin; fehlt die Datei: `commitsmith: cannot read <path>: <error>`; stdin-Lesefehler: `commitsmith: cannot read stdin: <error>`. (Task 3)
4. **`--fix` repariert, entscheidet nie:** nur mit `--file`; `domain::repair::repair` anwenden, jede Korrektur melden, Datei nur bei Korrekturen schreiben (Inhalt sonst byte-gleich), Fehler beim Schreiben `commitsmith: cannot write <path>: <error>` → Exit 1; gelintet wird der reparierte Text. (Task 4)
5. **Composer unberührt:** `commitsmith` (TUI), `-c/--commit`, `--version`, `--help` verhalten sich wie bisher; `check --help` listet `--file`, `--message`, `--strict`, `--fix`. (Task 3)

---

### Task 1: `Config::rules()`

**Files:** Modify `src/infrastructure/config.rs`, `src/application/mod.rs`.

**Interfaces:**
- `Config::rules(&self) -> Rules` — `Rules::new(self.type_names(), self.max_subject, self.recommended_subject)`.
- `App::new` ruft `config.rules()`.

- [x] Test in `config.rs`: `the_rules_come_from_the_config` (eigene Typen/`max_subject` → `Rules` trägt sie; `format!("{:?}", rules)` oder Verhalten über `validate::lint_with` prüfen — ein 73-Zeichen-Subjekt ist Fehler bei Default, mit `max_subject = 100` nicht).
- [x] Gate, Commit: `feat(config): build the lint rules from the config`.

---

- [x] Task 2 und Task 3 landeten in einem Commit: die Formatierungshelfer allein sind toter Code und fallen durch `-D warnings`; erst mit dem Subcommand wird beides benutzt.

### Task 2: `src/cli/check.rs` — Kern

**Files:** Create `src/cli/check.rs`; Modify `src/cli/mod.rs` (`pub mod check;`).

**Interfaces:**
- `pub struct Check { pub file: Option<PathBuf>, pub message: Option<String>, pub strict: bool, pub fix: bool }`.
- `pub fn run(check: Check) -> ExitCode` — liest Eingabe (Datei → `--message` → stdin), optional `--fix` (Task 4), `Config::load(&cwd)`, Regeln, `lint_with`, Befunde auf stderr, Zusammenfassung auf stdout, Exit wie Review Focus 1.
- `pub fn summary(issues: &[Issue]) -> String` — `commit message is fine` oder `{plural(errors,"error")}, {plural(warnings,"warning")}`.
- `pub fn issue_line(issue: &Issue) -> String` — `{severity}: [{field}] {message}` mit `error`/`warning`/`info`.

- [x] Tests: `summary_uses_plural_for_both_counts` (0/1/2 Fehler, 1 Warnung), `an_issue_line_names_severity_and_field`.
- [x] Gate, Commit: `feat(cli): lint a message from a file or stdin`.

---

### Task 3: Clap-Subcommand `check`

**Files:** Modify `src/main.rs`, `tests/cli.rs`.

**Interfaces:**
- `enum Command { Check { file: Option<PathBuf>, message: Option<String>, strict: bool, fix: bool } }` mit `#[command(subcommand)] command: Option<Command>` am `Cli`; `check`-Zweig ruft `cli::check::run(…)` und gibt dessen `ExitCode` zurück, bevor irgendetwas für den Composer passiert.
- `check --file <PATH>`, `--message <TEXT>`, `--strict`, `--fix`.

- [x] Tests in `tests/cli.rs` (Binary, `current_dir` = temporäres Verzeichnis ohne Config): `check_reads_a_file_and_passes_a_clean_message`, `check_refuses_a_bad_header_and_names_the_field`, `check_reads_the_message_from_the_argument`, `check_reads_stdin_when_no_file_or_message_is_given`, `check_strict_turns_a_warning_into_failure`, `check_help_lists_the_flags`, `the_help_still_names_the_commit_flag`.
- [x] Gate, Commit: `feat(cli): add the check subcommand`.

---

### Task 4: `--fix`

**Files:** Modify `src/cli/check.rs`, `tests/cli.rs`.

**Interfaces:**
- `--fix` ohne `--file` weist clap ab (`requires = "file"`, Exit 2); der Laufzeit-Wächter `commitsmith: --fix needs --file` bleibt als Rückfall.
- `repair::repair(&text)`; `fixed: {what}` auf stderr je Korrektur; bei nichtleeren `fixes` Datei schreiben (`commitsmith: cannot write …` bei Fehler, Exit 1); danach Lint des reparierten Texts.

- [x] Tests: `check_fix_repairs_the_file_in_place_and_lints_the_result` (`Feat: Add thing` → Datei enthält `feat: Add thing`; stderr hat `fixed:`), `check_fix_leaves_a_clean_file_untouched` (keine Korrektur → Datei byte-gleich), `check_fix_needs_a_file`.
- [x] Gate, Commit: `feat(cli): repair the message in place with --fix`.
- [x] Plan-Häkchen in `docs:`-Commit, Push, PR, CI, Reviewer.

---

## Nach dem Review (26.12.)

- `fix` trägt `requires = "file", conflicts_with = "message"`, `file` trägt
  `conflicts_with = "message"` — wie V1 in `main.rs`; `tests/cli.rs` prüft claps Exit 2
  für `--fix` ohne `--file` und für `--file` mit `--message` (die frühere
  „file schlägt message"-Regel war nie erreichbar, weil clap das schon in V1 abwies).
- Der Wächter `--fix needs --file` steht in `check::run` vor `read_input`, damit
  `check --fix` ohne `--file` nicht erst auf stdin wartet.
- `check --help` bringt die drei Beispiele aus V1 (`after_help`), `Cli` hat eine `about`.
- `Scratch` in `tests/cli.rs` räumt seine Verzeichnisse beim Drop ab.
- Projekt-Config-Profile sind jetzt als Binary-Test geprüft (`check_uses_the_project_profile`,
  TOML: `profile = "default"` + `[[profiles]] name = "default" types = [{ name = "wip" }]`).

## Out of scope

- `prepare`/`branch-hint`/Hook-Installation, `--install`, `config`-Befehl.
- Konfigurationsdatei-Schreiben; `check` liest nur (`Config::load`).
- Farbe in der Ausgabe (V1 war auch farblos).

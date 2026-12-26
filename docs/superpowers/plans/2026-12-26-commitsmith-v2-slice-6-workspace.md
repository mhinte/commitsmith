# commitsmith V2 — Slice 6 (Cargo-Workspace: Kern | TUI) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development, task by task. Steps use checkboxes.

**Goal:** Das eine Crate `commitsmith` wird ein Cargo-Workspace mit zwei Mitgliedern: `crates/commitsmith-core` (Domain, Infrastruktur, die terminalfreien Teile der Application) und `crates/commitsmith-tui` (Tasten-Grammatik `App`, UI, CLI, Binary `commitsmith`). Der Kern kennt kein `ratatui`, kein `crossterm`, kein `clap`; `cargo test` bleibt ein Befehl und zählt weiter 415 Tests.

**Grundlage:** `docs/analysis/2026-12-26-commitsmith-server-client.md` (R1, Entscheidung von Marc 26.12.: Workspace im jetzigen Repo, Server-Umfang schmal, PWA in TypeScript). Der Schnitt legt zugleich die Bibliothek fest, die der spätere Server benutzt (Erstes Ziel: Domain + Infra + `form`/`history`/`workspace`/`window`/`overlay`).

**Architektur:** Der Schnitt ist ein Compile-Atom: eine Domain-Datei umzuziehen ändert `crate::…`-Pfade in `application`; deshalb landen alle Dateibewegungen in **einem** Commit, der zweite Commit ist der Wächter (Architekturtest auf dem Kern-Manifest) plus Dokumentation.

Zielbaum:

```
Cargo.toml                         [workspace] members = ["crates/*"], [workspace.package], [workspace.dependencies]
crates/commitsmith-core/
  Cargo.toml                       deps: conventional_commit_parser, indexmap, serde, toml, unicode-width
  src/lib.rs                       pub mod application; pub mod domain; pub mod infrastructure;
  src/domain/**                    unverändert
  src/infrastructure/**            unverändert
  src/application/mod.rs           NEU: Submodule form, history, input, overlay, repo, window, workspace; hierher wandern Field und Effect
  src/application/{form,history,input,overlay,repo,window,workspace}.rs   unverändert (nur `super::` bleibt gültig)
  tests/architecture.rs            umgezogen, prüft jetzt `src/domain` dieses Crates
crates/commitsmith-tui/
  Cargo.toml                       package name "commitsmith-tui", [[bin]] name = "commitsmith", deps: clap, ratatui, unicode-width, commitsmith-core (path)
  src/lib.rs                       pub mod app; pub mod ui; pub use commitsmith_core::{application, domain, infrastructure};
  src/app/mod.rs                   App, Section, Focus, NewBranch, Outcome, COMMIT_STOPS (Rest der alten application/mod.rs)
  src/app/tests.rs                 umgezogen
  src/ui/**                        umgezogen; Importe auf `crate::app::{App, Focus, Section}` + `crate::application::{Effect, Field}`
  src/cli/{mod.rs,check.rs}        umgezogen; `commitsmith::` → `commitsmith_tui::` (App/ui) bzw. `commitsmith_core::` (domain/infrastructure/application)
  src/main.rs                      umgezogen; `commitsmith::` → `commitsmith_tui::`/`commitsmith_core::`
  tests/cli.rs                     umgezogen
```

`Field` (`type`/`scope`/`subject`/`body`/`footer`/`breaking`) und `Effect` sind terminalfrei und gehören zum Kern; `Section`, `Focus`, `NewBranch`, `Outcome` beschreiben die TUI-Grammatik und bleiben bei `App`. `check` bleibt in `commitsmith-tui` (dünner Wrapper um `domain::validate`/`domain::repair`); sein Kern ist bereits im Domain.

## Global Constraints

- Gate je Task bare: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet` (keine Pipes; `test result:`-Zeilen lesen). Im Workspace wirkt `--all` auf alle Mitglieder.
- Keine Verhaltensänderung: Binärname `commitsmith`, `--version`/`--help`, Exit-Codes, Ausgaben, PTY-Verhalten wie vorher. Testsumme unverändert: 415 = 375 Lib + 24 Bin-Unit + 1 Arch + 15 `tests/cli.rs` (nach dem Schnitt verteilt auf core-lib, tui-lib, tui-bin, core-arch, tui-cli).
- `src/domain` pur (Architekturtest in `commitsmith-core`), git nur in `infrastructure::git`; `app/mod.rs` fasst kein Terminal (kein `ratatui`/`crossterm`).
- Ein Commit pro Task; Subjekt ≤ 50 Zeichen. Keine Versionsnummern, keine Releases (Marc).

## Review Focus

1. **Kern wirklich terminalfrei:** `crates/commitsmith-core/Cargo.toml` nennt weder `ratatui`/`crossterm` noch `clap`; `commitsmith-core/src` enthält keine `ratatui`/`crossterm`-Tokens (Test in Task 2). `application::Effect`/`Field` sind im Kern, `Section`/`Focus`/`Outcome`/`NewBranch` in `app`. (Task 1, 2)
2. **TUI unverändert:** `[[bin]] name = "commitsmith"`; `commitsmith --version` druckt `commitsmith 0.1.0`, `--help` zeigt `-c, --commit` und `check`; `commitsmith check --message …` verhält sich wie in Scheibe 5 (Exit-Codes, Meldungen). (Task 1)
3. **Ein Gate, keine Testverluste:** `cargo test --quiet` im Wurzelverzeichnis findet alle fünf Ziele; Summe 415, keiner der 415 fällt weg oder wird umbenannt; `tests/architecture.rs` liegt beim Kern und prüft dessen `src/domain`. (Task 1, 2)
4. **Workspace-Hygiene:** Wurzel-`Cargo.toml` nur `[workspace]` (+ `[workspace.package]`/`[workspace.dependencies]`); `Cargo.lock` wird ein einziges Workspace-Lock; `target/` bleibt eines; `cargo clippy --all-targets -- -D warnings` läuft ohne Warnungen über beide Mitglieder. (Task 1)
5. **Doku:** README nennt den Aufbau (zwei Crates, wohin der Server später kommt); Analyse-Doc bleibt gültig (Hinweis auf umgesetzte R1). (Task 2)

---

### Task 1: Der Schnitt

**Files:** Create `crates/commitsmith-core/{Cargo.toml,src/…,tests/architecture.rs}`, `crates/commitsmith-tui/{Cargo.toml,src/…,tests/cli.rs}`; Rewrite root `Cargo.toml`; Delete old `src/` (per `git mv`); Modify `README.md` später (Task 2).

**Schritte:**
- [x] `git mv` der Dateien in die Zielbäume; `src/application/mod.rs` aufteilen: `Field` (Impl inkl. `index`, `from_name`, `label`, `hint`, `multiline`) und `Effect` nach `crates/commitsmith-core/src/application/mod.rs`; `Section`, `Focus`, `NewBranch`, `Outcome`, `COMMIT_STOPS`, `App` nach `crates/commitsmith-tui/src/app/mod.rs`; Submodul-Deklarationen ersetzt der Kern durch `pub mod form; …` und `use history::Basis;`; `app/mod.rs` importiert `form`, `history::{HistoryView, LogMark}`, `overlay::Overlay`, `window::Viewport`, `workspace::{BranchList, DiffPane, Staging}` aus `crate::application::…`.
- [x] Importe in `app/tests.rs` (`use super::{App, Focus, Section};` + `use crate::application::{Effect, Field};`), `ui/*` (`crate::app::{App, Focus, Section}` + `crate::application::{Effect, Field}`), `cli/*` und `main.rs` (`commitsmith_tui::{app, ui}`, `commitsmith_core::{application, domain, infrastructure}`) umstellen.
- [x] Wurzel-`Cargo.toml` → Workspace (`members = ["crates/*"]`, `resolver = "3"`, `[workspace.package]` version 0.1.0, edition 2024, rust-version 1.85, license MIT; `[workspace.dependencies]` für die sieben benutzten Crates); die beiden Mitglieder erben (`…workspace = true`).
- [x] Gate: fmt, clippy, `cargo test --quiet` (Summe 415; Verteilung notieren), `cargo run -q -- --version`.
- [x] Commit: `refactor: split the crate into core and tui`.

---

### Task 2: Wächter, Doku, Häkchen

**Files:** Modify `crates/commitsmith-core/tests/architecture.rs`, `README.md`, `docs/analysis/2026-12-26-commitsmith-server-client.md`, this plan.

- [x] Test `the_core_manifest_names_no_terminal_crates` in `crates/commitsmith-core/tests/architecture.rs`: liest `concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")` und prüft, dass `[dependencies]` weder `ratatui`, `crossterm` noch `clap` nennt; die Pfad-Abhängigkeit darf sein. Zusätzlich als Falle: `src/application` enthält kein `ratatui`/`crossterm` (der bestehende Domain-Test bleibt).
- [x] `README.md`: kurzer Abschnitt „Aufbau" (`crates/commitsmith-core` = Domain + Infra + terminalfreie Application; `crates/commitsmith-tui` = App, UI, CLI, Binary; Server/PWA folgen im eigenen Crate bzw. `web/`).
- [x] Analyse-Doc: ein Satz unter den Entscheidungen, dass R1 als Scheibe 6 umgesetzt ist (Stand-Datum).
- [x] Gate, Commit: `test: guard the core manifest against terminal deps`.
- [x] Plan-Häkchen in `docs:`-Commit, Push, PR, CI, Reviewer.

---

## Nach dem Review (26.12.)

Der Reviewer gab **„Clean"** (kein Critical/Important, 8 Nits); die Nits sind umgesetzt:

- Die Dateiscans in `crates/commitsmith-core/tests/architecture.rs` laufen jetzt rekursiv,
  über `CARGO_MANIFEST_DIR` (nicht mehr cwd-relativ) und prüfen, dass sie überhaupt etwas
  finden. Der Manifest-Wächter überliest Kommentarzeilen (`# …`), damit `# no ratatui`
  nicht fälschlich rot wird.
- Neuer Wächter `crates/commitsmith-tui/tests/architecture.rs`: `src/app` nennt weder
  `ratatui` noch `crossterm` noch `clap`.
- `cli` und `main` importieren Kern-Teile direkt über `commitsmith_core::…`; die
  Re-Exporte in `commitsmith-tui/src/lib.rs` bleiben für `crate::…`-Pfade in `ui`/`app`.
- `commitsmith-core = { version = "0.1.0", path = "../commitsmith-core" }`.
- Die 415-Test-Summe: durch den Umzug heißen 87 Tests `application::tests::*` →
  `app::tests::*` (Inhalte unverändert), dazu die drei Architekturtests neu → 418.
- `pub` an `Form`-Methoden/Feldern und `Field::index` bleibt: der Server-Composer
  (Scheibe 7) braucht genau diese Bearbeitungsprimitive; ein schmaleres Fenster kommt,
  wenn der Server seinen Bedarf gezeigt hat.

## Out of scope

- Der Server (`crates/commitsmith-server`) und die PWA (`web/`): Scheiben 7+.
- `check` in den Kern zu holen (bleibt CLI-Wrapper in `commitsmith-tui`).
- Umbenennung des Repos/dieser Crates (`commitsmith-v2` → `commitsmith`): eigener Zug.
- `cargo publish`/crates.io, CI-Matrix je Crate (ein Gate über dem Workspace bleibt).

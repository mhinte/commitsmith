# commitsmith V2 — Slice 1 (Skelett) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein lauffähiges V2-Gerüst: neues Repo mit portierter Domain, V1-Konfiguration laden, Repo erkennen, TUI mit Sidebar links und drei leeren Bereichen, `Esc` beendet, `--version` antwortet.

**Architecture:** Neue Crate `commitsmith` (lib + bin) im Repo `commitsmith-v2`. `domain` wird 1:1 aus V1 übernommen (Regeln + Tests, ohne `ports.rs`). `application` bekommt das Fokus-Modell (`Section`, `Focus`, `App`), `ui` zeichnet Sidebar, Inhalt und Footer, `infrastructure` liest die Config und fragt git nach Wurzel und Branch. `main` verbindet alles mit clap und `ratatui::init()`/`restore()`.

**Tech Stack:** Rust (edition 2024, `rust-version = "1.85"`), ratatui 0.30, clap 4 (derive), serde 1 + toml 1, indexmap 2, unicode-width 0.2, conventional_commit_parser 0.9. Kein `gix`.

**Spec:** `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (in diesem Repo)

## Global Constraints

- Gate, für sich und nie gepipet/verkettet: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet`.
- `src/domain` bleibt pur: kein `ratatui`, `crossterm`, `std::process`, `std::fs`, `Command::new` (Architekturtest).
- `src/application` nennt `ratatui`/`crossterm` nicht; Tasten kommen als `crate::application::input::Key`.
- Keine `Ctrl`-/`Alt`-Chords; Tabs/Sektionen wechseln nur über Sidebar-Pfeile.
- Sidebar-Labels: `commit`, `branches`, `history`.
- Mindestgröße `60×20`; darunter eine Zeile „terminal too small".
- Terminal wie V1: `ratatui::init()` / `ratatui::restore()`, keine Maus-Capture.
- Commits: Conventional Commits, Englisch, Subjekt möglichst ≤ 50, höchstens 72 Zeichen,
  kein Punkt am Ende; ein Commit pro Task.

## Review Focus

1. Terminal kleiner als 60×20 (auch 0×0) → eine Meldung, kein Panic, kein leerer Bildschirm. (Task 6, Task 7)
2. Kein Git-Repository → Programm startet trotzdem, Footer sagt „no git repository". (Task 6, Task 7)
3. Detached HEAD → Branch-Anzeige `detached at <short>`, kein Panic. (Task 7)
4. Kaputte `.commitsmith.toml` → Start mit Defaults und Warnung in der Liste, kein Absturz. (Task 3)
5. `Esc` im Inhalt beendet nicht; erst `Esc` in der Sidebar beendet. (Task 5)

---

### Task 1: Repo, Cargo-Projekt, CI

**Files:**
- Create: `.gitignore`, `LICENSE`, `README.md`, `Cargo.toml`, `.github/workflows/ci.yml`, `src/lib.rs`, `src/main.rs`
- Existing: `docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md` (schon da, wird erster Commit)

**Interfaces:**
- Produces: Crate `commitsmith` 0.1.0 (lib + bin); `commitsmith --version` druckt `commitsmith 0.1.0`.

- [x] **Step 1: Repo initialisieren, Entwurf als ersten Commit sichern**

```sh
cd /opt/data/repos/commitsmith-v2
git init -b main
printf '/target\n' > .gitignore
git add -- .gitignore docs/superpowers/specs/2026-12-26-commitsmith-v2-design.md
git commit -m "docs: add the v2 design"
```

- [x] **Step 2: `Cargo.toml`, `LICENSE` (Kopie aus V1), `README.md`**

```toml
[package]
name = "commitsmith"
version = "0.1.0"
edition = "2024"
rust-version = "1.85"
description = "Terminal UI for writing and linting Conventional Commits"
license = "MIT"
repository = "https://github.com/mhinte/commitsmith-v2"

[dependencies]
clap = { version = "4", features = ["derive"] }

[profile.release]
lto = "thin"
strip = true
```

Weitere Abhängigkeiten kommen erst mit dem Task, der sie braucht (`rustc 1.100` warnt
sonst bei jedem Build über unbenutzte Dependencies): Task 2 `conventional_commit_parser`,
`indexmap`, `unicode-width`; Task 3 `serde`, `toml`; Task 6 `ratatui`.

`cp ../commitsmith/LICENSE LICENSE`. `README.md`: Überschrift `# commitsmith`, ein Satz
(„Terminal UI for writing and linting Conventional Commits. V2 in progress — see
`docs/superpowers/specs/`."), keine Kopie des V1-READMEs.

- [x] **Step 3: `src/lib.rs` und `src/main.rs`**

```rust
// src/lib.rs
//! commitsmith — compose and lint Conventional Commits in the terminal.
```

```rust
// src/main.rs
use std::process::ExitCode;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "commitsmith", version, disable_help_subcommand = true)]
struct Cli {}

fn main() -> ExitCode {
    let _cli = Cli::parse();
    ExitCode::SUCCESS
}
```

- [x] **Step 4: `--version` prüfen**

Run: `cargo run --quiet -- --version`
Expected: `commitsmith 0.1.0`

- [x] **Step 5: CI**

```yaml
# .github/workflows/ci.yml
name: ci
on: [push, pull_request]
jobs:
  gate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: rustfmt, clippy }
      - run: cargo fmt --all --check
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo test --quiet
```

- [x] **Step 6: Gate, Commit**

`git add` alle Dateien; `git commit -m "chore: bootstrap the v2 crate"`

---

### Task 2: Domain portieren

**Files:**
- Create: `src/domain/{author,branch,commit,errors,hints,history,log,mod,prefill,release,repair,scroll,setup,slug,text,ticket,update,validate}.rs`
- Create: `tests/architecture.rs`
- Modify: `src/lib.rs` (`pub mod domain;`)

**Interfaces:**
- Produces: `commitsmith::domain::*` mit den V1-Signaturen unverändert (z. B. `validate::check`, `commit::parse`, `release::ReleasePlan::build`, `prefill::context`, `text::{fit, fit_left}`).

- [x] **Step 1: Dateien aus V1 @ `v0.37.0` kopieren, `ports` weglassen**

```sh
mkdir -p src/domain tests
for f in author branch commit errors hints history log mod prefill release repair scroll setup slug text ticket update validate; do
  git -C /opt/data/repos/commitsmith show "v0.37.0:src/domain/$f.rs" > "src/domain/$f.rs"
done
sed -i '/^pub mod ports;$/d' src/domain/mod.rs
```

- [x] **Step 2: Tests laufen lassen**

Run: `cargo test --quiet`
Expected: 148 passed, 0 failed (Summe der Domain-Tests ohne `ports.rs`).

- [x] **Step 3: Architekturtest**

```rust
// tests/architecture.rs
#[test]
fn the_domain_layer_stays_pure() {
    for entry in std::fs::read_dir("src/domain").unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for banned in ["ratatui", "crossterm", "std::process", "std::fs", "Command::new"] {
            assert!(!text.contains(banned), "{} names {banned}", path.display());
        }
    }
}
```

Run: `cargo test --quiet`
Expected: 148 passed + 1 passed (architecture)

- [x] **Step 4: Gate, Commit**

`git commit -m "feat(domain): port the v1 rules and their tests"`

---

### Task 3: V1-Konfiguration lesen

**Files:**
- Create: `src/domain/ports.rs` (nur Config-Port), `src/infrastructure/mod.rs`, `src/infrastructure/config.rs` (Kopie von V1 `config_toml.rs`)
- Modify: `src/domain/mod.rs` (`pub mod ports;`), `src/lib.rs` (`pub mod infrastructure;`)

**Interfaces:**
- Produces: `domain::ports::{ConfigDocument, ConfigStore}`; `infrastructure::config::{Config, CommitType, Profile, TomlConfigStore}`, `Config::load(&Path) -> (Config, Vec<String>)`, `Config::conventional() -> Self`.

- [x] **Step 1: `src/domain/ports.rs`**

```rust
//! Ports the application and the infrastructure agree on.

use std::path::{Path, PathBuf};

use crate::domain::errors::ConfigError;

/// One config file as it was read: where it came from and what it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDocument {
    pub path: PathBuf,
    pub text: String,
}

pub trait ConfigStore {
    /// `None` when the file does not exist yet.
    fn user_document(&self) -> Result<Option<ConfigDocument>, ConfigError>;
    /// Searches upwards from `start`, like git does for `.git`.
    fn project_document(&self, start: &Path) -> Result<Option<ConfigDocument>, ConfigError>;
    /// Writes the user file atomically and returns where it landed.
    fn write_user(&self, text: &str) -> Result<PathBuf, ConfigError>;
}
```

- [x] **Step 2: `config_toml.rs` kopieren**

`git -C /opt/data/repos/commitsmith show v0.37.0:src/infrastructure/config_toml.rs > src/infrastructure/config.rs`

Nichts weiter anpassen: die Datei hängt nur an `crate::domain::errors::ConfigError` und den beiden Ports.

- [x] **Step 3: Tests**

Run: `cargo test --quiet`
Expected: 148 + 1 + 21 passed (21 = Konfigurations-Tests aus V1).

- [x] **Step 4: Gate, Commit**

`git commit -m "feat(config): read the v1 config files"`

---

### Task 4: Key-Typen und Terminal-Tür

**Files:**
- Create: `src/application/mod.rs` (zunächst nur `pub mod input;`), `src/application/input.rs`, `src/ui/mod.rs` (`pub mod input;`), `src/ui/input.rs`
- Modify: `src/lib.rs` (`pub mod application; pub mod ui;`)

**Interfaces:**
- Produces: `application::input::{Key, Code, Modifiers}` mit `Key::new(code, modifiers)`; `ui::input::translate(crossterm KeyEvent) -> Option<Key>`.

- [x] **Step 1: Beide Dateien aus V1 kopieren**

`git -C /opt/data/repos/commitsmith show v0.37.0:src/application/input.rs > src/application/input.rs`
`git -C /opt/data/repos/commitsmith show v0.37.0:src/ui/input.rs > src/ui/input.rs`

- [x] **Step 2: Tests**

Run: `cargo test --quiet`
Expected: +7 passed (2 in `application::input`, 5 in `ui::input`).

- [x] **Step 3: Gate, Commit**

`git commit -m "feat(input): port the key types and the terminal door"`

---

### Task 5: App-Gerüst und Fokusmodell

**Files:**
- Create: `src/application/repo.rs`, `src/application/tests.rs`
- Modify: `src/application/mod.rs`

**Interfaces:**
- Produces:
  - `pub enum Section { Commit, Branches, History }` mit `Section::ALL: [Section; 3]` und `label(self) -> &'static str` (`"commit"`, `"branches"`, `"history"`)
  - `pub enum Focus { Sidebar, Content }`
  - `pub struct RepoInfo { pub root: PathBuf, pub branch: String }`
  - `pub struct App` mit `App::new(config: Config, repo: Option<RepoInfo>) -> Self`, `config(&self) -> &Config`, `repo(&self) -> Option<&RepoInfo>`, `section(&self) -> Section`, `focus(&self) -> Focus`, `should_quit(&self) -> bool`, `handle_key(&mut self, key: Key)`.

Verhalten: Start `Commit` + `Sidebar`, `should_quit == false`. In der Sidebar: `Up`/`Down`
wechseln die Sektion (geklemmt, kein Umlauf), `Enter` → `Content`. `Tab`/`BackTab`
wechseln zwischen `Sidebar` und `Content`. `Esc`: aus `Content` zurück in die `Sidebar`,
aus der `Sidebar` → `should_quit = true`. Alles andere (auch Ziffern) wird ignoriert.

- [x] **Step 1: Tests in `src/application/tests.rs`**

```rust
use super::input::{Code, Key, Modifiers};
use super::repo::RepoInfo;
use super::{App, Focus, Section};
use crate::infrastructure::config::Config;

fn app() -> App { App::new(Config::conventional(), None) }
fn press(app: &mut App, code: Code) {
    app.handle_key(Key::new(code, Modifiers::NONE));
}

#[test] fn it_starts_in_commit_with_the_sidebar_focused() {
    let app = app();
    assert_eq!(app.section(), Section::Commit);
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit());
}

#[test] fn the_sidebar_arrows_move_the_section() {
    let mut app = app();
    press(&mut app, Code::Up);
    assert_eq!(app.section(), Section::Commit);      // clamped at the top
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::Branches);
    press(&mut app, Code::Down);
    press(&mut app, Code::Down);
    assert_eq!(app.section(), Section::History);     // clamped at the bottom
}

#[test] fn enter_leaves_the_sidebar_for_the_content() {
    let mut app = app();
    press(&mut app, Code::Enter);
    assert_eq!(app.focus(), Focus::Content);
}
```

Außerdem als Tests: `tab_and_back_tab_toggle_the_focus` (Tab → Content, BackTab → Sidebar),
`esc_returns_to_the_sidebar_before_it_quits` (Esc aus Content → Sidebar, `should_quit`
false; noch ein Esc → `should_quit` true), `plain_digits_are_ignored`
(`Code::Char('2')` in der Sidebar ändert Sektion und Fokus nicht).

- [x] **Step 2: Run tests, rot sehen**

Run: `cargo test --quiet`
Expected: FAIL (Typen/App fehlen)

- [x] **Step 3: `repo.rs`, `mod.rs` implementieren**

`RepoInfo` und die vier Methoden; `handle_key` als ein `match` über `(focus, code)`.
`Config` kommt aus `crate::infrastructure::config::Config` (Application hängt bewusst am
Config-Typ, wie in V1).

- [x] **Step 4: Tests grün, Gate, Commit**

Run: `cargo test --quiet` → alle grün. `git commit -m "feat(app): add the section and focus skeleton"`

---

### Task 6: Sidebar, Inhalt, Footer zeichnen

**Files:**
- Create: `src/ui/theme.rs` (Kopie von V1 `theme.rs`), `src/ui/tests.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Produces: `ui::draw(frame: &mut ratatui::Frame, app: &App)`, `ui::run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> std::io::Result<()>`; Konstanten `SIDEBAR_WIDTH: u16 = 14`, `MIN_WIDTH: u16 = 60`, `MIN_HEIGHT: u16 = 20`.

Aufbau (innerhalb der Fläche): vertikal `[Min(3), Length(1)]` (Hauptteil, Footer); im
Hauptteil horizontal `[Length(14), Min(0)]` (Sidebar, Inhalt). Sidebar-Block mit Titel
`commitsmith`, Zeilen `▸ commit`, `  branches`, `  history` (Marker an der aktiven
Sektion). Inhalts-Block mit Titel = `section.label()`. Footer links: Branch-Label
(`repo.branch`) oder `no git repository`; rechts: `Tab focus · Enter open · Esc back/quit`.
Fokussierter Block: `theme::accent()`-Rahmen, der andere `theme::muted()`.
Ist `area.width < MIN_WIDTH || area.height < MIN_HEIGHT`: stattdessen eine zentrierte
Zeile `terminal too small (60x20 needed)` und sonst nichts.

- [x] **Step 1: `theme.rs` kopieren**

`git -C /opt/data/repos/commitsmith show v0.37.0:src/ui/theme.rs > src/ui/theme.rs` (2 Tests).

- [x] **Step 2: Tests in `src/ui/tests.rs`**

Helfer aus V1 übernehmen (`find(&terminal, needle) -> Option<(u16,u16)>`, `TestBackend`).
Tests: `the_frame_shows_three_sections_in_the_sidebar` (80×24: Buffer enthält `commit`,
`branches`, `history`, `▸ commit`), `the_sidebar_marks_the_selected_section` (Down →
`▸ branches`), `the_content_block_is_titled_with_the_section` (nach Down: Titel
`branches`), `the_footer_names_the_branch` (`repo: Some(RepoInfo{root, branch:"main"})` →
Buffer enthält `main` und `Esc`), `the_footer_says_no_git_repository_without_a_repo`
(`no git repository`), `a_tiny_terminal_shows_the_size_message` (50×15 → enthält
`terminal too small`; 60×20 → nicht), `the_sidebar_sits_on_the_left`
(`find(.., "▸ commit")` x < `SIDEBAR_WIDTH`).

- [x] **Step 3: `draw` und `run` implementieren**

`run`: Schleife `terminal.draw(|f| draw(f, app))?`, dann `app.should_quit()` prüfen, sonst
`event::poll(Duration::from_millis(200))?` und bei Event `Event::Key(k)` →
`ui::input::translate(k)` → `app.handle_key(key)`.

- [x] **Step 4: Tests grün, Gate, Commit**

`git commit -m "feat(ui): draw the sidebar, the section placeholder and the footer"`

---

### Task 7: main, git-Adapter, Smoke

**Files:**
- Create: `src/infrastructure/process.rs` (Kopie von V1), `src/infrastructure/git.rs`
- Modify: `src/main.rs`, `src/infrastructure/mod.rs`

**Interfaces:**
- Produces: `infrastructure::process::{run, git, here, succeeds}` (V1-Namen); `infrastructure::git::open(&Path) -> Option<RepoInfo>`.

- [x] **Step 1: `process.rs` kopieren**

`git -C /opt/data/repos/commitsmith show v0.37.0:src/infrastructure/process.rs > src/infrastructure/process.rs` (4 Tests).

- [x] **Step 2: `git.rs` mit Tests**

```rust
//! The one git question the skeleton asks: where are we, and on which branch?
use std::path::{Path, PathBuf};

use crate::application::repo::RepoInfo;
use crate::infrastructure::process;

/// The repository containing `cwd`, or `None` when there is none.
pub fn open(cwd: &Path) -> Option<RepoInfo> {
    let root = process::git(cwd, &["rev-parse", "--show-toplevel"]).ok()?;
    let branch = match process::git(cwd, &["symbolic-ref", "--short", "HEAD"]) {
        Ok(name) => name,
        Err(_) => {
            let short = process::git(cwd, &["rev-parse", "--short", "HEAD"]).ok()?;
            format!("detached at {}", short.trim())
        }
    };
    Some(RepoInfo {
        root: PathBuf::from(root.trim()),
        branch: branch.trim().to_string(),
    })
}
```

Tests mit Temporärverzeichnis (`std::env::temp_dir` + eigener Name, `git init -b main`,
Commit mit `-c user.name=… -c user.email=…`):
`a_fresh_repository_reports_its_branch` (Some, `branch == "main"`),
`a_detached_head_reads_detached_at_the_short_id` (beginnt mit `detached at `),
`a_plain_directory_is_not_a_repository` (None).

- [x] **Step 3: `main.rs` verdrahten**

```rust
let cwd = std::env::current_dir().unwrap_or_default();
let (config, _warnings) = Config::load(&cwd);
let repo = git::open(&cwd);
let mut app = App::new(config, repo);
let mut terminal = ratatui::init();
let result = ui::run(&mut terminal, &mut app);
ratatui::restore();
match result {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => { eprintln!("commitsmith: {error}"); ExitCode::FAILURE }
}
```

- [x] **Step 4: Smoke**

`cargo build --quiet`; `./target/debug/commitsmith --version` → `commitsmith 0.1.0`;
PTY-Probe (Ad-hoc-Skript, nicht im Repo — V1 hat kein `probe_tui.py`): Binary in einem
80×24-PTY starten, Frame lesen, `Esc` senden → Prozess endet mit Code 0, Frame enthält
`▸ commit`, `branches`, `history`, `Esc`; dasselbe ohne Git-Repo zeigt
`no git repository`.

- [x] **Step 5: Gate, Commit**

`git commit -m "feat(cli): open the repo and run the tui shell"`

---

## Danach

Slice 1 ist fertig, wenn `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`
und `cargo test --quiet` grün sind und der Smoke aus Task 7 läuft. Slice 2 (Composer)
bekommt einen eigenen Plan.

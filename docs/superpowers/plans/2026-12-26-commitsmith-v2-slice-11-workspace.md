# Slice 11 — Workspace im Server: Branches, Staging, Diff

**Datum:** 26.12.2026
**Status:** Plan
**Basis:** `main` nach PR #10 (`b1fe367`, Scheibe 10), Analyse
`docs/analysis/2026-12-26-commitsmith-server-client.md` (Zeilen 87–88)

**Goal:** Der Server deckt jetzt auch den Workspace-Schnitt ab, den die TUI hat
(Branches ansehen/wechseln/anlegen, Dateien stagen/unstagen, Diff laden) — über
dieselben Kernfunktionen (`git::branches`, `git::changes`, `git::checkout`,
`git::create_branch`, `git::stage`, `git::unstage`, `git::diff_for`), nicht über
eine zweite Implementierung.

## Global Constraints

- Gate wie gehabt: fmt, clippy `--workspace --all-targets -D warnings`,
  `cargo test --quiet`; CI Ubuntu + Windows.
- JSON nur additiv: `Snapshot` bekommt `branches`, `files`, `diff`; `Action`
  bekommt `checkout`, `create_branch`, `stage`, `unstage`, `diff`.
- Schreibende Aktionen: `revision` +1 pro Erfolg, Rollback bei Fehler; nach
  jedem Schreibzugriff auf den Index/HEAD wird `diff` geschlossen (wie TUI
  `close_diff` nach `perform`).
- Kein push/pull/fetch, kein force, kein History-Umschreiben; Pfade für
  `stage`/`unstage`/`diff` gehen unverändert an git (wie in der TUI).
- Fehler wie gehabt `{"error": "..."}` mit 400/409/500.

## DTOs

- `BranchDto { name, head, remote, upstream?, ahead?, behind? }` — `ahead`/
  `behind` nur mit existierendem Upstream (`BranchOverview::sync_of`).
- `FileDto { path, origin?, index?, worktree?, staged }` — `index`/`worktree`
  als `FileStateDto` (`added|modified|deleted|renamed|copied|untracked|
  conflicted`), `staged` als `StagedStateDto` (`staged|partial|unstaged`,
  Regel wie TUI: index+worktree = partial, index = staged, sonst unstaged).
- `DiffDto { path, staged, text }` — roher `git diff`, `None` solange nichts
  geladen ist.
- Neues `Field`? nein. `Action`-Varianten: `checkout{name}`,
  `create_branch{name}`, `stage{paths[]}`, `unstage{paths[]}`,
  `diff{path, staged}`.

## Verhalten

- **checkout:** Branch wird in der Liste gesucht (`name` oder
  `checkout_name()`, damit `origin/x` als `x` geht); unbekannt → 400, der
  aktuelle Branch → 409. Danach: Branch neu lesen, `seed_type`/`seed_footer`
  (wie TUI `set_branch`), History + Plan neu, Workspace-Listen neu, Diff zu,
  Meldung `checked out \`name\``.
- **create_branch:** Name getrimmt; leer → 400; git lehnt ab → 409 mit
  git-Begründung. `git::create_branch` checkt aus (wie TUI); danach wie
  checkout, Meldung `created and checked out \`name\``.
- **stage/unstage:** leere Liste → 400; git-Fehler → 409; Dateiliste neu,
  Diff zu.
- **diff:** Datei muss in `files` stehen (sonst 400); `staged: true` verlangt
  einen Index-Stand, `false` einen Worktree-Stand (sonst 400). Text über
  `git::diff_for`; Antwort-Snapshot trägt `diff`.
- **commit:** nach Erfolg auch Workspace-Listen neu und Diff zu.

## Tasks

- [x] **Task 1 — DTOs.** `BranchDto`, `FileDto`, `FileStateDto`,
  `StagedStateDto`, `DiffDto`, neue `Action`-Varianten, `Snapshot`-Felder;
  Parse-Tests für die neuen Aktionen, Snapshot-Roundtrip erweitert.
- [x] **Task 2 — Session.** Felder `branches`, `files`, `diff`; Laden beim
  Start und nach Schreibern; die fünf Aktionen + Helfer, Tests gegen Temp-Repos
  (Branches wechseln/neu/reseed, stage/unstage-Stati, diff beider Seiten,
  400/409-Fälle, Diff schließt nach Schreibzugriff).
- [x] **Task 3 — HTTP + README.** Ein `tests/http.rs`-Durchlauf über
  Branches/Staging/Diff; README-Aktionen und Snapshot-Felder ergänzen.
- [x] **Task 4 — Review** (read-only Subagent), Fixes, Gate, PR.

## Review-Fixes (26.12.)

- **Important — Remote-Zeile auf den aktuellen Branch:** `checkout`
  `origin/main`, während `main` ausgecheckt ist, lieferte 200 + „checked out"
  ohne Wirkung. Jetzt zählt das aufgelöste Ziel (`checkout_name()`): ist es
  HEAD → 409 `already checked out`; Test mit `refs/remotes/origin/main`.
- **Important — kein Refresh:** neue Aktion `refresh` (dieselbe Aktualisierung
  wie nach einem Branch-Wechsel: Branch, Typ/Footer, History, Plan, Dateien;
  Diff zu, `fixed` leer). Test: extern angelegte Datei/Branch erscheint danach.
- **Important — Tests pinnen Reseed/Revision:** Checkout-Test nutzt Branch
  `fix/ABC-12` mit eigenem Commit (Typ `feat` → `fix`, Footer `Refs ABC-12`,
  History 1 → 2, Plan „2 commits", `revision` 1, Fehler lassen `revision` 1);
  Create-Branch-Test `fix/TICKET-9/hot-fix` (Typ `fix`); neuer Test für
  verschmutzten Checkout (409, Session unverändert) und Remote-Head.
- **Nits:** `ahead`/`behind` sind bei Upstream immer Zahlen (`0`/`0` bei
  Gleichstand, `None` nur ohne Upstream); `after_branch_change` leert `fixed`;
  README nennt beide Pfade bei Umbenennungen und präzisiert `revision`;
  `GitError::Io` → 500 (git fehlt) statt 409.

## Review Focus

1. `revision` +1 pro erfolgreicher Aktion, Rollback bei Fehler, Diff nach
   jedem Schreibzugriff zu.
2. Neue DTOs snake_case, nur additiv; `staged`-Regel == TUI.
3. checkout/create_branch aktualisieren Branch/Form/History/Plan wirklich
   (kein stale Zustand), Meldung gesetzt.
4. Kein push/pull/fetch/force; git-Fehler landen mit Begründung im JSON.
5. Kein Lock über `.await`; Blocking-Pool wie in Scheibe 10.

## Out of scope

- PWA/Weboberfläche (Scheibe 12), Branches-Popup im Server (Client-Sache).
- Token/LAN/TLS, Auto-Discovery.

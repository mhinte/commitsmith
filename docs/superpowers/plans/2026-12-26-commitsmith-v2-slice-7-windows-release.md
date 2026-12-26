# commitsmith V2 — Slice 7 (Windows-CI und Release-Builds) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development, task by task. Steps use checkboxes.

**Goal:** Der Gate läuft auch auf `windows-latest` (fmt, clippy, Tests, Tests gegen den Release-Build), und ein `release`-Workflow baut und verpackt die drei Ziele `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `x86_64-pc-windows-msvc` (tar.gz bzw. zip, `SHA256SUMS`) und veröffentlicht sie auf einem Tag `v*`. Ein manueller Lauf (`workflow_dispatch` mit `tag`) testet Build und Verpackung auf allen drei Zielen und veröffentlicht nie etwas.

**Grundlage:** Marcs Vorgabe (26.12.): „Auf jeden Fall auch auf Windows testen und die Release Versionen dafür testen und bereitstellen." Vorlage ist V1s bewährter `release.yml` (v0.37.0): gleiche drei Ziele, gleiche Paketnamen `commitsmith-<version>-<target>`, Zip auf Windows, `softprops/action-gh-release`, `verify` ruft `ci.yml` per `workflow_call`. Keine Code-Änderungen erwartet; wenn Windows-Tests fallen, werden sie in dieser Scheibe repariert (Code-Fix gehört zum jeweiligen Test).

**Nicht in dieser Scheibe:** kein Tag, kein Release (Release-Nummern gibt Marc frei); keine Installer-Skripte (`install.sh`/`install.ps1` gibt es in V2 nicht — ein Binary, das in ein Benutzerverzeichnis auf dem `PATH` gelegt wird); kein macOS/ARM; kein `crates.io`-Publish.

## Global Constraints

- Kein Tag und kein GitHub-Release aus diesem Zug; nur Workflow-Dateien.
- Der Trockenlauf wird per API (`workflow_dispatch` mit `tag`, **ohne** Veröffentlichung) ausgelöst, damit Build + Verpackung für alle drei Ziele wirklich laufen.
- `--locked` in CI und Release (Workspace-`Cargo.lock` ist eingecheckt).
- Windows-Job nutzt dieselben drei Gate-Kommandos; kein `continue-on-error`, `fail-fast: false`.
- Ein Commit pro Task; Subjekt ≤ 50 Zeichen.

## Review Focus

1. **Gate auf beiden OS:** `ci.yml` hat eine Matrix `[ubuntu-latest, windows-latest]`, läuft `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --quiet --locked` und `cargo test --release --quiet --locked` (Tests gegen den Release-Build, inkl. `tests/cli.rs`, das das echte Binary prüft). (Task 1)
2. **Release-Workflow:** Trigger `push: tags: ["v*"]` und `workflow_dispatch` (`tag`); `verify` = `ci.yml` per `workflow_call`; `version` prüft Tag-Format `vX.Y.Z` und Gleichheit mit `[workspace.package] version` der `Cargo.toml`, leitet `version = tag ohne führendes v` ab; `build`-Matrix drei Ziele, `fail-fast: false`; Pakete `commitsmith-<version>-<target>.tar.gz` (Linux, Verzeichnis `commitsmith-<version>-<target>/` mit Binary, README, LICENSE) bzw. `.zip` (Windows, `commitsmith.exe`); je Paket eine `.sha256`; `publish` (nur bei Tag-Push, `contents: write`) sammelt alles, schreibt `SHA256SUMS` (CRLF normalisiert), prüft `sha256sum -c`, ruft `softprops/action-gh-release`. (Task 2)
3. **Der gebaute Windows-Binary wird angefasst:** je Ziel (Host-Ziele) ein Smoke im `build`-Job: `--version` und `check --message "no colon here"` muss scheitern, `check --message "feat(api): add a thing"` muss gelingen. (Task 2)
4. **Trockenlauf belegt es:** Der per API ausgelöste manuelle Lauf (nach dem Merge auf `main`, `tag: v0.1.0`) baut alle drei Ziele grün, die Artefakte liegen am Run, und es entsteht kein Release (Releases-Liste unverändert). (Task 2)
5. **Keine Nebenwirkungen:** `main` bleibt ungetaggt, keine Branch-Protection-/Ruleset-Änderung; bestehende PR-Checks (jetzt 2×OS) bleiben required-kompatibel (Job-Name `gate` pro Matrix-Eintrag). (Task 1, 2)

---

### Task 1: CI mit Windows-Matrix

**Files:** Modify `.github/workflows/ci.yml`.

- [x] `on: push, pull_request, workflow_call`; `concurrency` je Ref mit `cancel-in-progress`; `permissions: contents: read`; Job `gate` mit Matrix `os: [ubuntu-latest, windows-latest]`, `fail-fast: false`; Schritte: checkout@v7, `dtolnay/rust-toolchain@stable` (`rustfmt`, `clippy`), `Swatinem/rust-cache@v2.9.3`, Formatting, Clippy (`--locked`), Tests, Tests gegen Release-Build.
- [x] Push, CI-Lauf auf dem Branch beobachten: beide OS grün (oder Windows-Fehler im Code reparieren, Commit dazu).
- [x] Commit: `ci: run the gate on windows too`.

---

### Task 2: Release-Workflow und Trockenlauf

**Files:** Create `.github/workflows/release.yml`; Modify `docs/superpowers/plans/2026-12-26-commitsmith-v2-slice-7-windows-release.md` (Häkchen), `README.md` (Release-Abschnitt: Pakete, Prüfsummen, „ohne Adminrechte: Binary auf den eigenen PATH").

- [x] `release.yml` wie in Review Focus 2 (Vorlage V1 `release.yml`, ohne Installer; Paket- und Publish-Texte auf V2 angepasst; ein manueller Lauf veröffentlicht nie).
- [x] Commit: `ci: build and package releases for three targets`.
- [x] Trockenlauf per API auslösen (`POST /actions/workflows/release.yml/dispatches`, `ref: main`, `inputs: {tag: "v0.1.0"}`, nach dem Merge), Lauf bis Ende beobachten: `verify` (2×OS), `build` × 3 grün, Artefakte vorhanden, `publish` übersprungen, `GET /releases` unverändert.
- [x] Plan-Häkchen, Push, PR, CI, Reviewer.

---

## Nach dem Review (26.12.)

Der Reviewer gab **„Request changes"** (1 Critical, 4 Important, 5 Nits); alles umgesetzt:

- **Critical (Concurrency):** `ci.yml` triggerte auf jeden Push (auch Tags) und der
  `verify`-Job des Release-Workflows ruft dieselbe Datei — bei einem Tag-Push hätten sich
  beide im selben `ci-<ref>`-Gruppen-Schlüssel gegenseitig abgebrochen. Jetzt: `push` nur
  `branches: [main]` (wie V1) und Gruppe `ci-${{ github.workflow }}-${{ github.ref }}`
  (`github.workflow` ist im aufgerufenen Workflow der Name des Aufrufers, also `release`
  vs. `ci`).
- **Important (Tag vs. Version):** Der `version`-Job prüft Tag-Format `^v\d+\.\d+\.\d+$`
  und dass er der `[workspace.package] version` in der `Cargo.toml` entspricht; der Smoke-
  Schritt vergleicht `commitsmith --version` mit `commitsmith ${VERSION}`.
- **Important (Dispatch publiziert nie):** `dry_run`-Input entfällt; `publish` läuft nur
  bei `github.event_name == 'push' && github.ref_type == 'tag'`. Ein manueller Lauf baut
  und verpackt nur — ein beliebiger Branch kann kein Release mehr anlegen.
- **Important (Rechte):** Workflow-weit `contents: read`; `build` explizit `read`;
  `contents: write` nur am `publish`-Job.
- **Important (musl ungetestet):** Der Smoke-Schritt läuft jetzt für alle drei Ziele
  (der statische musl-Binary läuft auf `ubuntu-latest`), inklusive `--version`-Vergleich.
- **Nits:** README hat einen Releases-Abschnitt (Pakete, Prüfsummen, `PATH` ohne
  Adminrechte); das überflüssige `touch` im Linux-Paket ist weg. Das flache Windows-Zip
  (V1-Parität) und Tag-Pinning statt SHA-Pinning der Actions bleiben bewusst.

## Out of scope

- Echter Release/Tag (Marc entscheidet die Nummer; nach dem Merge genügt `git tag v0.x.0 && git push origin v0.x.0`).
- Installer/Update-Mechanismus.
- macOS, ARM-Ziele.
- Windows-spezifische Pfad- oder Registry-Funktionen (V2 schreibt nichts in die Registry).

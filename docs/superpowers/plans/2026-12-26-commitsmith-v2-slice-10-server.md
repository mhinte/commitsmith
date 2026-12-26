# Slice 10 — Server-Kern: Aktionen, Snapshot, revision, Repo-Auswahl

**Datum:** 26.12.2026
**Status:** Plan
**Basis:** `main` `984ee1c` (v0.2.0), Analyse `docs/analysis/2026-12-26-commitsmith-server-client.md`

**Goal:** Ein eigenes Crate `crates/commitsmith-server` (lib + bin) bedient eine
lokale HTTP-API auf `127.0.0.1:8787` mit einem Aktions-Protokoll (JSON), das die
schmale Vereinbarung abdeckt: Composer + Lint/Commit + History/Release, dazu die
Repo-Auswahl per Allowlist. Per `curl` vollständig nutzbar; die TUI bleibt
unberührt. Kein push/pull/fetch, kein Token, kein TLS (MVP, nur localhost).

## Entscheidungen (Marc, 26.12.)

- Eigenes Crate für den Server; Bindung `127.0.0.1:8787`, Zugang nur `localhost`.
- Erster Umfang schmal: Composer, Lint/Commit, History/Release — Branches,
  Staging und Diff kommen in Scheibe 11.
- Repo-Auswahl: Die Weboberfläche lädt ein Repo per Knopfdruck; die Liste ist
  eine Allowlist aus der Config (`repos = [...]`), kein freier Pfad.

## Global Constraints

- Gate: `cargo fmt --all -- --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --quiet`; CI läuft auf Ubuntu und Windows.
- `commitsmith-core` bleibt frei von axum/tokio; der Server benutzt denselben
  Kern (`domain`, `infrastructure`, UI-freie `application`), nicht die TUI-`App`.
- Domain-Typen bleiben serde-frei; die DTOs leben im Server (`api`-Modul) und
  sind der Vertrag (snake_case, nur additiv wachsen).
- Schreibende Aktionen erhöhen `revision`; jede Antwort enthält den neuen
  Snapshot. Fehler kommen als JSON `{"error": "..."}` mit 400/409/500, nie als
  Panik.
- Verboten im Server: push/pull/fetch, force, History umschreiben. Erlaubt:
  alles, was die TUI lokal darf (Index, Branch, Commit, Datei im Repo-Root).
- Kein Pfad außerhalb der Allowlist wird geöffnet; Vergleich auf kanonischen
  Pfaden (Windows: `\\?\`-Präfix).

## Struktur

```
crates/commitsmith-server/
  Cargo.toml        # axum 0.8, tokio 1 (rt-multi-thread, macros, net), serde, serde_json
  src/lib.rs        # router(state) -> axum::Router
  src/main.rs       # clap: --port (default 8787), --repo <path>, --repos <a,b>, --help
  src/api.rs        # DTOs: RepoEntry, Snapshot, FieldState, IssueDto, Action, ErrorBody
  src/session.rs    # Session: open/apply/snapshot; SessionManager: eine Session je Prozess
  src/routes.rs     # GET /api/health, /api/repos, /api/snapshot; POST /api/open, /api/close, /api/action
  tests/http.rs     # tower::ServiceExt::oneshot gegen den Router
  tests/architecture.rs  # Server-Manifest ohne ratatui/crossterm; Kern-Manifest ohne axum/tokio
```

## Aktionen (POST /api/action, JSON `{ "action": "...", ... }`)

| Aktion | Felder | Wirkung |
|---|---|---|
| `set_field` | `field` ∈ kind/scope/subject/body/footer/breaking, `value` | setzt das Feld wie die TUI (`Form::set`), validiert neu |
| `pick_type` | `kind` | setzt den Typ, wenn er im Profil existiert, sonst 400 |
| `pick_scope` | `scope` | setzt den Scope |
| `reuse` | `id` | lädt einen Committ aus der History als Vorlage (Typ-Fallback wie TUI) |
| `repair` | – | `repair::repair` über die gerenderte Nachricht, meldet `fixed[]` |
| `commit` | – | formale Prüfung (wie TUI `finish`: repair zuerst, dann Lint), dann `git commit -m`; die git-Ausgabe steht in der Antwort (auch bei Hook-Fehler) |
| `write` | – | wie `commit`, aber nur die Nachricht zurückgeben (kein git commit) |
| `history_basis` | `basis` ∈ auto/tag/branch/recent/next | setzt/wechselt die Release-Basis, baut den Plan neu |
| `history_select` | `id` | wählt einen Commit (Details) |
| `export` | – | schreibt die Release-Notiz in den Repo-Root, Antwort mit Dateiname und Inhalt |
| `open` (eigener Endpunkt) | `repo` | s. Repo-Auswahl |

Snapshot: `revision`, `repo {name, path, branch}`, `config {types[], scopes[],
max_subject, recommended_subject, reference, co_author}`, `form {kind, scope,
subject, body, footer, breaking}`, `issues[]`, `fixed[]`, `history {total,
selected, entries[] {id, short_id, summary, kind, scope, date, author, mark}}`,
`plan {basis, last_tag, headline, lines[]}`, `message` (letzte Meldung).

## Repo-Auswahl

- Config: `repos = ["~/repos/a", "~/repos/b"]` in der User-Config (Pfade mit
  `~` werden expandiert); `--repos a,b` überschreibt für diesen Lauf.
- `GET /api/repos` → `[{name, path, branch, open, error?}]`; jeder Eintrag mit
  `git::open` geprüft, Nicht-Repos mit `error` statt zu fehlen.
- `POST /api/open {"repo": "<path>"}` → Allowlist-Vergleich (kanonisch), dann
  Session öffnen/wechseln; außerhalb der Liste: 400 `not a configured repository`.
- `POST /api/close` → Session schließen.
- Eine Session je Prozess; ein Wechsel schließt die alte. `--repo` öffnet beim
  Start direkt; ohne `--repo` antwortet `/api/snapshot` mit 409 `no repository
  open` und `/api/repos` listet die Auswahl.
- Ohne `repos`-Einträge: leere Liste; Meldung `no repositories configured`.

## Tasks

- [x] **Task 1 — Crate-Gerüst.** `crates/commitsmith-server` mit lib+bin,
  Abhängigkeiten, Architekturtests (Server ohne ratatui/crossterm; Kern ohne
  axum/tokio), `cargo test` unverändert grün.
- [x] **Task 2 — DTOs (`api.rs`).** Serde-DTOs für Snapshot/Action/Error;
  Roundtrip-Tests, unbekannte Aktion/ungültiges Feld → 400.
- [x] **Task 3 — Session (`session.rs`).** `Session::open`, `snapshot`, `apply`
  für alle Composer-Aktionen inkl. revision; Type/Slice: `Form` aus dem Kern,
  `validate_with`, `repair`, `prefill`-Regeln wie in `App` (Footer wahlweise).
  Tests gegen Temp-Repos.
- [x] **Task 4 — Commit-Pfad teilen.** Commit-Logik aus `crates/commitsmith-tui/src/cli/mod.rs`
  (`commit_message`) in den Kern ziehen (`infrastructure::git::commit(root,
  message) -> Result<String, GitError>`, git-Ausgabe auch bei Fehler), CLI ruft
  die Kernfunktion; Tests (Erfolg, Hook-Fehler mit Ausgabe).
- [ ] **Task 5 — History/Release.** `history_basis`, `history_select`, `export`
  auf denselben Kernfunktionen wie `cli::perform` (`build_plan` nach Kern ziehen
  oder aus `application::history` nutzen).
- [x] **Task 6 — Repo-Auswahl.** `repos` in der Config (+ `~`-Expansion),
  `GET /api/repos`, `POST /api/open`, `POST /api/close`, `SessionManager`,
  Allowlist-Prüfung kanonisch; Tests (außerhalb der Liste 400, Wechsel schließt
  alte Session, Nicht-Repo mit `error`).
- [x] **Task 7 — HTTP.** Router mit allen Routen, State `Arc<Mutex<SessionManager>>`,
  git-Aufrufe in `spawn_blocking`; Fehler-JSON; `tower::ServiceExt`-Tests für
  Statuscodes und JSON-Form; `--port/--repo/--repos` in `main.rs`.
- [x] **Task 8 — Doku + Smoke.** README-Abschnitt „Server" mit curl-Flow (health,
  repos, open, set_field, commit), Beispiel-Config; echter Lauf auf
  `127.0.0.1:8787` gegen ein Temp-Repo, mit `curl` durchgespielt.
- [x] **Task 9 — Review** (read-only Subagent), Fixes, Gate, PR.

## Review-Fixes (26.12.)

- **Critical — Allowlist-Subdir:** ein Eintrag, der nur ein Unterverzeichnis
  eines Repos ist, ließ `git::open` das übergeordnete Repo öffnen.
  `repos::root_at` prüft jetzt kanonisch `info.root == path`; `Session::open`,
  `SessionManager::open` (400) und `describe` (`not a git repository root`,
  `path does not exist`) nutzen es; Test dafür.
- `reuse` sucht in derselben History-Liste, die der Snapshot zeigt
  (`history_depth`, Default 500) statt in 50 Commits.
- `SessionManager::with_config`: HTTP-Tests laufen mit `Config::conventional()`
  statt der Maschinen-Config und prüfen exakte Werte (`feat`, `feat: add a thing`).
- `GET /api/repos` liefert `{"repos": [...], "message": …}`; leere Allowlist:
  `"no repositories configured"`.
- `PlanDto.basis` ist jetzt `BasisState {tag | branch | recent{count}}` (Daten),
  `PlanDto.label` bleibt der Anzeigetext; Aktionen nehmen weiter `BasisDto`.
- 404/405 antworten als `{"error": "..."}` (Fallback + Method-Fallback).
- `git::commit` liefert `CommitOutput { stdout, stderr }`: die CLI schreibt die
  Ströme getrennt wie vorher, der Server kombiniert sie für `message`.
- `set_field` auf den Footer übernimmt die TUI-Regel `edited()`: leeren → die
  Branch-Empfehlung kommt zurück.
- `export` mit leerem Fenster → 409 `nothing to export · nothing new in this
  window` (wie die TUI).
- `--port 0` druckt die tatsächlich gebundene Adresse (`local_addr`).
- README: `revision`-Wortlaut (jede erfolgreiche Aktion), `/api/repos`-Form,
  Wurzel-Regel, Hinweis dass Aktionen sequenziell laufen (`/api/health` bleibt frei).
- Offen gelassen: der eine Lock über `git commit` (Hook-Lauf blockiert andere
  Aktionen, nicht health), Poisoning → 500 ohne `unwrap` im Produktionscode,
  `plan.lines` mit heutigem Datum (Export und Pane unterscheiden sich bewusst).

## Review Focus

1. `revision` steigt bei jeder schreibenden Aktion genau einmal; Lesen ändert sie nicht.
2. JSON-Vertrag: snake_case, stabile Feldnamen, Fehler immer `{"error": "..."}`.
3. Allowlist: kein Ausbruch über `..`, Symlinks, Windows-Pfadschreibweisen; `open` mit leerem/ungültigem Repo sauber 400.
4. Kein push/pull/fetch/force im Server-Code (grep im Review).
5. Blocking: keine git-Aufrufe direkt im async Task; keine Mutex über `.await`.
6. Commit-Fehler: git-Ausgabe (Hook, Signing, Pfad-Sperre) kommt im JSON an.
7. Kein Layout/Provider-Drift, keine erfundenen Pfade/IDs.

## Out of scope

- Branches/Staging/Diff-Aktionen (Scheibe 11), PWA/statische Auslieferung (Scheibe 12),
  Token/LAN/TLS, Container/Unraid (Scheibe 13), Auto-Discovery von Repos.

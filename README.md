# commitsmith

Terminal UI for writing and linting Conventional Commits. V2 in progress — see
`docs/superpowers/specs/` and `docs/analysis/`.

## Aufbau

Cargo-Workspace mit drei Crates und der Weboberfläche:

- `crates/commitsmith-core` — Domain (Regeln), Git-Adapter und die terminalfreien
  Application-Teile (Formularzustand, gemeinsamer `Composer` mit den Regeln für
  Type/Footer, Repair und Abschluss, Listen, Fensterlogik, Effekte). Kennt weder
  `ratatui` noch `crossterm` noch `clap`; ein Architekturtest wacht darüber.
- `crates/commitsmith-tui` — die Tasten-Grammatik (`app`), die Darstellung (`ui`), die
  CLI und das Binary `commitsmith` (Composer + `check`).
- `crates/commitsmith-server` — die lokale HTTP-API over demselben Kern
  (`127.0.0.1:8787`, siehe unten) und die Auslieferung der PWA.
- `web/` — die PWA (Vite + TypeScript, ohne Framework).

Hintergrund zum Schnitt: `docs/analysis/2026-12-26-commitsmith-server-client.md`.

## Bauen

```
cargo build
cargo test
cargo run -- --help
cargo run -- check --message "feat(api): add a thing"
```

## Git-Alias

`git smith` startet das laufende Binary, ohne PATH-Eintrag und ohne
Administratorrechte — der Alias steht in der eigenen globalen Git-Konfiguration:

```
commitsmith alias            # git smith -> <Pfad zum Binary>
commitsmith alias cs         # eigener Name
commitsmith alias --remove   # wieder entfernen
```

## Server

`commitsmith-server` bietet denselben Composer, Lint/Commit und die
History/Release-Ansicht als lokale HTTP-API an — für eine spätere Weboberfläche,
aber schon jetzt per `curl` nutzbar. Er bindet nur `127.0.0.1` (erst einmal kein
Token, kein TLS, kein push/pull/fetch) und benutzt denselben Kern wie die TUI.

```
cargo run -p commitsmith-server -- --port 8787 --repo ~/repos/demo
# oder ohne --repo: Repos aus der Allowlist wählen
cargo run -p commitsmith-server -- --repos "~/repos/a,~/repos/b"
```

Die Allowlist kommt aus `repos = ["~/repos/a", "~/repos/b"]` in der
User-Config (`~/.config/commitsmith/config.toml`, `~` wird expandiert) oder aus
`--repos` für diesen Lauf; `--repo` öffnet beim Start direkt. Pfade außerhalb
der Liste werden verglichen (kanonisch) und mit 400 `not a configured repository`
abgelehnt. Einträge müssen Repository-Wurzeln sein: ein Unterverzeichnis eines
Repos wird als `not a git repository root` abgelehnt (git würde sonst das
übergeordnete, nicht gelistete Repo öffnen).

| Route | Wirkung |
|---|---|
| `GET /api/health` | `{"status":"ok","version":"…"}` |
| `GET /api/repos` | Allowlist als `{"repos": [{name, path, branch, open, error}], "message": …}`; leer: `message: "no repositories configured"` |
| `POST /api/open` | `{"repo": "<path>"}` — öffnet/wechselt, Antwort ist der Snapshot |
| `POST /api/close` | schließt die Session (`{"closed": true}`) |
| `GET /api/snapshot` | aktueller Zustand; 409 `no repository open` ohne Session |
| `POST /api/action` | eine Aktion, Antwort ist der neue Snapshot |

Aktionen: `set_field` (`field`: `kind`/`scope`/`subject`/`body`/`footer`/`breaking`,
`value`), `pick_type`, `pick_scope`, `reuse` (`id`), `repair`, `commit`, `write`,
`history_basis` (`basis`: `auto`/`tag`/`branch`/`recent`/`next`), `history_select`
(`id`), `export`, `checkout` (`name`), `create_branch` (`name`), `stage`/`unstage`
(`paths`; bei Umbenennungen beide Pfade `origin` und `path` wie in der TUI),
`diff` (`path`, `staged`), `refresh` (liest Branch, Dateien, History und Plan
neu — für Änderungen außerhalb des Servers). Der Snapshot enthält `revision`
(jede erfolgreiche Aktion erhöht sie genau einmal, auch `diff`/`history_select`/
`refresh`; `GET /api/snapshot` ändert sie nicht), `repo`,
`config`, `form`, `issues`, `fixed`, `history`, `plan`, `branches` (`name`,
`head`, `remote`, `upstream`, `ahead`, `behind`), `files` (`path`, `origin`,
`index`, `worktree`, `staged`: `staged`/`partial`/`unstaged`), `diff` (`path`,
`staged`, `text`; jeder Schreibzugriff schließt ihn) und `message`. Fehler sind
immer `{"error": "..."}` mit 400 (ungültige Anfrage), 409 (Zustand, z. B.
Lint-Fehler beim `write`/`commit`, nichts zu committen, git lehnt Branch ab),
500 — auch unbekannte Routen (404) und falsche Methoden (405). Aktionen laufen
nacheinander auf dem Blocking-Pool: ein langsamer Hook hält andere Aktionen auf,
`/api/health` bleibt frei.

```
curl -s http://127.0.0.1:8787/api/health
curl -s http://127.0.0.1:8787/api/repos
curl -s -X POST http://127.0.0.1:8787/api/open -H 'content-type: application/json' \
  -d '{"repo": "/home/marc/repos/demo"}'
curl -s -X POST http://127.0.0.1:8787/api/action -H 'content-type: application/json' \
  -d '{"action":"set_field","field":"subject","value":"add a thing"}'
curl -s -X POST http://127.0.0.1:8787/api/action -H 'content-type: application/json' \
  -d '{"action":"write"}'
curl -s -X POST http://127.0.0.1:8787/api/action -H 'content-type: application/json' \
  -d '{"action":"commit"}'
curl -s -X POST http://127.0.0.1:8787/api/action -H 'content-type: application/json' \
  -d '{"action":"export"}'
```

## PWA (Weboberfläche)

Der Server liefert eine kleine PWA aus (`web/`, Vite + TypeScript, ohne
Framework): Repo-Auswahl per Knopf, Composer mit Lint/Repair/Write/Commit,
Branches/Staging/Diff und History/Release mit Export.

```
cd web && npm ci && npm run build      # baut nach web/dist
cd .. && cargo run -p commitsmith-server -- --repo ~/repos/demo
# Browser: http://127.0.0.1:8787/
```

Der Server sucht die Oberfläche in dieser Reihenfolge: `--web-dir <pfad>`, dann
`web/` neben dem Binary (so liegt sie im Release-Paket), dann `web/dist` im
Arbeitsverzeichnis. Ohne Oberfläche antwortet er nur auf die API. Die API bleibt
immer unter `/api/...` (auch die 404 dort sind JSON); alle anderen Pfade liefern
Dateien aus dem Web-Verzeichnis, unbekannte Client-Routen `index.html`
(SPA-Fallback, nie für fehlende Assets). Ein Service Worker cached die Shell;
Schreibzugriffe gehen nie offline. Im Browser gemerkt wird der zuletzt
geöffnete Repo-Pfad (`localStorage`), automatisch geöffnet nur, wenn er in
`/api/repos` steht.

## Releases

Ein Tag `vX.Y.Z` (muss zur Version in `Cargo.toml` passen) startet den
Release-Workflow: erst läuft der Gate auf Linux und Windows, dann werden drei
Pakete gebaut, das Binary darin auf dem jeweiligen Runner gestartet und
geprüft, und alles mit `SHA256SUMS` veröffentlicht:

- `commitsmith-<version>-x86_64-unknown-linux-gnu.tar.gz` (braucht aktuelles glibc)
- `commitsmith-<version>-x86_64-unknown-linux-musl.tar.gz` (statisch, läuft überall)
- `commitsmith-<version>-x86_64-pc-windows-msvc.zip`

Jedes Paket enthält beide Binaries (`commitsmith` und `commitsmith-server`), die PWA unter `web/`, README und LICENSE. Ein manueller Lauf
(`workflow_dispatch` mit Tag-Eingabe) baut und verpackt nur — er veröffentlicht
nichts. Entpacken, `sha256sum -c SHA256SUMS`, das Binary in ein eigenes
Verzeichnis auf dem `PATH` legen (`~/bin` bzw. `%USERPROFILE%\bin`): es gibt
keinen Installer und es braucht keine Administratorrechte.


# commitsmith

Writing and linting Conventional Commits in a local web UI: `commitsmith-server`
serves the API and the PWA; the browser is the application.

## Aufbau

Zwei Teile plus die Doku:

- `backend/` — Cargo-Workspace mit zwei Crates:
  - `backend/crates/commitsmith-core` — Domain (Regeln), Git-Adapter und die
    terminalfreien Application-Teile (Formularzustand, `Composer` mit den Regeln
    für Type/Footer, Repair und Abschluss, Listen, Fensterlogik, Effekte).
    Kennt weder ein HTTP-Framework noch `clap`; Architekturtests wachen darüber.
  - `backend/crates/commitsmith-server` — die lokale HTTP-API
    (`127.0.0.1:8787`, siehe unten), das Binary `commitsmith-server` und die
    Auslieferung der PWA.
- `frontend/` — die PWA (Vite + TypeScript, ohne Framework).

Die frühere TUI (`commitsmith`-Binary, `check`, `hooks`, `alias`, `update`) ist
entfernt; die Weboberfläche ersetzt sie. Hintergrund zum Schnitt:
`docs/analysis/2026-12-26-commitsmith-server-client.md`.

## Bauen

```
cd backend
cargo build
cargo test
```

## Server

`commitsmith-server` bietet den Composer, Lint/Commit und die History/Release-
Ansicht als lokale HTTP-API an — für die PWA und per `curl` nutzbar. Er bindet
standardmäßig `127.0.0.1:8787`; für LAN-Betrieb gibt es `--host` mit
Token-Pflicht (siehe „Betrieb im LAN“). TLS terminiert ein Reverse Proxy davor.
Fernzugriffe gibt es bewusst nur als drei ausdrückliche Aktionen im
Branches-Bereich der PWA: Fetch, Pull (`--ff-only`, kein Merge-Commit) und
Push (nie Force); alles andere (`git push`/`pull`/`fetch` frei aus dem Server,
Force, automatische Merges) bleibt ausgeschlossen — der Architekturtest wacht
darüber.

```
cd backend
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

Für die Auswahl per Dialog („Repo wählen…“ in der PWA) gibt es die
**Suchwurzeln**: `--browse-root <pfad>` (wiederholbar; ohne Angabe ist das
Home-Verzeichnis die einzige Wurzel). Innerhalb dieser Wurzeln darf der Dialog
blättern, und `POST /api/open` nimmt jeden dort liegenden Repo-Root an — auch
ohne Allowlist-Eintrag; außerhalb bleibt es bei `not a configured repository`.
Die Wurzeln werden kanonisch verglichen (`..`/Symlinks lösen sich auf), der
Dialog zeigt nur Unterordner (Punkt-Namen per Pfadfeld), und `/api/browse`
liegt wie jede andere `/api`-Route außer `/api/health` hinter Token und
Host-Prüfung.

| Route | Wirkung |
|---|---|
| `GET /api/health` | `{"status":"ok","version":"…"}` |
| `GET /api/repos` | Allowlist als `{"repos": [{name, path, branch, open, error}], "message": …}`; leer: `message: "no repositories configured"` |
| `GET /api/browse[?path=…]` | Ordnerliste für den Repo-Dialog: `{"path", "parent", "repo", "roots", "entries": [{name, path, repo}]}`; 400 `no browse roots configured` / `outside the browse roots` / `no such directory: …` / `cannot read …` / `bad query: …` |
| `POST /api/open` | `{"repo": "<path>"}` — öffnet/wechselt, Antwort ist der Snapshot |
| `POST /api/close` | schließt die Session (`{"closed": true}`) |
| `GET /api/snapshot` | aktueller Zustand; 409 `no repository open` ohne Session |
| `POST /api/action` | eine Aktion, Antwort ist der neue Snapshot |

Aktionen: `set_field` (`field`: `kind`/`scope`/`subject`/`body`/`footer`/`breaking`,
`value`), `pick_type`, `pick_scope`, `reuse` (`id`), `repair`, `commit`, `write`,
`history_basis` (`basis`: `auto`/`tag`/`branch`/`recent`/`next`), `history_select`
(`id`), `export`, `checkout` (`name`), `create_branch` (`name`), `stage`/`unstage`
(`paths`; bei Umbenennungen beide Pfade `origin` und `path`),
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

## Betrieb im LAN

Der Server bindet ohne weitere Angaben `127.0.0.1`. Ein anderer `--host` (z. B.
`0.0.0.0`) startet nur **mit Token-Datei** — ohne sie bricht der Start mit einer
Meldung ab:

```
install -m 700 -d ~/.config/commitsmith
openssl rand -hex 32 > ~/.config/commitsmith/token
chmod 600 ~/.config/commitsmith/token
commitsmith-server --host 0.0.0.0 --port 8787 \
    --allowed-host unraid.lan \
    --token-file ~/.config/commitsmith/token \
    --repos "~/repos/a,~/repos/b"
```

- **Token:** Die Datei hält ein einzelnes Wort (Zeilenende erlaubt). Jede
  `/api/*`-Route außer `/api/health` verlangt dann
  `Authorization: Bearer <token>`; sonst antwortet der Server `401` mit
  `WWW-Authenticate: Bearer` und `{"error":"unauthorized: a bearer token is
  required"}` — auch für unbekannte API-Pfade (kein Routen-Leak). Der Vergleich
  ist konstantzeitig (bei gleicher Länge; die Länge lässt sich unterscheiden);
  der Token wird nie geloggt und nicht in die Startzeile geschrieben. Die Datei
  darf nur sichtbares ASCII enthalten (Buchstaben, Ziffern, `- . _ ~ + / =`) —
  alles andere würde zwar starten, aber nie passen. Die PWA hat dafür ein
  Token-Feld in der Kopfzeile (bleibt im Browser gespeichert, `localStorage`).
  Das statische Shell (`/`, Assets) bleibt frei zugänglich — es enthält keine
  Repo-Daten — und wird mit strenger CSP (`default-src 'self'`), `nosniff` und
  `no-referrer` ausgeliefert.
- **Host-Prüfung (DNS-Rebinding):** Jenseits von Loopback gilt nur, was im
  `Host`-Header als `localhost`, IP-Literal (`192.168.x.y:8787`, `[::1]:8787`)
  oder als mit `--allowed-host` genannter Name kommt; sonst `403`
  `{"error":"host not allowed"}`. Namen, unter denen du den Server im LAN
  ansprichst, also mit `--allowed-host` eintragen.
- **TLS/HTTPS:** Die PWA braucht einen Secure Context (Service Worker,
  Installation) — das geht mit `localhost` oder HTTPS. Für LAN-Zugriff also ein
  Reverse Proxy davor, z. B. Caddy:

  ```
  commitsmith.lan {
      reverse_proxy 127.0.0.1:8787
  }
  ```

  Der Proxy hält das Zertifikat; der Server bleibt auf `127.0.0.1` und braucht
  kein Token. Ohne Proxy geht auch `localhost` plus SSH-Tunnel vom Handy
  (`ssh -L 8787:127.0.0.1:8787 host`). Der Server selbst kann kein TLS.
- **Container:** Das `Dockerfile` baut PWA und Server und packt beides in ein
  schlankes Debian-Image mit `git` (Nicht-root-Benutzer, `web/` neben dem
  Binary). Token und Repos werden gemountet:

  ```
  docker build -t commitsmith-server .
  docker run -d --name commitsmith -p 8787:8787 \
      -v ~/.config/commitsmith/token:/run/secrets/commitsmith-token:ro \
      -v ~/repos:/repos \
      commitsmith-server
  ```

  Als Compose:

  ```yaml
  services:
    commitsmith:
      build: .
      ports: ["8787:8787"]
      volumes:
        - ~/.config/commitsmith/token:/run/secrets/commitsmith-token:ro
        - ~/repos:/repos
      restart: unless-stopped
  ```

  Zusätzliche Server-Flags (`--allowed-host`, weitere `--repos`) ersetzen das
  `CMD` des Images — hinten anhängen bzw. in Compose `command:` schreiben:

  ```
  docker run ... commitsmith-server --host 0.0.0.0 --port 8787 --repos /repos \
      --token-file /run/secrets/commitsmith-token --allowed-host unraid.lan
  ```

  **Git im Container:** Der Server ruft `git commit` auf. Dafür braucht git im
  Container eine Identität (`user.name`/`user.email`) und Schreibrechte an den
  Repos. Bewährt: Container mit `--user "$(id -u):$(id -g)"` starten (dann passt
  der Eigentümer der gemounteten Repos, und git akzeptiert sie ohne
  `safe.directory`-Eintrag) und die Git-Konfiguration hineinreichen:

  ```
  -v ~/.gitconfig:/home/commitsmith/.gitconfig:ro
  ```

  Alternativ die Identität repo-lokal setzen oder im gemounteten Git-Config
  `safe.directory = /repos` eintragen.

  **Stand:** Das Image ist bisher **nicht gebaut oder ausgeführt** (auf der
  Entwicklungsmaschine läuft kein Docker-Daemon) und nicht Teil der CI. Geprüft
  sind nur die beiden Schritte, die es ausführt: `npm run build` und
  `cargo build --release --locked -p commitsmith-server`. Der Container selbst
  ist ungeprüft — bitte beim ersten Einsatz Rückmeldung, was fehlt.

## PWA (Weboberfläche)

Der Server liefert eine kleine PWA aus (`frontend/`, Vite + TypeScript, ohne
Framework): Repo-Auswahl per Auswahlliste und Dialog („Repo wählen…“ mit
Ordnerliste, Pfadfeld, „Übergeordnet“, Repo-Badges und den Suchwurzeln als
Sprungmarken; Esc/Klick daneben schließt), Composer mit
Lint/Repair/Preview/Commit, Amend, automatischem Tag nach Commit,
Branches/Staging/Diff-Viewer mit Branch-Wizard und Fetch/Pull/Push,
History/Release mit Export, Reflog-Reset, Cherry-pick und Bisect, Stash-Karte,
Merge/Rebase mit Vorschau und Konflikt-Auflösung (Meine/Ihre/Beide),
Live-Aktualisierung und einer Einstellungsseite (Regeln, Repositories,
Git-Identität). Die aktive Server-Version steht als Badge in der Kopfzeile
und auf der Einstellungsseite.

```
cd frontend && npm ci && npm run build      # baut nach frontend/dist
cd ../backend && cargo run -p commitsmith-server -- --repo ~/repos/demo
# Browser: http://127.0.0.1:8787/
```

Der Server sucht die Oberfläche in dieser Reihenfolge: `--web-dir <pfad>`, dann
`web/` neben dem Binary (so liegt sie im Release-Paket), dann `frontend/dist` im
Arbeitsverzeichnis. Ohne Oberfläche antwortet er nur auf die API. Die API bleibt
immer unter `/api/...` (auch die 404 dort sind JSON); alle anderen Pfade liefern
Dateien aus dem Web-Verzeichnis, unbekannte Client-Routen `index.html`
(SPA-Fallback, nie für fehlende Assets). Ein Service Worker cached die Shell;
Schreibzugriffe gehen nie offline. Im Browser gemerkt wird der zuletzt
geöffnete Repo-Pfad (`localStorage`), automatisch geöffnet nur, wenn er in
`/api/repos` steht. Läuft der Server mit Token, trägt das Feld „Token“ in der
Kopfzeile den Bearer-Token ein (gespeichert in `localStorage`); ohne Token zeigt
die Fehlerleiste die 401-Meldung des Servers.

## Releases

Ein Tag `vX.Y.Z` (muss zur Version in `backend/Cargo.toml` passen) startet den
Release-Workflow: erst läuft der Gate auf Linux und Windows, dann werden drei
Pakete gebaut, das Binary darin auf dem jeweiligen Runner gestartet und
geprüft, und alles mit `SHA256SUMS` veröffentlicht:

- `commitsmith-<version>-x86_64-unknown-linux-gnu.tar.gz` (braucht aktuelles glibc)
- `commitsmith-<version>-x86_64-unknown-linux-musl.tar.gz` (statisch, läuft überall)
- `commitsmith-<version>-x86_64-pc-windows-msvc.zip`

Jedes Paket enthält `commitsmith-server`, die PWA unter `web/`, README und LICENSE. Ein manueller Lauf
(`workflow_dispatch` mit Tag-Eingabe) baut und verpackt nur — er veröffentlicht
nichts. Entpacken, `sha256sum -c SHA256SUMS`, das Binary in ein eigenes
Verzeichnis auf dem `PATH` legen (`~/bin` bzw. `%USERPROFILE%\bin`): es gibt
keinen Installer und es braucht keine Administratorrechte.


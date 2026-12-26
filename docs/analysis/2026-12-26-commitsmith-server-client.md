# commitsmith Server/Client — Analyse und Empfehlung (26.12.)

> Status: **Analyse, nichts gebaut.** Grundlage: V2 @ `ecb7682` (Scheiben 1–5, 415 Tests,
> ~14.400 Zeilen). Zahlen sind gemessen (`wc -l`, `grep`), nicht geschätzt.

## Die Frage

Kann commitsmith mit einer Server/Client-Architektur aus dem Browser bedient werden
(PWA), und ist es sinnvoll, **Core/Server** in ein eigenes Repository zu legen und
**TUI + PWA** in ein zweites?

Kurzantwort: ja, Server/Client ist der richtige Weg — und zwar mit **einem** Dienst, der
echtes git auf dem Rechner ausführt, statt git in den Browser zu verlagern. Die
Repotrennung entlang „Core/Server ↔ Clients" ist architektonisch stimmig, aber zum
jetzigen Zeitpunkt teurer als sie einbringt; ich empfehle, zuerst im bestehenden Repo
einen Cargo-Workspace mit Crates zu schneiden und die physische Trennung erst nach dem
ersten stabilen Protokoll zu vollziehen.

## Was die Codebasis heute hergibt

| Schicht | Zeilen | Rolle heute | Für den Server nutzbar |
|---|---:|---|---|
| `domain` | 5.330 | reine Regeln (Commit, Validate, Repair, Release, History, Workspace-Parser, Text, Slugs) | **unverändert**, keine I/O-Abhängigkeiten (Architekturtest erzwingt das) |
| `application` | 4.129 | `App`: Zustand + Tasten-Grammatik + Effekt-Warteschlange | teils: `form` (401), `history` (197), `workspace` (130), `window` (97), `overlay` (119) sind UI-frei; `mod.rs` (1.488) ist Tastaturlogik der TUI |
| `infrastructure` | 1.923 | git-Adapter (16 öffentliche Funktionen, nur git-CLI), Config, Prozess, Uhr | **unverändert**, aber synchron (blockierend) |
| `ui` | 2.058 | ratatui-Darstellung, Theme, Form-Layout | nein (TUI-spezifisch) |
| `cli` | 902 | `perform` (führt `Effect` aus), Composer-Abschluss, `check` | `perform` als Vorbild; `check`-Lint-Kern wiederverwendbar |
| `main.rs` | 96 | clap, Startreihenfolge | Vorbild für einen zweiten `bin` |

Was positiv überrascht:

- **`App` kennt keine Terminaltypen.** Die Tasten kommen als eigener `application::input::Key`
  (97 Zeilen) herein; `crossterm`/`ratatui` stehen nur in `ui`/`cli`. Ein Server kann
  `App::handle_key` also grundsätzlich selbst füttern.
- **Die Effekt-Warteschlange ist schon da.** `Effect { Refresh, Checkout, CreateBranch,
  Stage, Unstage, LoadDiff, Plan{…}, Export{…} }` trennt Zustand und Schreibzugriff; die
  TUI ruft nur `executor(app, effect)` und zeichnet neu. Ein Server könnte denselben
  Executor benutzen (`cli::perform`), nur die Antwort statt des Terminals zurückgeben.
- **`serde` ist bereits Abhängigkeit** (Config), aber **kein Domain-Typ leitet `Serialize`
  ab** — es braucht also eine DTO-Schicht (siehe unten), was auch sauberer ist.
- **Kein Async-Runtime heute.** axum + tokio kämen neu dazu; `git`-Aufrufe sind
  blockierend und gehören in `spawn_blocking` (oder einen Worker-Thread).

Kernbefund: Der teuerste Teil einer Web-Fassung ist **nicht** git und **nicht** die
Regeln — beides ist fertig und testbar. Es ist die Bedienoberfläche (Tasten-Grammatik →
Formular/Clients) und der Zustandsabgleich zwischen Client und Server.

## Zielbild

```
 Browser (PWA, Handy/Laptop)            Terminal (TUI)        git commit-msg → check
            │  HTTPS/WS                         │                        │
            ▼                                   │                        │
   ┌──────────────────────┐                     │                        │
   │ commitsmith-server   │  HTTP/JSON + SSE    │                        │
   │  Session je Repo     │◄────────────────────┘                        │
   │  Token, Binding      │                                              │
   └──────────┬───────────┘                                              │
              │ dieselben Module: domain, infrastructure, application    │
              ▼                                                           ▼
          git CLI auf echten Repositories                commitsmith check (bleibt CLI)
```

- Der Server läuft dort, wo die Repositories liegen (lokal auf dem Laptop oder auf dem
  Unraid für die eigenen Repos). Er **synthetisiert keine Tastendrücke**, sondern bietet
  Aktionen an (unten). Die TUI bleibt vollwertig und braucht **keinen** Server.
- Kein Netz-git: Der Server fasst nur das lokale Repo an (Status, Index, Branches,
  Commits, Tags, Datei schreiben). Kein push/pull/fetch, keine Credentials.

## Schnittstellen-Varianten

**S1 — Key-Protokoll (billigster Prototyp).** Der Server hält je Session ein `App` und
nimmt Ereignisse wie `{"key":"Char(e)"}` entgegen, ruft `handle_key`, führt Effekte mit
`perform` aus und schickt den Zustand zurück. Vorteil: fast kein neuer Kern-Code.
Nachteile: Das Protokoll ist die TUI-Grammatik (Buchstaben, Modi, Fokus) — jede
Web-Oberfläche müsste eine Tastatur emulieren, Textfelder zeichenweise schicken, und
Fehler kommen nur als Footer-Text statt als strukturierte Antwort. Als Wegwerf-Prototyp
tauglich, als Produkt nein.

**S2 — Aktions-Protokoll (empfohlen).** Eine kleine `service`-Schicht über denselben
Modulen, mit serde-DTOs und Aktionen statt Tasten:

| Bereich | Aktionen (Auszug) | Antwort |
|---|---|---|
| Session | `open(repo)`, `snapshot()` | Repo-Info, Branches, Dateien, Config, Regeln |
| Composer | `set_field`, `move_cursor`, `pick_type`, `reuse(id)`, `repair`, `commit`, `write` | Formularzustand, `issues[]`, `fixed[]`, Commit-Ergebnis (inkl. git-Ausgabe) |
| Branches | `checkout(name)`, `create(name)` | neue Branchliste, Meldung |
| Staging | `stage(paths)`, `unstage(paths)`, `diff(path, staged)` | neue Dateiliste, Diff-Text |
| History | `select(id)`, `section(history)`, `basis(next)`, `export()` | Log-Zeilen, Details, Release-Text, Dateiname |
| Zustand | `subscribe` (SSE) oder `refresh` | Snapshot + `revision` (jede Änderung erhöht sie) |

Der Server ruft dabei nicht `App` auf, sondern eine eigene `Session`, die `domain`,
`infrastructure` und die UI-freien `application`-Teile (`form`, `history::Basis`,
`workspace`-Listen, `window`) benutzt; die Effekte werden direkt ausgeführt und ihr
Ergebnis in die Antwort gelegt. `App` und `ui` bleiben für die TUI unangetastet.
`check` wird zum Kern `check::lint_text` + dünner Binary-Wrapper.

**S3 — Frontend: TypeScript oder Rust/WASM.** Der Client ist eine PWA: Manifest,
Service Worker (Cache der Shell), HTTPS nötig. In Frage kommen:
- **TypeScript** (z. B. Vite + Solid/Svelte/React, oder ohne Framework): schneller
  gebaut, ausgereiftes Ökosystem, kleinste Bundle-Größe, viele Beispiele für
  Formulare/Listen/Toasts. Zweite Sprache im Projekt.
- **Leptos oder Dioxus** (Rust → WASM, Trunk): ein Stack, DTO-Typen könnten über ein
  gemeinsames Crate geteilt werden (`serde`), aber mehr Tooling-Reibung (WASM-Debugging,
  Bundle-Größe ~0,5–1 MB, Service-Worker-Glue bleibt Handarbeit) und weniger fertige
  Bausteine für ein Formular-lastiges UI.
Empfehlung: **TypeScript** für die PWA; die geteilte Wahrheit ist das JSON-Protokoll,
nicht die Sprache. (Wenn „alles Rust" ein Ziel an sich ist, ist Leptos die erste Wahl —
das ändert die Server-Seite nicht.)

## Betrieb, Schutz, Grenzen

- **Binding:** Default `127.0.0.1:8787`; LAN nur per ausdrücklichem Flag
  (`--host 0.0.0.0`) und **mit Token** (`--token-file`, Header `Authorization: Bearer`).
  Kein Cookie-Auth → keine CSRF-Frage; zusätzlich `Host`-Header prüfen (DNS-Rebinding).
- **HTTPS:** Service Worker und Installierbarkeit gibt es nur im Secure Context. Für
  LAN-Zugriff also Reverse Proxy mit Zertifikat (Caddy/Traefik) oder — für den Anfang —
  `localhost` plus SSH-Tunnel vom Handy. Ein Web-Terminal (`ttyd`) braucht das nicht,
  ist aber auch keine PWA.
- **Was der Server darf:** alles, was die TUI heute darf (Index ändern, Branch wechseln,
  Commit anlegen, Datei im Repo-Wurzelverzeichnis schreiben). Bewusst **nicht**:
  push/pull/fetch, History umschreiben, force. Das ist dieselbe Vertrauensgrenze wie
  heute beim lokalen Nutzer; der Token schützt nur den Zugang zu dieser Grenze.
- **Hooks:** `git commit` kann `pre-commit`/`commit-msg`-Hooks ausführen (langsam,
  fehlerhaft). Die Antwort muss die git-Ausgabe durchreichen — wie `finish()` es für
  `--commit` schon tut.
- **Gleichzeitigkeit:** Zwei Tabs oder TUI + Browser auf demselben Repo: Der Server
  arbeitet auf dem echten Repo; ein `revision`-Zähler (oder Neulesen nach jedem Effekt)
  verhindert, dass ein Client mit veraltetem Index weiterarbeitet. Kein Locking nötig,
  git selbst lehnt kollidierende Index-Schreibzugriffe ab.
- **Nicht-Ziele fürs Erste:** Multiuser, Rollen, mehrere Arbeitsverzeichnisse je Session,
  Websocket-Live-Updates für fremde Änderungen (z. B. `git status` von außen).

## Repository-Aufteilung

Die vorgeschlagene Naht — **Core/Server** auf der einen, **TUI + PWA** auf der anderen
Seite — ist die richtige fachliche Grenze: Beide Oberflächen sind Konsumenten desselben
Protokolls bzw. derselben Kern-Crates; der Server gehört zum Kern, weil nur er ihn
ausführt. Die Frage ist nur, *wann* man schneidet.

**R1 — Ein Repo, Cargo-Workspace (Empfehlung für jetzt).**
```
commitsmith-v2/
  crates/commitsmith-core/   domain, application(UI-frei), infrastructure, Config
  crates/commitsmith-tui/    application::App + ui + cli + check-Binary
  crates/commitsmith-server/ axum, service-Schicht, bin (später)
  web/                       PWA (TS), im selben Repo gebaut/ausgeliefert
```
Ein Gate, ein Tag, atomare PRs über die Grenze hinweg (Protokoll + Server + Client in
einem Commit), ein Ort für Architekturtests und gemeinsame Tests. `cargo test` bleibt
ein Befehl. Heute ist `ui` in `lib.rs` mit drin (ratatui in den Lib-Deps) — der Schnitt
macht die Kern-Crate frei von `ratatui`/`clap`, das ist schon für sich ein Gewinn.

**R2 — Zwei Repos (Marcs Vorschlag).**
- `commitsmith-core` (oder `commitsmith-server`): Kern-Crates + Server-Binary, eigenes
  Release, eigenes CI.
- `commitsmith` (der alte Name): TUI + PWA, hängt an einer Version der Kern-Crate
  (crates.io oder git-Tag).
Vorteile: klare Publikumsgrenzen („Server-Betreiber" vs „Bedienende"), kleinere Checkouts,
TUI und PWA können unabhängig versioniert werden.
Kosten: **jede Protokoll- oder Kern-Änderung wird ein Zwei-Repo-Tanz** (erst Kern
veröffentlichen, dann Clients anheben); die Protokollphase ist genau die Zeit, in der
sich das Protokoll am häufigsten ändert. Zwei CIs, zwei Issue-Tracker, zwei READMEs;
Cross-Repo-Tests nur über eine gepinnte Version; lokale Entwicklung braucht
`[patch] path = …` oder ein gemeinsames Workspace-Repo (…das dann wieder R1 ist).
Der Server wird mit der Kern-Crate gemeinsam ausgeliefert, sein Release ist also an
deren Version gebunden — die Trennung innerhalb von R2 bringt fast nichts.

**R3 — Drei Repos (Kern, Server, Clients).** Mehr Koordination ohne erkennbaren Nutzen
für einen Betreuer. Nicht empfehlen.

**Warum nicht jetzt schneiden.** In der jetzigen Phase (Protokoll entsteht, Server
existiert noch nicht) kostet R2 bei jedem Schritt doppelte Arbeit, ohne einen Nutzer zu
gewinnen. Die Umkehrung ist billig: ein Crate-Ordner aus einem Workspace auszulagern
und die Historie mitzunehmen (`git filter-repo --path crates/commitsmith-core`) ist ein
Nachmittag, sobald das Protokoll steht. Der Name ist ohnehin noch beweglich
(`commitsmith-v2` → `commitsmith`, V1 archivieren).

**Wenn trotzdem jetzt zwei Repos:** dann bitte die Naht genau wie vorgeschlagen
(Core+Server zusammen, TUI+PWA zusammen), die Kern-Crate nicht über crates.io, sondern
über Git-Tags pinnen, und Protokolltyp in einem eigenen, versionierten Modul
(`commitsmith-core::api`) halten, das nur additiv wächst.

## Grober Aufwand (in Scheiben, nicht Stunden)

| Schritt | Inhalt | Größe (Vergleich) |
|---|---|---|
| A. Workspace-Schnitt | `crates/` anlegen, `lib.rs` aufteilen, ratatui/clap raus aus dem Kern, Architekturtests umziehen, CHECK-CLI-Kern nach core | klein–mittel (wie Scheibe 1) |
| B. Server-Kern | `service`-Schicht (Aktionen + Snapshot + revision), axum, Token, Binding, git in `spawn_blocking`, HTTP-Tests mit `tower::ServiceExt` | mittel (wie Scheibe 3/4) |
| C. PWA | Manifest/Worker, Composer, Branches/Staging, History/Release, responsive, offline-Shell | groß (neue Oberfläche, neue Sprache) |
| D. Betrieb | Container/Service auf dem Unraid, Reverse Proxy/TLS, README | klein, sobald B steht |
| E. Repo-Split (falls) | `filter-repo`, CI umziehen, Versionen pinnen | klein |

Reihenfolge: A → B (per `curl` nutzbar, auch ohne PWA) → C → D; E nur nach stabilem
Protokoll.

## Offene Entscheidungen

1. **Repo-Struktur jetzt:** R1 (Workspace im jetzigen Repo) oder direkt R2 (zwei Repos)?
2. **Frontend:** TypeScript oder Leptos/Dioxus?
3. **Erster Server-Umfang:** nur Composer + `check`-Ergebnis (kleinster Schnitt) oder
   gleich Branches/Staging/History?
4. **Wo läuft er:** lokal auf dem Rechner (Repos liegen dort) oder als Dienst auf dem
   Unraid (dann müssten die Repos dorthin)?
5. **Zugang:** nur `localhost`/SSH-Tunnel oder LAN mit Reverse-Proxy-TLS?

## Empfehlung in einem Satz

Server/Client ist die richtige Richtung, und der Schnitt „Core+Server | TUI+PWA" ist die
richtige Naht — aber erst als **Cargo-Workspace im bestehenden Repo** (R1, Schritt A),
dann Server (B), dann PWA (C), und die physische Repotrennung (R2/E) erst, wenn das
Protokoll ein paar Wochen im Alltag gehalten hat.

## Entscheidungen von Marc (26.12.)

- **Repo-Struktur: R1** — Cargo-Workspace im jetzigen Repo; Split in eigene Repos erst
  nach stabilem Protokoll.
- **Erster Server-Umfang (schmal):** Composer + Lint/Commit + History/Release. Branches,
  Staging und Diff kommen später.
- **Frontend: TypeScript mit Vite**, schlank.
- Offen und beim Bauen zu klären: wo der Dienst läuft (lokal vs. Unraid) und der Zugang
  (`localhost`/Tunnel vs. LAN mit TLS). **Nachtrag:** Zugang für den Anfang `localhost`
  (Marc, 26.12.), also kein TLS/Reverse-Proxy in der ersten Ausbaustufe.
- **Umgesetzt (26.12., Scheibe 6):** R1 als Cargo-Workspace — `crates/commitsmith-core`
  (Domain, Infrastruktur, terminalfreie Application: `form`, `history`, `workspace`,
  `window`, `overlay`, `input`, `repo`; `Field` und `Effect`) und `crates/commitsmith-tui`
  (`app` mit dem alten `App`, `ui`, `cli`, Binary `commitsmith`). Kern-Manifest ohne
  `ratatui`/`crossterm`/`clap`, per Architekturtest abgesichert.
- **Server (Marc, 26.12.):** eigenes Crate `crates/commitsmith-server` (lib + bin),
  Bindung `127.0.0.1:8787`, für den ersten MVP nur `localhost` (kein Token, kein TLS).
- **Repo-Auswahl in der Weboberfläche (Marc, 26.12.):** ein Repo per Knopfdruck laden.

## Repo-Auswahl (Entwurf, 26.12.)

Der Server startet **ohne** festes Repo; die Weboberfläche zeigt eine Auswahl und
öffnet eines per Klick. Damit der Server nicht beliebige Pfade öffnen kann, ist die
Liste eine **Allowlist** aus der Config (`repos = [...]`, Pfade dürfen `~` enthalten):

```toml
repos = ["~/repos/commitsmith-v2", "~/repos/tools/commitsmith"]   # in der User-Config
```

Aktionen/Endpunkte:

| Aktion | Antwort |
|---|---|
| `GET /api/repos` | `[{name, path, branch, open, error?}]` — jeder Eintrag der Allowlist mit `git::open` geprüft; was kein Repo ist, kommt mit `error` statt zu fehlen |
| `POST /api/open` `{repo: "<path aus der Liste>"}` | öffnet (oder wechselt auf) die Session dieses Repos: Snapshot mit `revision`, Branches, Dateien, Config, Regeln. Ein Pfad, der nicht in der Allowlist steht, ist 400 (`not a configured repository`) — es gibt keinen Weg, einen freien Pfad zu öffnen |
| `POST /api/close` | schließt die Session; die Liste bleibt |

Verhalten:

- Der Server hält **eine** Session (ein Repo) je Prozess; ein Wechsel schließt die alte
  Session und öffnet die neue. Mehrere Tabs sehen dieselbe Session, unterschieden nur
  über `revision`.
- Die Weboberfläche merkt sich das zuletzt geöffnete Repo (`localStorage`) und fragt es
  beim Start automatisch an; ist es weg, bleibt die Auswahl stehen.
- `commitsmith-server --repo <path>` öffnet beim Start direkt ein Repo (für Dienst-Runs
  mit einem festen Repo); `--repos <a>,<b>` überschreibt die Allowlist auf der
  Kommandozeile. Ohne `--repo` startet der Server auf der Auswahl.
- Ohne Einträge in `repos` ist die Liste leer; die Oberfläche sagt das (`no repositories
  configured — add repos = [...] to your config`) statt eines leeren Dialogs.
- Der Picker ist Teil der PWA (Scheibe 11); die Server-Endpunkte kommen schon in
  Scheibe 9, damit sie per `curl` prüfbar sind (`curl localhost:8787/api/repos`).

Später möglich, aber nicht in Scheibe 9: Repos unter `repo_roots` automatisch finden
(Verzeichnis-Scan bis Tiefe X), zuletzt geöffnete Repos, Pfad hinzufügen per Oberfläche.
Die Allowlist bleibt in jedem Fall die Grenze.

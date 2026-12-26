# Slice 12 — PWA: die Weboberfläche im Browser

**Datum:** 26.12.2026
**Status:** Plan
**Basis:** `main` nach PR #11 (`a8426e4`), Analyse
`docs/analysis/2026-12-26-commitsmith-server-client.md` (S3: TypeScript + Vite;
Repo-Auswahl per Knopf; localStorage merkt das letzte Repo)

**Goal:** `web/` wird eine schlanke PWA (Vite + TypeScript, ohne Framework), die
den ganzen Aktionsvertrag aus Scheibe 10/11 im Browser bedient: Repo-Auswahl
per Knopf, Composer mit Lint/Repair/Write/Commit, History/Release mit Export,
Branches/Staging/Diff. Der Server liefert die gebaute Oberfläche unter `/` aus
(static aus `web/dist`, konfigurierbar), die API bleibt unverändert.

## Global Constraints

- Kein Framework, kein zusätzlicher Bundler-Zoo: `vite`, `typescript` als
  devDependencies; Build nach `web/dist`; `package-lock.json` committet.
- API bleibt die einzige Wahrheit: die Oberfläche hält nur den letzten
  `Snapshot`; jede Antwort ersetzt ihn komplett (`revision` dient als Anzeige).
- Kein `innerHTML` mit Servertexten (XSS-Risiko über Commit-Messages/Branch-
  namen): DOM nur über `textContent`/`createElement`.
- `localStorage` merkt den zuletzt geöffneten Repo-Pfad; beim Start wird er
  automatisch angefragt, wenn er in `/api/repos` steht.
- Server bindet weiter nur `127.0.0.1`; keine Token-/TLS-Änderung.
- Gate: Rust wie gehabt plus `npm run build` (tsc + vite build) für `web/`.

## Struktur

```
web/
  package.json      # vite, typescript; scripts: dev, build (tsc --noEmit && vite build), preview
  tsconfig.json
  index.html
  public/
    manifest.webmanifest
    sw.js           # Shell-Cache, network-first für Navigation/API
  src/
    main.ts         # Bootstrap, Zustand, Views (Commit / Branches / History)
    api.ts          # DTO-Typen (Spiegel von api.rs) + fetch-Helfer
    dom.ts          # h(), text(), mount-Helfer (nur textContent)
    style.css
crates/commitsmith-server/
  src/web.rs        # web_dir(): --web-dir > <exe_dir>/web > web/dist; statischer Dienst
  src/routes.rs     # router_with_web(manager, Option<PathBuf>); /api bleibt JSON-Fehler
  tests/http.rs     # statische Auslieferung + SPA-Fallback + API-Fehler
.github/workflows/
  ci.yml            # neuer Schritt: web bauen (node 22)
  release.yml       # web bauen, web/dist als web/ ins Paket legen
README.md           # PWA-Abschnitt: bauen, starten, öffnen http://127.0.0.1:8787/
```

## Oberfläche (Vanilla TS)

- **Kopfzeile:** Repo-Auswahl (`GET /api/repos`: Einträge mit Fehler als
  deaktivierte Option), Knopf „Öffnen“ (`POST /api/open`), aktuelles Repo +
  Branch + `revision`, „Aktualisieren“ (`refresh`), Meldungszeile; leere Liste →
  `no repositories configured…`.
- **Commit:** Felder kind (Select aus `config.types`), scope, subject, body,
  footer, breaking → `set_field`; `pick_type`/`pick_scope` über die Selects;
  Issues-Liste (Schwere, Feld, Text); Vorschau clientseitig zusammengesetzt;
  Knöpfe „Reparieren“ (`repair`), „Nur schreiben“ (`write`), „Commit“ (`commit`);
  nach `write`/`commit` wird `message` angezeigt (git-Ausgabe bzw. Fehler).
- **Branches:** Branch-Liste (head/remote markiert) mit „Checkout“;
  Eingabefeld + „Neu“ (`create_branch`); Dateiliste mit Staging-Zustand,
  „Stage“/„Unstage“ (`stage`/`unstage`, bei Umbenennungen `origin` + `path`),
  Klick auf Datei lädt `diff {path, staged}` und zeigt den Text.
- **History:** Liste (id, Typ, Betreff, Mark), Klick = `history_select`,
  Basis-Knöpfe (`auto/tag/branch/recent/next`), Plan (`headline` + Zeilen),
  „Notiz exportieren“ (`export`).
- **PWA:** Manifest (Name, Farbe, Icons als SVG data?), `sw.js` cached die
  Shell; Registrierung nur im Secure Context (localhost ist einer).

## Tasks

- [x] **Task 1 — Server: statische Auslieferung.** `web.rs` mit
  `web_dir(exe_dir, cwd, flag)`, `router_with_web` (tower-http `ServeDir` +
  `ServeFile(index.html)`-Fallback unter `/`, `/api` bleibt JSON), Tests mit
  Temp-Webverzeichnis (index, Asset, tiefer Link → index, `/api/nope` JSON 404,
  ohne Webverzeichnis JSON 404). `--web-dir` in clap, Default-Auflösung.
- [x] **Task 2 — PWA-Grundgerüst.** `web/` mit Vite+TS, `api.ts`-Typen,
  `dom.ts`, `main.ts` Bootstrap (Repos laden, letztes Repo öffnen), Manifest,
  Service Worker, Styles.
- [x] **Task 3 — Views.** Commit-, Branches- und History-Ansicht mit allen
  Aktionen; Fehler-/Meldungsanzeige; `npm run build` sauber; Smoke gegen den
  Server mit `curl /` und einem Browser-freien Check der ausgelieferten Dates.
- [x] **Task 4 — CI/Release/Doku.** Web-Build im Gate, `web/` in den
  Release-Paketen, README-Abschnitt PWA; Plan-Häkchen.
- [x] **Task 5 — Review** (read-only Subagent), Fixes, Gate, PR.

## Review-Fixes (27.12.)

- **Critical — Windows-Pfadausbruch:** `file_for` baute den Pfad per
  `dir.join(relative)`; unter Windows ersetzt „C:/Users/…“ die Basis und wurde
  ausgeliefert. Jetzt wird der Pfad aus Segmenten gebaut, die `is_plain_name`
  prüft: kein `..`, keine Trenner/`:`/`*?\"<>|`/Steuerzeichen, kein Schluss-
  punkt/-Leerzeichen, keine Gerätenamen (CON, NUL, COM1 …). Tests für
  Laufwerkspräfix, Gerätenamen und Sonderzeichen.
- **Important — Fokusverlust:** jeder `act()` baute die ganze Ansicht neu und
  warf den Fokus weg. `render()` merkt sich `data-focus` + Caret-Position und
  stellt beides wieder her; Felder/Selects tragen `data-focus`.
- **Important — localStorage-Fallback:** gemerkter Pfad wird nur noch benutzt,
  wenn er (ohne Fehler) in `/api/repos` steht; sonst erster gültiger Eintrag.
- **Important — `GET /api/` lieferte index.html:** explizite `any(not_found)`-
  Routen für `/api` und `/api/` vor dem Nest; Tests decken beide ab.
- **Important — Aktionen nicht serialisiert:** `act()`/`openRepo()` laufen über
  eine Promise-Kette; ein Blur-`set_field` ist fertig, bevor der Klick-Aufruf
  (Commit/Write/Repair) startet. Doppelklicks laufen nacheinander.
- **Nits:** totes `notice`/`.banner.notice` entfernt; `boot()` schluckt nur noch
  den erwarteten 409 „no repository open“, andere Fehler kommen in die Leiste;
  Basis-Buttons typisiert (`[Basis, string][]`, kein `as never`); History-Mark
  nutzt `entry.mark.severity` (kein Neuberechnen); Service Worker cached nur
  Shell + `/assets/` und lässt `/api` in Ruhe; `Cache-Control` (immutable für
  `/assets/`, `no-cache` sonst); Labels mit `for`/`id`, `:focus-visible`-Stil;
  `--web-dir` im CLI-Test, HEAD und `/api/` im HTTP-Test.
- Offen gelassen: `previewText` bleibt clientseitig (dokumentiert), Manifest
  ohne PNG-Icons (Loopback-App), Web-Version wird nicht mit Cargo synchronisiert.

## Review Focus

1. Kein `innerHTML` mit Serverdaten; alle Texte über `textContent`.
2. API-Fehler (`{"error"}`) landen sichtbar in der Oberfläche, Zustand bleibt
   der letzte gute Snapshot.
3. Static Serving: kein Pfad-Ausbruch (`..`), `/api/*` liefert nie index.html,
   Content-Typen stimmen (js/modul, manifest, svg), SPA-Fallback nur ohne Datei.
4. Repo-Auswahl nur aus `/api/repos`; kein freier Pfad; localStorage-Wert wird
   gegen die Liste geprüft.
5. Build reproduzierbar (`npm ci`, lockfile), CI grün auf beiden OS.

## Out of scope

- Token/LAN/TLS, Container/Unraid (Scheibe 13), Auto-Discovery von Repos,
  Offline-Schreiben (nur Shell-Cache).

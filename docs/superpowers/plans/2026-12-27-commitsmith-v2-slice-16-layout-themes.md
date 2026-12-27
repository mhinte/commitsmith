# Scheibe 16 — Neues Layout und Themes — Plan

Datum: 2026-12-27. Spec: `docs/superpowers/specs/2026-12-27-web-oberflaeche-design.md`
(Abschnitte 2, 3, 8; Scheibenliste Punkt 2). Basis: `main` @ `9573772`.

**Ziel:** Sichtbarer Umbau der PWA: Seitenleiste + Topbar + breiter Arbeitsbereich,
Commit-Leiste oben mit Dateiliste und Diff darunter, Branches mit Detailspalte,
History mit Suche/Detail/Release-Karte, helles und dunkles Theme aus einem
Tokensatz mit `boot.js` und Theme-Menü, Picker als Modal-Komponente, Menüs.
Datenmodell und Server bleiben unangetastet (kein Rust-Diff).

**Architektur:** Der Store (`state/store.ts`) bekommt die neuen UI-Zustände
(Theme-Modus, offene Menüs, Commit-Details, Dateifilter, Branch-Auswahl,
History-Suche, Release-Karte, Token-Dialog) und fokussiert nach einem Menü-
Schluss per `pendingFocus`. Reine Auswahl-/Filterlogik liegt DOM-frei in
`features/files/fileList.ts`, `features/history/search.ts`, `format.ts`,
`state/theme.ts` und wird mit vitest geprüft. `components/{modal,menu}.ts` sind
wiederverwendbare Bausteine; `features/browser/picker.ts` nutzt `Modal`.

**Tech Stack:** unverändert TypeScript + Vite, vitest 3, kein Framework, kein
Laufzeit-Paket; CSS in `styles/{tokens,base,layout,components}.css` und
`styles/views/{commit,branches,history,picker}.css`.

## Global Constraints

- Kein `innerHTML`, keine `style`-Attribute (CSP `style-src 'self'`), kein
  Inline-Skript (`script-src 'self'`) — `boot.js` ist eine klassische Datei in
  `web/public/` und wird in `index.html` **vor** dem Modul geladen.
- `public/`-Änderungen: `boot.js` in `SHELL` von `sw.js`, Cache-Name auf
  `commitsmith-shell-v2`.
- Jeder fokussierbare Knoten hat einen eindeutigen `data-focus`-Schlüssel
  (`bereich:objekt:aktion`), höchstens einmal je Ansicht.
- Kein Rust-Diff; Serververtrag wie heute (kein `HistorySelect`, kein
  `numstat`, keine Stash-/Bisect-Daten — die kommen mit 17/19/20).
- Tokens sind semantisch; Komponenten nennen Rollen, nie Farbtöne. Kontraste aus
  der Spec (Text ≥ 4,5:1; Akzent-Text `--accent-strong`; Diff nie nur Farbe).
- Keine Authentifizierung neu bauen: Token-Feld und Menüeintrag „Token…“
  erscheinen nur nach einer 401-Antwort (Entscheidung 5).
- `localStorage` nur über `persist.ts` (`commitsmith.repo`,
  `commitsmith.theme`); Token weiterhin über `api.ts` (bestehender Schlüssel).

## Review Focus

- **Fokus/Caret nach jedem Render:** Eingabefeld behält Fokus und Selektion, auch
  nach Theme-Wechsel, Filter-Tippen (kein Re-Render pro Tastendruck für Filter?
  doch: Filter ist Store-Zustand und rendert neu → Fokus-Retter muss greifen) und
  Menü-Schluss (Fokus zurück auf den Auslöser).
- **Theme vor dem ersten Anstrich:** `boot.js` setzt `data-theme` aus
  `localStorage["commitsmith.theme"]` (`system|light|dark`, Default `system`,
  ungültige Werte → `system`); `system` folgt `prefers-color-scheme` und hört
  auf Änderungen; `<meta name="theme-color">` wird mitgezogen. Kein Flackern.
- **Hell-Kontrast:** `--accent-strong` als Textfarbe, `--accent` nur Füllung,
  `--on-accent` auf Akzentflächen; `--text-faint` erreicht 4,5:1 auf `--bg` und
  `--surface`.
- **Repo-Auswahl öffnet sofort:** ein `change` ruft `openRepo`; scheitert es,
  bleibt die alte Sitzung und das Select zeigt wieder das offene Repo (Banner
  nennt den Fehler).
- **Menüs/Dialoge:** `role="menu"`/`menuitem`, Pfeiltasten (mit Wrap), Enter,
  Escape schließt und gibt den Fokus an den Auslöser zurück; Klick außerhalb
  schließt; `Modal` setzt `aria-labelledby`, Fokus hinein, Seite `inert`, Esc;
  ohne offenes Repo bleiben Sidebar-Einträge deaktiviert.
- **Dateifilter:** „Alle | Gestaged | Offen“ schließt teilweise gestagete Dateien
  in beide Richtungen ein; Suche wirkt auf den vollen Pfad (auch `origin`),
  Groß/klein egal; Zähler zeigt die gefilterte Menge.

## Tasks

- [x] **Task 1 — Theme-Kern.** `state/theme.ts`: `themeColor(theme)` (dunkel
  `#11131a`, hell `#f4f5f9`), `writeThemeMode` bleibt; `watchSystemTheme(onChange)`
  kapselt `matchMedia` + Listener (nur wenn verfügbar). Tests: `themeColor`,
  `resolveTheme`, `read/writeThemeMode`, `applyTheme` (vorhanden, erweitern).
  `public/boot.js` (klassisches IIFE), `index.html` lädt es im `<head>` vor dem
  Modul; `sw.js` `SHELL` + Cache `v2`.
- [x] **Task 2 — Tokens und Basis-CSS.** `styles/tokens.css` mit allen Rollen aus
  Abschnitt 3: `:root` dunkel, `:root[data-theme="light"]` hell (Werte exakt wie
  Spec), Typo/Abstände (`--font-ui`, `--font-mono`, `--font-size: 15px`,
  `--diff-size: 13.5px`, `--space-1..6`, Radien, Schatten, Diff-Rollen).
  `base.css`: Reset, `body`, Fokusring 2 px + 2 px Abstand, Scrollbalken.
- [x] **Task 3 — Komponenten `Modal` und `Menu`.** `components/modal.ts`:
  `modal({ id, title, onClose, children })` → Backdrop (Klick außerhalb
  schließt), `role="dialog"`, `aria-modal`, `aria-labelledby` auf die
  Titel-`id`, Schließen-Knopf (data-focus `<id>:close`). `components/menu.ts`:
  `menu({ id, label, title, icon, items, open })` mit Auslöser
  (`aria-haspopup="menu"`, `aria-expanded`), Liste `role="menu"`, Einträge
  `data-focus="menu:<id>:<key>"`), Pfeiltasten/Home/End mit
  Wrap, Enter/Aktivierung, Escape; Klick außerhalb schließt über eine
  transparente `.menu-layer` **als Geschwister hinter dem Popup** (so bleibt das
  Popup am Auslöser verankert). Reine
  Nachbarfunktion `menuIndex(current, delta, count)` + Test.
- [x] **Task 4 — Store-Erweiterungen.** `state`: `themeMode` (aus
  `readThemeMode()`), `menu: string | null`, `pendingFocus: string | null`,
  `commitDetails: boolean`, `fileFilter: string`, `fileScope: "all"|"staged"|"open"`,
  `selectedBranch: string | null`, `historyQuery: string`, `releaseOpen: boolean`,
  `needsToken: boolean`, `tokenDialog: boolean`, `busy: number`.
  Aktionen: `setTheme(mode)` (schreibt, wendet an, rendert),
  `closeMenu(focusTo)` (setzt `pendingFocus`), `setBusy`-Zähler in `act`
  (render vor dem Warten, damit „lade …“ sichtbar ist), 401 in
  `act`/`openRepoNow`/`bootNow` setzt `needsToken = true`, Erfolg setzt es
  zurück; `openRepoNow` stellt `chosenRepo` bei Fehler auf das offene Repo
  zurück (wenn eine Sitzung existiert).
- [x] **Task 5 — AppShell neu.** `views/AppShell.ts`: `topbar()` (Marke ◈
  commitsmith, Repo-Select mit Sofort-Öffnen, Branch + Sync
  `● main ↑2 ↓1` bzw. `detached at …`, „Repo wählen…“, Theme-Menü mit
  System/Hell/Dunkel und Icon des auflösenden Themes, Überlauf-Menü
  „Aktualisieren“ + „Token…“ nur bei `needsToken`) und `sidebar()` (drei
  Einträge mit Icon und Namen, aktiv markiert; unter 1100 px nur Icons mit
  `aria-label`/`title`; Werkzeug-Block leer bis Scheibe 19). Token-Dialog als
  `Modal` mit Validierung wie heute (ASCII `\x21-\x7e`) und `setToken` + `boot`.
- [x] **Task 6 — Commit-Ansicht neu.** `views/CommitView.ts`: Commit-Leiste
  (Typ, Scope, Subject + Zähler `len/max`; aufklappbare Zeile Body, Breaking,
  Footer, Vorlage, Vorschau; Chips für Hinweise; „Commit“ primär, „Reparieren“
  nur bei Issues, „Nur schreiben“ sekundär). Darunter `.split` Dateien | Diff.
  `features/files/fileList.ts`: `fileStatusLetter(file)` (worktree ?? index;
  A/M/D/R/C/?/U), `filterFiles(files, scope, query)` (Scope: gestaged =
  `staged !== "unstaged"`, offen = `staged !== "staged"`, Query auf Pfad und
  Origin, case-insensitiv) + Tests. Dateizeile: Statusbuchstabe, Pfad mit
  gedimmtem Verzeichnis, „teilweise“-Badge bei `partial`, Stage/Unstage-Knöpfe,
  Klick lädt Diff (wie heute). Werkzeugzeile: Suchfeld, Umschalter
  Alle/Gestaged/Offen, „Alles stagen“/„Alles entstagen“. Diff-Spalte: Kopf
  `Diff · path (index|worktree)` und Balken „lade …“ solange `busy > 0` und ein
  Diff geladen wird.
- [x] **Task 7 — Branches-Ansicht neu.** `views/BranchesView.ts`: links Liste
  (lokal zuerst, Remote-Gruppe, Sync-Badges, Kopf-Markierung) + „Anlegen“;
  rechts Detailkarte der Auswahl (Name, Upstream, ahead/behind, Kopf; beim
  Kopf-Branch die letzten Commits aus `snapshot.history.entries`), Knopf
  „Wechseln“ für Nicht-Kopf-Branches. Auswahl im Store
  (`selectedBranch`, initial Kopf-Branch), kein Checkout beim Klick.
- [x] **Task 8 — History-Ansicht neu.** `views/HistoryView.ts` + reine
  `features/history/search.ts` (`filterEntries(entries, query)` über
  `entryLabel` und Autor; Test). Links `History (n von total)` mit Suchfeld
  und Liste; rechts Detailkarte des gewählten Eintrags (Kurz-ID, Datum, Autor,
  `kind(scope): summary`, Mark-Hinweise) und darunter die aufklappbare
  Release-Karte (Basis-Umschalter, Headline, Text, „Notiz exportieren“).
- [x] **Task 9 — Picker auf `Modal` umstellen.** `features/browser/picker.ts`
  nutzt `modal(...)`, DOM/Verhalten/Fokusregeln bleiben (Fokus `picker-path`,
  `inert`, Esc, Backdrop) — Smoke prüft es.
- [x] **Task 10 — Layout-CSS und Ansichts-CSS.** `layout.css`: `.topbar`,
  `.shell`, `.sidebar`, `.main`, `.commit-bar`, `.split` (Dateien 380 px /
  Rest), Breakpoint 1100 px (Sidebar 64 px), `max-width: 1680px`, Innenrand
  24 px, `height: 100vh` mit scrollenden Spalten, feste Topbar (Flex-Kopf der
  Shell) und klebende Commit-Leiste. `components.css`: Knöpfe, Felder, Badges, Chips, Menü,
  Modal, Laden-Balken. `views/commit.css`, `views/branches.css`,
  `views/history.css`. Alte Klassennamen werden ersetzt, nicht parallel geführt.
- [x] **Task 11 — Verifikation.** `npm run build`, `npm test` (alle neuen und
  alten Tests), Browser-Smoke mit Debug-Server auf `picker-root/work/demo`:
  Shell sichtbar (Sidebar, Topbar), Commit-Ansicht zeigt Dateien + Diff nach
  Klick, Filter „Offen/Gestaged“ und Suche, Theme-Menü schaltet `data-theme`
  (`light`/`dark`) sofort und `boot.js` steht vor dem Modul, Überlauf-Menü
  öffnet/schließt mit Fokus zurück, Token-Eintrag fehlt ohne 401, Picker
  weiterhin mit Fokus + `inert`, Branches-Detail, History-Suche/Detail/Release.
  Gate: `cargo fmt --check`, `clippy -D warnings`, `cargo test` (unverändert
  530), Web-Build + Tests.

## Build-Entscheidungen

- Theme-Menü: drei Einträge „System“, „Hell“, „Dunkel“ mit Häkchen am aktiven
  Modus; das Auslöser-Icon zeigt das **aufgelöste** Theme (☀ hell, ☾ dunkel).
- Overflow-Menü: „Aktualisieren“ (deaktiviert ohne Sitzung), „Token…“ nur bei
  `needsToken`.
- Commit-Leiste: zugeklappt ist die Zeile „Body · Breaking · Footer · Vorlage ·
  Vorschau“; offen zeigt sie Body, Breaking, Footer, Vorlage-Auswahl und die
  Vorschau als Block (kein Popover — CSP-tauglich und ohne Positionsrechnerei).
- Dateizeilen: Statusbuchstabe als kleines Badge (`M`, `A`, `D`, `R`, `C`, `?`,
  `U`); „teilweise“ als Badge.
- Die Werkzeug-Details der Branches (letzte Commits anderer Branches) und
  Datei-Zählwerte (`+n −m`) kommen mit 17 (Serververtrag); 16 zeigt die
  vorhandenen Daten.

## Review-Fixes (Verdikt: request changes)

- **Menü-Popup unsichtbar (kritisch):** das Popup lag innerhalb der
  `position: fixed`-Schicht und wurde dadurch an den Viewport unten/rechts
  gehängt. Jetzt ist die `.menu-layer` ein Geschwister **hinter** dem Popup
  (z-index 30/31), das Popup bleibt am `.menu`-Auslöser verankert.
- **Kontrast:** helles `--on-accent` auf `#062a26` (dunkle Tinte auf
  `--accent` = 6,17:1 statt weiß 2,49:1); `--text-faint` auf `#666c79` (hell)
  bzw. `#878ea1` (dunkel), gemessen ≥ 4,5:1 auf `--bg`/`--surface`/`--surface-2`;
  Chips liegen auf `--surface` statt `--surface-2` (ok/warn ≥ 4,5:1 in hell).
- **Token-Dialog:** Fehler erscheint im Dialog (`role=alert`), die Eingabe
  bleibt im Entwurf erhalten (`state.tokenDraft`, `oninput`), Fehler wird beim
  Schließen gelöscht; Knöpfe `token:save`/`token:cancel`.
- **Menü über Modal:** `openPicker` schließt ein offenes Menü; Picker gibt den
  Fokus an `picker-open` zurück (`closePicker`/`openPicked` über
  `pendingFocus`).
- **Fokus auf Aktionen/Zeilen:** neue `data-focus`-Schlüssel für
  Commit-Aktionen (`commit:commit/write/repair`), Dateizeilen und
  Stage-Knöpfe (`file:<pfad>`, `file:stage:<pfad>`, `file:unstage:<pfad>`,
  `files:stage-all`, `files:unstage-all`), Branches (`branch:<name>`,
  `branch:checkout:<name>`, `branch:create`), History (`history:<id>`,
  `history-basis:<basis>`, `history:export`), Picker (`picker:up/go/cancel/open`,
  `picker:root:<root>`, `picker:entry:<pfad>`). `findByFocusKey` vergleicht
  `dataset.focus` statt eines Attributselektors, damit Pfade mit `"` oder `\`
  keine Auswahl zerbrechen; `pendingFocus` nutzt denselben Helfer.
- **Listen mit Pfeiltasten:** Datei-, Branch-, History- und Picker-Liste sind
  `role="listbox"` mit Zeilen `role="option"`/`aria-selected`, `[data-list-row]`
  und `arrowsMoveRows`; Leertaste in der Dateizeile staget/entstaget.
- **Nits:** `menuitemradio` bei Häkchen, Trigger-`aria-label` = sprechender
  `title`, Schließen-Knopf `aria-label`, Eingaben mit `aria-label`,
  `.diff-panel pre.diff-text` gewinnt gegen `.panel pre`, `applySystemTheme`
  rendert nur bei geändertem Theme, fehlgeschlagenes Öffnen ohne Sitzung setzt
  `chosenRepo` auf `null`, Token über `persist.ts` (Allowlist + try/catch),
  toter Code entfernt (`isStaged`, `.faint`, `.file-row-main .grow`).

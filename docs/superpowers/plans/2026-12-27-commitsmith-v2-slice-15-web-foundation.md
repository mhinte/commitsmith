# Scheibe 15 — Web-Fundament ohne sichtbare Änderung — Plan

Datum: 2026-12-27. Spec: `docs/superpowers/specs/2026-12-27-web-oberflaeche-design.md`
(Abschnitte 1, 2, 3, 7, 8; Scheibe 15). Basis: `main` @ `b233288` (Design-Doc).

**Ziel:** `web/src/main.ts` (935 Zeilen) in Store, Komponenten, Ansichten und
Features aufteilen, das CSS in Tokens/Basis/Layout/Komponenten/Ansichten trennen,
vitest einrichten und reine Teile testen — **ohne sichtbare oder Verhaltens-
Änderung**. Die heutigen Grenzen bleiben: Dateiliste und Diff leben weiter in
`BranchesView`, `CommitView` ist nur das Formular; das Verschieben unter die
Commit-Leiste macht Scheibe 16.

**Architektur:** Ein Store (`state/store.ts`) hält Zustand, Warteschlange und
Aktionen und kennt die Ansichten nicht (der Renderer meldet sich per
`setRerender`). Komponenten sind reine Funktionen `(props) => Node`; Ansichten
lesen den Store und rufen `requestRender()`. Der Picker-Zustand ist jetzt Teil
des Stores (`state.picker`) mit reinen Übergängen (`pickerState.ts`) inklusive
Sequenzschutz. Reine Logik (Format, Theme-Auflösung, Persistenz-Allowlist,
Caret-Wahl, Picker-Übergänge) liegt DOM-frei in eigenen Modulen und wird mit
vitest getestet.

**Tech Stack:** TypeScript + Vite (unverändert), neu: vitest 3 (devDependency).

## Global Constraints

- Kein Framework, keine Laufzeit-Abhängigkeit; kein `innerHTML`; keine
  `style`-Attribute im Markup (CSP `style-src 'self'`).
- Keine Modulvariablen für Zustand mehr (Picker, Sequenz, Warteschlange → Store).
- `data-focus`-Schlüssel bleiben exakt wie heute (`repo`, `token`, `type`,
  `scope`, `subject`, `body`, `breaking`, `footer`, `reuse`, `create-branch`,
  `picker-path`).
- CSS-Klassen und DOM-Struktur bleiben gleich (gleicher Text, gleiche Reihenfolge
  der Regeln); Web-Bundle bleibt ohne neue Laufzeit-Pakete.
- `localStorage`-Schlüssel unverändert (`commitsmith.repo`, `commitsmith.theme`).
- `cargo`-Seite unberührt; Rust-Gate bleibt grün.

## Review Focus

- **Fokus/Caret nach Neuzeichnen:** ein Eingabefeld mit Fokus und Selektion
  behält beides nach jedem `render()` (auch nach `change`, das einen neuen
  Snapshot lädt).
- **Doppelte `data-focus`-Schlüssel:** jeder Schlüssel existiert höchstens einmal
  je Ansicht (der Fokus-Retter trifft sonst den ersten Knoten).
- **Picker:** eine ältere Listing-Antwort darf eine neuere nicht überschreiben;
  eine fehlgeschlagene Pfadeingabe bleibt im Feld; Esc schließt und entfernt
  `inert`; Fokus liegt im Dialog.
- **Persistenz:** kaputte/fehlende `localStorage` (private mode) darf die App
  nicht abbrechen; nur bekannte Schlüssel/Werte werden gelesen.
- **CSS-Reihenfolge:** geteilte Dateien in derselben Reihenfolge importiert wie
  die frühere `style.css` (Tokens → Basis → Layout → Komponenten → Picker), damit
  die Kaskade gleich bleibt.

## Tasks

- [x] **Task 1 — Reine Module + Tests.** `focus.ts` (`chooseCaret`), `format.ts`
  (`previewText`, `syncBadge`, `entryLabel`), `state/persist.ts` (Allowlist,
  `loadRaw`/`saveRaw` mit injizierbarem Speicher, Fehler schlucken),
  `state/theme.ts` (`resolveTheme`, `isThemeMode`, `applyTheme`);
  `focus.test.ts`, `format.test.ts`, `state/persist.test.ts`,
  `state/theme.test.ts`. (`npm test` → 18 Tests grün.)
- [x] **Task 2 — DOM-Helfer.** `dom.ts` bekommt `focusedKey`, `caretOf`,
  `restoreFocus` (gleiche Logik wie bisher im `render`, Caret über `chooseCaret`).
- [x] **Task 3 — Store.** `state/store.ts`: `State` inkl. `picker`, `state`,
  `setRerender`/`requestRender`, `enqueue`, `act`, `openRepoNow`, `openRepo`,
  `boot`/`bootNow`; `LAST_REPO_KEY` jetzt über `persist` gelesen/geschrieben.
- [x] **Task 4 — Picker als Feature.** `features/browser/pickerState.ts`
  (`openedPicker`, `beginBrowse`, `settleBrowse` mit Sequenzschutz und
  Eingabe-Erhalt) + Tests (5); `picker.ts` (API-Aufrufe, `pickerView`, Esc-
  Helfer `pickerOpen`, `closePicker`), Zustand in `state.picker`.
- [x] **Task 5 — Komponenten und Ansichten.** `components/{panel,field,issues}.ts`;
  `views/{AppShell,CommitView,BranchesView,HistoryView}.ts` (heutige Grenzen,
  DOM-Text identisch); `app.ts` mit `render()`; `main.ts` nur noch Start
  (Styles, Theme, Renderer-Verdrahtung, Escape, Service Worker, `boot`).
- [x] **Task 6 — CSS-Schnitt.** `styles/{tokens,base,layout,components}.css` und
  `styles/views/picker.css` (gleiche Regeln, gleiche Reihenfolge); `style.css`
  entfernt; Importe in `main.ts`.
- [x] **Task 7 — vitest + CI.** `vitest.config.ts` (node, `src/**/*.test.ts`),
  `npm test`-Skript, vitest in den Dev-Dependencies, CI-Web-Job Schritt „Test“.
- [x] **Task 8 — Verifikation.** `npm run build` (tsc + vite) grün; `npm test`
  5 Dateien / 23 Tests grün; Browser-Smoke auf `--repo picker-root/work/demo`:
  Kopf, Theme-Attribut (`data-theme`), drei Reiter, neun `data-focus`-Felder im
  Commit-Bereich, Subject „add login“ → Vorschau `feat: add login`, Fokus kehrt
  zu `subject` zurück, Branches-Panels `Branches | Dateien | Diff`, History-
  Panels `History (1) | Release-Plan · last 20 commits`, Picker öffnet mit Fokus
  `picker-path` + `inert`, Esc schließt und entfernt `inert`.

## Review-Fixes (Verdikt: changes-requested)


- **Picker-Sequenz über Wiederöffnen:** `seq` steckte im Picker-Objekt und
  begann bei jedem Öffnen neu bei 0 — eine Antwort des vorigen Dialogs traf dann
  den neuen. Der Zähler lebt jetzt monoton in `state.pickerSeq`; jedes Öffnen
  verbraucht eine Nummer (`openedPicker(seq)`). Neuer Test „ignores an answer from
  a dialog that was closed and reopened".
- **CSS-Kaskade:** die `.field`-Media-Regel lag in `layout.css` vor der Basisregel
  in `components.css` (gleiche Spezifität → Basis gewann unter 760 px). Sie steht
  jetzt hinter `.field` am Ende von `components.css`; `.split` bleibt in
  `layout.css` vor seiner Media-Regel.
- **Themes vollständiger getestet:** `readThemeMode`/`writeThemeMode`/`applyTheme`
  mit injizierbarem Speicher und `ThemeRoot` (6 Tests in `theme.test.ts`).
  Speicher-/Root-Injektion ist optional (`storage?`, `prefersDark?`).
- **Überflüssige Exporte entfernt** (`enqueue`, `openRepoNow`, `LAST_REPO_KEY`);
  `writeThemeMode` wartet auf den Theme-Schalter in Scheibe 16.
- **Vorher/Nachher-Abzug gemacht:** alter Build `b233288` und neuer Build
  (Kopf dieses Branch) gegen dasselbe Smoke-Repo im Browser aufgerufen;
  `#app`-`innerHTML` ist für Commit (3154 Zeichen), Branches (1215), History (1331)
  und den Picker (1101) **identisch** (nur `rev X` normalisiert). Damit ist die
  „keine sichtbare Änderung“-Behauptung belegt; der Zeile-für-Zeile-Vergleich beim
  Review kam dazu. `saveRaw` schluckt Quota-Fehler bewusst (Design-Fokus 4).
- Stand danach: Web **27 Tests** (format 8, pickerState 6, persist 4, theme 6,
  focus 3), Build grün; Rust unverändert 530.

## Umsetzungsnotizen

- `caretOf` muss `selectionStart/End` prüfen: das DOM-Typing erlaubt `null`
  (number inputs) — auf `null` antwortet die Funktion mit `null`.
- `applyTheme()` setzt beim Start `data-theme` passend zu Modus/System; die
  CSS-Variablen liegen weiter nur in `:root`, deshalb ist bis Scheibe 16 nichts
  sichtbar anders (auch wenn das System hell steht).
- Der `picker`-Zustand wandert in `state.picker`; `openPicker`/`browseTo`/
  `settleBrowse` bilden den bisherigen Ablauf exakt nach (alte Antworten werden
  über `seq` verworfen, Fehler behält `input` und `data`).
- `render()` sitzt jetzt in `app.ts` und ist der einzige `#app`-Besitzer; die
  Keys unten (`data-focus`) sind unverändert.

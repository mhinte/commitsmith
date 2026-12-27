# commitsmith V2 — Weboberfläche, Runde 2: Design

Datum: 2026-12-27 (Fassung 2 nach Gegenlesen durch einen Subagenten)
Status: Entwurf, wartet auf Freigabe durch Marc
Grundlage: `main` @ v0.5.0 (PR #15 / Scheibe 14). Bestehende PWA: `web/` (Vite + TypeScript,
ohne Framework), Server: `crates/commitsmith-server` (axum, JSON-Action-Protokoll),
Kern: `crates/commitsmith-core`.

## Absicht und Warum

Die PWA ist heute ein Prototyp: eine Datei `web/src/main.ts` (935 Zeilen), feste
Breite 1100 px, nur ein dunkles Farbschema, drei Knöpfe als Navigation, Diff nur als
roher Text. Marc will daraus eine **hübsche und funktionale Webanwendung** machen, mit
der er **auf der Arbeit** gut arbeiten kann (Browser, keine Adminrechte, LAN mit Token).

Gelernt aus seiner Rückmeldung (27.12.):

- Die **drei Bereiche** (Committen, Branches, Historie) bleiben.
- Die **Hauptansicht** ist der Arbeitsbaum: **Commit-Leiste oben**, darunter
  **Dateiliste links** und **Diff rechts**.
- **Seitenleiste** links statt Reiter oben.
- **Diff** nach dem Vorbild der GitLab-/GitHub-MR-Ansicht: grün/rot bleibt, dazu
  Zeilennummern, Hunks, Datei-Kopf mit `+n −m` usw.
- **Hell und dunkel**, Start nach Systemeinstellung, **Schalter in der Kopfzeile**.
- **Git-Zusatzfunktionen** nach lazygit-Vorbild (z. B. Bisect).
- **Automatische Aktualisierung**, wenn sich Dateien ändern; kein Pflicht-Knopf.
- Ansichten **als Komponenten**, damit Anpassungen leicht bleiben.
- Layout **breiter und größer**.

## Ziele

- Ein Arbeitsschritt ohne Terminal: Datei ändern → sehen → stagen → Nachricht
  schreiben → commit; danach Branches und Historie pflegen.
- Ruhiges, großzügiges Layout bis 1680 px, lesbare Typografie, klare Fokusringe.
- Zwei gleichwertige Themes (dunkel/hell) aus **einem** Tokensatz; der Schalter
  wechselt sofort, ohne Neuladen.
- Diff-Ansicht, die Zeilen und Dateien lesbar macht statt nur Text zu drucken.
- Git-Werkzeuge, die man sonst nur aus lazygit kennt, sicher und erklärbar.
- Oberfläche aktualisiert sich selbst bei Änderungen im Repo; Tippen und Fokus
  bleiben dabei unangetastet.
- Klassische Disziplin: SOLID/DRY/YAGNI/DDD/TDD — kleine Module, reine Funktionen
  mit Tests (vitest), Regeln im Rust-Kern mit Tests, kein Framework, kein
  `innerHTML`, keine erfundene Abstraktion.

## Nicht-Ziele / Anti-Ziele

- **Kein Framework** (React/Svelte/Preact) in dieser Runde; bleibt eine spätere Option.
- Keine Syntaxhervorhebung im Diff (späterer Kandidat, der Parser macht es möglich).
- Kein Push/Pull/Fetch/Force im Server (Architecture-Test bleibt), kein Force-Push.
- Kein MR-Review-System: keine Inline-Kommentare, kein Approve.
- Kein Multi-Repo-Fenster, kein Drag & Drop, nicht mobile-first: Desktop-Browser,
  Mindestbreite 1024 px (kein Überlappungs-Panel für die Seitenleiste).
- Keine Ersetzung der TUI; beide Oberflächen nutzen denselben Kern.
- Kein Offline-Betrieb; der Service Worker cached weiter nur die Shell.

## Entscheidene Wege (mit Trade-offs)

### 1. Grundgerüst: Vanilla-Komponenten (A) statt Framework (B) oder Monolith (C)

- **A — TypeScript-Komponenten + kleiner Store (gewählt):** Jede Komponente ist eine
  Funktion `(props) => Node`; sie liest nie globalen Zustand und schreibt nie
  außerhalb ihres Knotens. Ein Store hält den Zustand, `dispatch` ändert ihn, ein
  Abo zeichnet neu. Kein Laufzeit-Paket, gleiche Bauwerkzeuge (Vite + tsc). Kosten:
  Fokus-/Caret-Erhalt und Listen-Rendering bleiben Handarbeit — dafür gibt es heute
  schon einen Fokus-Retter, der wird ein eigenes, getestetes Modul.
- **B — Preact/Svelte:** bequemer bei Listen und Fokus, aber neue Abhängigkeit,
  neuer Baustil, mehr Komplexität als der Nutzen in dieser Größe rechtfertigt.
  Zurückgestellt; die Komponentengrenzen aus A machen einen späteren Wechsel möglich.
- **C — `main.ts` behalten und nur CSS umbauen:** billig, aber jede Layout-Änderung
  fasst wieder die ganze Datei an. Verworfen.

**Modulschnitt (Zielbild):**

```
web/src/
  main.ts                 Start: Theme wählen, Store anlegen, Fenster einhängen
  api.ts                  Vertrag (DTOs) + fetch-Client (wie heute, erweitert)
  dom.ts                  h(), clear(), Fokus-Retter
  state/store.ts          AppState, Aktionen (Warteschlange), Selektoren, Abo
  state/draft.ts          Formular-Entwurf: dirty-Felder, Zusammenführen mit Server
  state/persist.ts        localStorage mit Schlüssel-Allowlist + Validierung
  state/theme.ts          Modus (system|light|dark), Auflösung, <html data-theme>
  components/             Button, Icon, Badge, Field, Panel, Modal, Menu, Empty, Split
  views/AppShell.ts       Topbar + Seitenleiste + Inhalt, Theme-Schalter
  views/CommitView.ts     Commit-Leiste + Dateiliste + Diff
  views/BranchesView.ts   Branches, Erstellen, Stash
  views/HistoryView.ts    Commit-Liste, Detail, Release
  features/diff/          diff.ts (Parser, rein), pair.ts (rein), DiffView.ts, FileList.ts
  features/browser/       Picker.ts (heutiger Dialog als Modal-Komponente)
  features/git/           StashPanel, BisectBar, CherryPick, Undo/Reflog, Amend, ConfirmDialog
  styles/tokens.css       nur Farben/Typo/Abstände als Custom Properties
  styles/base.css         Reset, Typografie, Fokus
  styles/layout.css       Shell, Seitenleiste, Topbar, Split
  styles/components.css   Knöpfe, Felder, Badges, Modal, Menü
  styles/views/*.css      je Ansicht eine Datei
  *.test.ts               vitest: diff, pair, theme, persist, draft, format, store
web/public/boot.js        klassisches Skript fürs Theme vor dem ersten Anstrich
```

**Regeln:**

- Keine Modulvariablen für Zustand (heute: `picker`, `browseSeq`, `chain` wandern in
  den Store; die Warteschlange bleibt eine Store-Eigenschaft).
- Alle Texte über Textknoten (`h()`), nie `innerHTML`. **Keine `style`-Attribute im
  Markup** (die CSP der Shell erlaubt nur `style-src 'self'`); dynamische Werte laufen
  über Klassen/CSS-Variablen, die per CSSOM (`element.style.setProperty`) gesetzt werden.
- Jeder fokussierbare Knoten trägt `data-focus="<bereich>:<objekt>:<aktion>"` — der
  Schlüssel ist eindeutig (z. B. `commit:field:subject`, `diff:file:viewed:<pfad>`,
  `diff:header:viewed`); doppelte Schlüssel treffen sonst still den ersten Knoten.
- Komponenten bekommen Daten als Argumente und melden Aktionen über Rückrufe — keine
  Komponente kennt den Server.
- **Zustands-Eigentümer** (jede Zeichnung baut `#app` neu auf): `store` hält Sicht,
  Auswahl (Datei, Commit), eingeklappte Dateien, offene Panels, Dialogzustände,
  Entwurf; `localStorage` hält nur Theme-Modus, Diff-Schalter (Seite-an-Seite,
  Leerzeichen, Kontextschritt), letztes Repo, Seitenleisten-Zustand.
- Tests: `tsconfig.json` schließt `*.test.ts` ein, damit `tsc --noEmit` sie prüft;
  `web/vitest.config.ts` mit `environment: "node"` (getestet wird reine Logik, kein DOM).

### 2. Layout: Seitenleiste + Topbar + breiter Arbeitsbereich

```
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ ◈ commitsmith   [Repo ▾]   ● main ↑2 ↓0     [Repo wählen…]     [☀ / ☾ ▾]  [⋯]     │ Topbar (sticky)
├───────────────┬─────────────────────────────────────────────────────────────────────┤
│ ● Commit      │  Commit-Leiste (sticky, ein-/zwei Zeilen)                            │
│   Branches    │  [feat ▾] [(scope)      ] [subject_______________________ 32/72]  │
│   History     │  [⚠ 1 Hinweis] [Reparieren] [Nur schreiben] [     Commit      ]  │
│               │  ▸ Body · Breaking · Footer · Vorlage                      [Vorschau] │
│               ├──────────────────────────────────┬──────────────────────────────────┤
│ ─────────     │  Dateien   [Suche…]  [Alle|Staged|Offen] │  src/app.ts +12 −3 [⚙] │
│ ✂ Stash  2    │  ┌────────────────────────────┐  │  ┌─ @@ -12,7 +14,9 @@ ─────────┐ │
│ ⏲ Bisect —    │  │ ● M  src/app.ts        12/3 │  │  │  12 14   ctx line          │ │
│               │  │   A  src/new.ts          5/0 │  │  │  13    − old line          │ │
│               │  │   ?  notes.txt         +9/0 │  │  │     15 + new line          │ │
│               │  └────────────────────────────┘  │  └────────────────────────────┘ │
└───────────────┴──────────────────────────────────┴──────────────────────────────────┘
```

- **Seitenleiste** (220 px): die drei Bereiche mit Icon und Namen; unten ein
  Werkzeug-Block, der nur erscheint, wenn etwas läuft (Stash-Anzahl, aktiver
  Bisect). Unter 1100 px klappt sie auf 64 px (nur Icons mit `aria-label`/Tooltip).
- **Topbar**: Repo-Auswahl, Branch + Sync (ahead/behind), „Repo wählen…“,
  Theme-Schalter, Overflow-Menü (Aktualisieren, Abmelden/Token).
  **Repo-Wechsel wirkt sofort:** die Auswahl öffnet das Repo (heute setzt sie nur
  `chosenRepo` und braucht „Öffnen“). Schlägt das Öffnen fehl, bleibt die bisherige
  Sitzung offen und ein Banner nennt den Fehler. Bei losgelöstem HEAD zeigt der
  Branch-Bereich `detached at <sha>`.
- **Breite**: `max-width: 1680px`, Rand 24 px; Grundschrift 15 px, Diff 13,5 px
  Monospace, Zeilenhöhe 1,5; Inhaltshöhe `100vh`, nur die Spalten scrollen, Topbar
  und Commit-Leiste bleiben stehen.
- **Commit-Leiste**: erste Zeile Typ, Scope, Subject (+ Zähler, Lint-Punkt); zweite
  Zeile aufklappbar (Body, Breaking, Footer, Vorlage aus der History, Vorschau-
  Popover). Hinweise/Fehler als Chips darunter. „Commit“ primär; „Reparieren“ nur,
  wenn es etwas zu reparieren gibt; „Nur schreiben“ sekundär. Nach dem Commit bleibt
  der Rest der Ansicht stehen.
- **Dateiliste**: Filterfeld und Umschalter **Alle | Gestaged | Offen**; **eine
  Zeile pro Datei** (auch teilweise gestagete Dateien, Badge „teilweise“), Status-
  buchstabe, Pfad (Verzeichnis gedimmt), `+n −n`. Zeile anklicken = Diff laden;
  Menü „Alles stagen“ / „Alles entstagen“.
- **Diff-Spalte**: Datei-Kopf, Hunks (Abschnitt 4). Läuft ein Vorgang, zeigt ein
  schmaler Balken „lade …“, ohne die Ansicht zu leeren.
- **Branches**: Liste (lokal/remote gruppiert, Sync-Badges) + „Anlegen“; rechts
  Details der Auswahl (letzte Commits des Branches); Stash als Karte darunter.
- **History**: Liste links (Suchfeld — **filtert die geladene Liste im Client**, der
  Zähler zeigt die gefilterte Menge; Basis-Umschalter), Detail rechts: Kopfdaten,
  Nachricht, Dateien des Commits, Diff (gleiche DiffView), unten Release-Bereich als
  aufklappbare Karte mit Basis, Text, Export.

### 3. Themes: Tokens, Systemstart, Schalter

- **Tokens** (`styles/tokens.css`), semantisch — Komponenten nennen die Rolle, nie den
  Farbton: `--bg`, `--surface`, `--surface-2`, `--border`, `--border-strong`,
  `--text`, `--text-muted`, `--text-faint`, `--accent` (nur Flächen/Füllungen),
  `--accent-strong` (Akzent-Text), `--on-accent`, `--ok`, `--warn`, `--danger`,
  `--info`, `--focus-ring`, `--shadow`, `--diff-add-bg`, `--diff-add-gutter`,
  `--diff-del-bg`, `--diff-del-gutter`, `--diff-hunk-bg`, `--diff-meta-bg`,
  `--radius`, `--radius-sm`, `--font-ui`, `--font-mono`, `--font-size`, `--diff-size`,
  `--space-1..6`.
- **Dunkel** (weiterentwickelt): `--bg #11131a`, `--surface #1a1d27`, `--surface-2
  #222635`, `--border #2c3040`, `--border-strong #3a4055`, `--text #e8e8ee`,
  `--text-muted #9aa0b4`, `--text-faint #7c8397`, `--accent #5eead4`, `--accent-strong
  #2dd4bf`, `--on-accent #062a26`, `--ok #86efac`, `--warn #fcd34d`, `--danger
  #fda4af`, `--info #93c5fd`, `--focus-ring #5eead4`, `--shadow rgba(0,0,0,.45)`,
  Diff: add `rgba(63,185,80,.16)` / Gutter `rgba(63,185,80,.32)`, del
  `rgba(248,81,73,.16)` / Gutter `rgba(248,81,73,.32)`, Hunk `rgba(120,140,200,.10)`,
  Meta `rgba(160,170,200,.08)`.
- **Hell** (neu, gleiche Rollen): `--bg #f4f5f9`, `--surface #ffffff`, `--surface-2
  #eceef5`, `--border #d9dce7`, `--border-strong #b9bfd0`, `--text #1b1e2a`,
  `--text-muted #5b6275`, `--text-faint #6b7280`, `--accent #14b8a6` (nur Füllung),
  `--accent-strong #0f766e` (Text, ≥ 5:1 auf bg und surface), `--on-accent #ffffff`,
  `--ok #15803d`, `--warn #b45309`, `--danger #be123c`, `--info #1d4ed8`, `--focus-ring
  #0f766e`, `--shadow rgba(15,23,42,.12)`, Diff: add `#e6ffec` / Gutter `#abf2bc`, del
  `#ffebe9` / Gutter `#ffb3ad`, Hunk `#dbe4ff`, Meta `#eef1f8`.
- **Kontrastregel**, an den Tokens gemessen: Text auf Flächen ≥ 4,5:1, Akzent-Text
  nimmt `--accent-strong` (nicht `--accent`), nie nur Farbe als Bedeutung (Diff hat
  immer `+`/`−`), Fokusring 2 px + 2 px Abstand.
- **Mechanik**: `<html data-theme="dark|light">` setzt die Variablen. Ein **externes
  klassisches Skript** `web/public/boot.js` (in `index.html` vor dem Modul geladen)
  setzt das Attribut **vor dem ersten Anstrich** passend zu
  `localStorage["commitsmith.theme"]` (`system|light|dark`, Default `system`) — kein
  Inline-Skript, die CSP der Shell (`script-src 'self'`) verbietet das. `boot.js` wird
  in `sw.js` in `SHELL` aufgenommen und der Cache-Name erhöht (auf `v2`), weil der
  Activate-Zweig alte Caches löscht. Bei `system` folgt ein `prefers-color-scheme`-
  Listener. Schalter in der Topbar ist ein Menü (Komponente `Menu`, Rolle `menu`,
  Pfeile, Enter, Escape): System / Hell / Dunkel mit Icon des aktuellen Modus;
  `<meta name="theme-color">` wird mitgezogen.

### 4. Diff-Ansicht nach GitLab-/GitHub-Vorbild

Grundlage: GitLab-Doku „Changes in merge requests“ (Dateikopf mit Pfad, `+n −m`,
Einklappen, Kontext aufklappen, zwei Zeilennummern-Spalten, Seite-an-Seite,
Leerzeichen ignorieren, Dateiliste) und GitHubs „Files changed“ (gleiche Bausteine).
Kommentare und „Viewed“ entfallen bewusst: beides sind Review-Werkzeuge, und Reviews
laufen bei Marc über die Weboberfläche des Git-Hosts (Entscheidung 27.12.).

- **Parser** (`features/diff/diff.ts`, rein, ohne DOM): wandert `DiffDto.text` in
  `{ hunks: [...], binary, notice }`.
  - `Hunk { header, oldStart, oldLines, newStart, newLines, lines }`,
  - `DiffLine { kind: context|add|del|meta, oldNo, newNo, text }` — Zeilennummern
    werden fortgeschrieben; `\ No newline at end of file` → `meta`;
    `Binary files … differ` → `binary: true`; `diff --cc`/`diff --combined`
    (Merge-Commit) → `notice: "merge"` (die History zeigt dann „Merge-Commit — kein
    Diff“). Tabs werden mit 4 Spalten dargestellt (CSS `tab-size: 4`), kein `innerHTML`.
- **Statistik `+n −m`** kommt **vom Server**: `FileDto` bekommt `add: u32` und
  `del: u32` aus `git diff HEAD --numstat` (binär → 0/0, nicht gezählt), einmal je
  `changes()`. Die Dateiliste zeigt diese Zahlen; der Datei-Kopf der Diff-Ansicht
  zählt aus dem geparsten Text (nur für die offene Datei, eine Quelle je Ort). Die
  Zeile für unversionierte Dateien zählt Zeilen (binär → 0).
- **Darstellung** je Datei: Kopf (Pfad, `alt → neu`, Statistik, Einklappen),
  Hunk-Kopf (`@@ -a,b +c,d @@` + Funktionskontext), Zeile =
  `[alt#] [neu#] [+|−| ] [text]`. Farben nur über Tokens.
- **Ansichten/Schalter** (pro Repo in localStorage):
  - *Inline* und *Seite-an-Seite* (`pair.ts` paart Lösch-/Hinzufügen-Läufe; Tests für
    ungleiche Läufe und Kontextzeilen).
  - *Leerzeichen ignorieren*: `Diff { …, ignore_whitespace }` → `git diff -w`.
  - *Mehr Kontext*: `Diff { …, context: Option<u32> }` (Zeilen; `None` = 3). Die
    Ansicht merkt sich `context`; Knopf „＋20 Zeilen“ erhöht (3 → 23 → 43 …),
    „Ganze Datei“ setzt `context = 100_000`. Ein Neuladen nach Auto-Reload wiederholt
    den letzten Aufruf mit denselben Schaltern. Untrackte Dateien haben kein
    `git diff` — der Server liefert für sie den Dateiinhalt als Ganzes (wie heute).
  - *Kontextmenü* (⚙): Pfad kopieren, Rohdiff in neuem Tab.
  - **Nicht enthalten:** „Viewed/Angesehen“ — gestrichen (nur für Reviews, siehe oben).
- **Server-Größe**: `DiffDto` erhält `truncated: bool`. Der Server kürzt Diff-Text
  über 512 KiB oder 20 000 Zeilen und setzt `truncated`; die Ansicht zeigt „Diff zu
  groß — erste 20 000 Zeilen“ statt leerer Fläche. Weitere Leerzustände: „keine
  Änderungen“, „Datei ist binär“.
- **History-Detail**: `Action::HistorySelect { id }` lädt Kopfdaten und `--numstat`
  (Dateien mit `add`/`del`) in `snapshot.commit` (ohne Diff, ohne ein zweites
  `history_select` — es *ist* derselbe Vorgang). `Action::HistoryDiff { id, path }`
  setzt `snapshot.commit.diff`. Aufräumregeln: neuer `HistorySelect` ersetzt `commit`
  und leert `commit.diff`; Basiswechsel leert `commit`; `commit`/`checkout` leeren
  `commit`; `reload` behält `commit`, wenn die ID noch in der Liste steht, sonst
  leert es ihn. `snapshot.diff` (Arbeitsbaum) und `snapshot.commit.diff` sind zwei
  getrennte Plätze und werden nie gemischt. Wurzel-Commit: Diff gegen den leeren
  Baum; Merge-Commit: Hinweis statt Diff (`--first-parent --numstat` für die Dateien).

### 5. Git-Werkzeuge (lazygit als Inspiration)

lazygit-Funktionen (README): Hunk-/Zeilen-Staging, interaktiver Rebase, Cherry-pick,
Bisect, Arbeitsbaum verwerfen, alten Commit ändern, Filtern, eigene Befehle,
Worktrees, Undo, Commit-Graph, Commits vergleichen. **Übernommen:** Stash, Amend,
Cherry-pick, Undo/Reflog, Bisect. **Später:** interaktiver Rebase, Worktrees,
Commit-Graph, Vergleich zweier Commits, Hunk-/Zeilen-Staging (eigenes Design).

**Gemeinsame Kernregeln (neu in `commitsmith-core`, mit Tests):**

- `working_tree_clean()` = `git status --porcelain` leer (unversionierte zählen mit).
  Benutzt von Cherry-pick, Bisect-Start, Stash-Pop-Hinweis und `reset --hard`.
- `head.pushed: bool` = Upstream vorhanden **und** `ahead == 0` (lokal, ohne Fetch —
  also „laut letztem Stand“). Kein Upstream → `false` (unbekannt).
  Regel (Marcs Entscheidung 27.12.): **warnen und zulassen** — wie in lazygit lassen
  sich auch gepushte Commits ändern (Amend, `undo_last`, `reset_to`); der Dialog
  nennt die Warnung deutlich, der Server blockiert nicht wegen `pushed`. `hard` nur
  bei sauberem Baum und Bestätigung. **Weil gepushte Historie ein Neuschreiben auf
  dem Remote nach sich zieht, wird genau dieser Weg sauber getestet:** Session-/
  Kern-Tests mit simuliertem Upstream (HEAD mit `ahead == 0`): Amend erlaubt und
  `head.pushed == true`; `undo_last` erlaubt; `reset_to` soft/mixed auf Vorfahr
  erlaubt, `hard` nur bei sauberem Baum; `head.pushed` bleibt `false` ohne Upstream;
  zusätzlich ein HTTP-Test, dass die Aktion durchläuft und der Snapshot die Warnung
  trägt.
- `reset_to`-Ziel muss ein Vorfahr von HEAD sein (`merge-base --is-ancestor`), sonst
  abgelehnt (Reflog-IDs können auf andere Branches zeigen).
- Alle `git`-Aufrufe bleiben in `infrastructure/git.rs`; der Server enthält keine
  Aufrufe und keine der Zeichenketten `"push"`, `"pull"`, `"fetch"` (Architecture-
  Test), auch nicht als Stash-Unterbefehl.
- **Amend gehört in den Kern:** `git::commit(root, message, amend)` und ein
  `amending`-Merker im `Composer` (die TUI kennt Amend noch nicht — sie bleibt
  unverändert, der Merker ist standardmäßig `false`; TUI-Umbau später).
- **Konflikt-Zustand:** `conflict: { kind: "cherry_pick" | "stash_pop", summary } |
  null`; solange gesetzt, sind `commit`, `amend`, `checkout`, `create_branch`,
  `cherry_pick`, `bisect_start`, `stash_pop` gesperrt; erlaubt sind `stage`/`unstage`,
  `diff` und `conflict_abort` (Cherry-pick: `git cherry-pick --abort`; Stash-Pop:
  `git reset --merge`, Stash-Eintrag bleibt) bzw. `conflict_continue` (Cherry-pick:
  `git -c core.editor=true cherry-pick --continue`, wenn keine unmerged Pfade mehr
  da sind; ein normales `commit` tut es nicht mehr still).

| Werkzeug | Wo | Vorgänge (neu) | Regeln |
|---|---|---|---|
| **Stash** | Branches-Ansicht, Karte „Stash“ (Anzahl in der Seitenleiste) | `stash_push {message, untracked}`, `stash_pop {index}`, `stash_apply {index}`, `stash_drop {index}` | „Verwerfen“ fragt; Pop-Konflikt → `conflict` statt stiller Übernahme |
| **Amend** | Commit-Leiste, Knopf „Amend“ | `amend_load {replace}`, `amend_cancel`; `commit` schreibt mit `--amend` | `amend_load` bei nicht leerem Entwurf: 409 „Entwurf nicht leer“, UI fragt nach und sendet `replace: true`; `amend_cancel` leert Entwurf und Merker; nach Commit Merker aus; `head.pushed` → Warnung im Dialog, Aktion bleibt zulässig (wie lazygit) |
| **Cherry-pick** | History-Detail, „Auf HEAD anwenden“ | `cherry_pick {id}`, `cherry_pick_abort`, `cherry_pick_continue` | sauberer Baum nötig; Konflikt s. o. |
| **Undo** | History-Kopf: „Letzten Commit rückgängig“ + Reflog-Liste „hierher“ | `undo_last` (`reset --soft HEAD~1`; nur wenn HEAD kein Merge und Baum nicht im Konflikt), `reset_to {id, mode: soft|mixed|hard}` | Ziel = Vorfahr von HEAD; `hard` nur sauberer Baum, mit Typ-Bestätigung im Dialog; `head.pushed` → Warnung, Aktion bleibt zulässig |
| **Bisect** | Seitenleisten-Block + Banner: „Bisect läuft · ~N Schritte · [Gut] [Schlecht] [Beenden]“; Start im History-Detail („diesen Commit als gut“) | `bisect_start {good, bad}` (bad = HEAD), `bisect_mark {good|bad}`, `bisect_reset` | nur sauberer Baum; Dateien über `git rev-parse --git-path BISECT_*`; `steps_left: Option<u32>` aus der git-Ausgabe „roughly N steps“ mit `LC_ALL=C` (nach Neustart unbekannt → `None`, Banner zeigt „läuft“); solange aktiv `commit`, `checkout`, `create_branch` gesperrt; `bisect_reset` stellt den Ausgangsstand wieder her |

**Tag-Werkzeug (neu, Marcs Vorschlag 27.12.):**

- **Vorschlag** kommt aus dem Kern, nicht aus dem Client: `ReleasePlan` kennt bereits
  `SemVer::bump`, `bump_for` (breaking → Major, `feat` → Minor, `fix`/`perf` → Patch,
  sonst `None`; vor 1.0 geht ein Major-Sprung auf die Minor-Zahl) und
  `latest_tag`/`version_of_tag`. `tag_suggestion: { current, next, bump, exists }`
  im Snapshot wird über die Commits **seit dem höchsten Versions-Tag** auf HEAD
  gerechnet (unabhängig von der gewählten Release-Basis der History-Ansicht).
  `exists` = Tag `v<next>` ist lokal schon vergeben; gibt es noch keinen Tag, ist
  `next` = `0.1.0` (wie im Release-Plan).
- **Ort:** Release-Karte der History-Ansicht zeigt „v0.5.0 → v0.6.0 (minor)“ mit
  Knopf **„Tag v0.6.0 setzen“**; der Name ist vor dem Setzen editierbar (SemVer mit
  oder ohne `v`, `v` wird ergänzt). Zweiter Knopf/Schalter **„Automatisch nach
  Commit taggen“** (localStorage `commitsmith.autotag`, Default **an** — Marcs
  Wunsch). Automatik heißt: **nach einem erfolgreichen Commit aus der Oberfläche**,
  wenn `bump != none` und `exists == false`, sendet der Client sofort
  `tag_create {}`; bei `none` (z. B. `chore`, `docs`) passiert nichts.
- **Regeln (Kern/Server):** immer **annotated** auf HEAD
  (`git tag -a vX.Y.Z -m "commitsmith X.Y.Z"`), Name muss `SemVer` sein (parse wie
  bisher, kein `nightly`), existierender Tag → 409; Tag auf Wunsch-Name nur, wenn
  er dem Muster `vX.Y.Z` entspricht und nicht existiert. Kein Tag während eines
  Konflikts oder Bisects. **Automatik nur auf dem Standard-Branch** (Default-Branch
  lokal über `git symbolic-ref refs/remotes/origin/HEAD`, sonst `main`, sonst der
  einzige Branch; ohne Remote gilt jeder Branch) — sonst würde ein Feature-Branch-
  Commit einen Release-Tag auf ungemergtem Stand anlegen. Der manuelle Knopf
  funktioniert auf jedem Branch, mit Bestätigung und Hinweis „nur lokal“.
- **Kein Push:** der Server pusht nie (Architecture-Test). Nach dem Setzen zeigt
  die Karte „Tag v0.6.0 lokal gesetzt — veröffentlichen mit
  `git push origin v0.6.0`“ (kopierbarer Text). Löschen/Umbenennen von Tags ist
  nicht in dieser Runde.
- **Kern/API:** `infrastructure::git::create_tag(root, name, message)` (einziger
  neuer git-Aufruf), `domain::release::next_tag(tags, commits) -> TagSuggestion`
  (rein, getestet); `Action::TagCreate { name: Option<String> }`; `tag_suggestion`
  im Snapshot. Tests: `next_tag` (kein Tag → 0.1.0, feat/fix/breaking/chore,
  existierender Tag), `create_tag` (annotated, doppelt → Fehler), Session-Regeln
  (Automatik-Sperre auf Feature-Branch, Konflikt/Bisect).

**Snapshot-Erweiterungen** (im `Session` **gecacht**, neu berechnet bei `reload` und
nach Zustandsänderungen — nicht bei jedem `set_field`): `stashes`, `bisect`,
`reflog` (letzte 50 Einträge), `amending`, `head`, `conflict`, `tag_suggestion`.
Fehlertexte kommen weiter aus dem Kern.

### 6. Automatische Aktualisierung

**Server — neu laden ohne Entwurf zu verlieren:**

- `Session::reload()` liest Git-Zustand neu (Dateien, Branches, History, Plan,
  Repo-Zeile, Kopf, Stashes, Bisect, Konflikt) und erhöht `revision` **nur, wenn
  sich ein Fingerabdruck geändert hat** (HEAD-ID + `git status --porcelain` +
  Branch-Kopf-IDs). Es ruft **nicht** `after_branch_change` auf und fasst den
  `Composer`-Entwurf nicht an (kein `set_branch`/Reseed von Typ/Footer).
  `Action::Refresh` bleibt wie heute (lädt neu und seedet Footer).
- **Überwacher:** `notify`-Crate (neu in `commitsmith-server`), überwacht Arbeits-
  baum (ohne `.git/objects`, `node_modules`, `target`) und `.git/index`, `.git/HEAD`,
  `.git/refs`, `.git/BISECT_*`. Ereignisse werden 350 ms entprellt; alle 10 s ein
  Abgleich (Fingerabdruck neu lesen) fängt verlorene Ereignisse. **Der Überwacher
  läuft, solange eine Sitzung offen ist** (Start bei `open`, Stopp bei `close`) —
  unabhängig von SSE-Zuhörern, damit auch das Polling neue Revisionen sieht. Ein
  eigener Thread signalisiert einen Tokio-Task, der `reload` ausführt und die neue
  Revision veröffentlicht.
- **Ereignisbus:** `tokio::sync::broadcast` **außerhalb** des `Arc<Mutex<Session>>`
  (Handler halten den std-Lock nie über `.await`). `GET /api/events` ist ein Stream
  aus dem Empfänger (`tokio-stream`, Feature `sync`); Payload `event: changed` mit
  `{"revision": n}`, alle 20 s ein Kommentar-Ping. Neue Abhängigkeiten: `notify`,
  `tokio-stream`, Tokio-Feature `time` (explizit in `[workspace.dependencies]` bzw.
  Server-`Cargo.toml`).
- **Route und Schutz:** `/api/events` liegt im `/api`-Nest unter denselben Token-
  und Host-Schichten wie alles andere (kein zweiter Guard). Token nur im
  `Authorization`-Header, nie `?token=` (Proxy-Logs). Ohne offenes Repo: Stream
  bleibt offen, sendet nur Pings; `GET /api/snapshot` antwortet 409.
- **Client:** `fetch("/api/events")` + Stream-Reader (Header möglich), Reconnect mit
  Backoff. 401 → nicht wiederholen, Banner „Token fehlt oder ungültig“; Token ändern
  schließt den Strom und öffnet ihn neu. Nach zwei Fehlschlägen Polling von
  `/api/snapshot` alle 3 s; **409 heißt „kein Repo offen“, kein Fehler**. Bei
  `changed`/neuer Revision: laden, **nur** wenn die Aktions-Warteschlange leer und
  der Tab sichtbar ist; sonst merken und danach bzw. beim Sichtbarwerden ausführen.
  Antworten mit `revision` ≤ zuletzt angewandter Revision werden verworfen. Ist der
  Diff einer Datei offen und ihr Text kam in der Liste, wird er mit denselben
  Schaltern neu geladen. Scrollposition und gewählte Datei bleiben (Store-Zustand,
  nicht DOM).

**Tippen während Aktualisierungen (`state/draft.ts`):**

- `oninput` schreibt nur in den Store-Entwurf (kein Render pro Tastendruck, Feld
  bleibt dirty). Nach 250 ms Ruhe geht ein `set_field` durch die Warteschlange;
  Antwort und Auto-Reload-Snapshots werden **zusammengeführt**: Serverfelder werden
  nur für **nicht** dirty Felder übernommen, dirty Felder behalten den Entwurfstext;
  Fokus, Caret und Scrollung stellt der Fokus-Retter her. `set_field` bleibt damit
  serverseitig die Quelle für Lint/Repair/Commit (wie im TUI-Kern), aber ein Reload
  kann getippten Text nicht mehr überschreiben.
- Nach `commit`/`reuse`/`amend_load`/`repair` werden dirty Felder verworfen (der
  Server ist dann die Wahrheit).

### 7. Server-Vertrag: Änderungen im Überblick

- `Action::Diff { path, staged, context: Option<u32>, ignore_whitespace: bool }`;
  `DiffDto { path, staged, text, truncated }`.
- `FileDto` + `add: u32`, `del: u32` (aus `git diff HEAD --numstat` in `changes()`).
- `Action::HistorySelect { id }` (ersetzt das bisherige `history_select`, lädt
  Kopfdaten + Dateiliste), `Action::HistoryDiff { id, path }`;
  `Snapshot.commit` wie in Abschnitt 4 beschrieben.
- Werkzeuge aus Abschnitt 5 (inkl. `Action::TagCreate { name: Option<String> }`);
  `conflict`, `bisect`, `stashes`, `reflog`, `amending`, `head`, `tag_suggestion`
  im Snapshot (gecacht).
- `GET /api/events` (SSE).
- **Architecture-Test:** Serverquellen dürfen weiter kein `Command::new("git")` und
  keine `"push"`/`"pull"`/`"fetch"`-Literale enthalten.
- **Tests:** Rust-Unit-Tests im Kern (Amend-Merker, `working_tree_clean`,
  `head.pushed` inkl. gepushter Kopf: Amend/Undo/Reset erlaubt und warnend,
  Reset-Vorfahr, Bisect-Ausgabe-Parsing mit `LC_ALL=C`, Stash-Liste,
  Numstat, Diff-Kürzung, Konflikt-Erkennung); Session-Tests (reload ohne Reseed,
  Revision nur bei Änderung, Historien-Aufräumregeln, Konflikt-Sperren); HTTP-Tests
  (Diff mit `context`/`ignore_whitespace`, `truncated`, `events` — eigener Listener
  + Socket-Leser mit Zeitlimit, nicht der `oneshot`-Helper, der nie endet; 401 für
  `/api/events`; `/api/snapshot` 409 ohne Repo). TS-vitest: Parser, `pair`,
  Theme-Auflösung, Persistenz-Allowlist, Draft-Zusammenführen (dirty bleibt),
  Store-Reduzierer, Formatierung (`+n −n`, Zähler). CI-Web-Job bekommt `npm test`.

### 8. Bedienbarkeit und Tastatur

- Menüs (Theme, Überlauf, Datei-⚙, Stagen-alle, Kontextmenüs der Listen) sind
  Komponente `Menu` mit Rolle `menu`/`menuitem`, Pfeiltasten, Enter, Escape, Fokus
  zurück auf den Auslöser.
- Dialoge (Picker, Bestätigungen, `hard`-Reset) nutzen `Modal`: `role="dialog"`,
  `aria-labelledby`, Fokus hinein, Seite `inert`, Escape, Fokus zurück.
- Die 64-px-Seitenleiste behält `aria-label` je Eintrag; Werkzeug-Block-Einträge
  ebenso.
- Dateiliste und Commit-Liste sind mit Pfeiltasten bedienbar (`role="listbox"` bzw.
  Buttons mit Roving-`tabindex`), Enter öffnet, Leertaste staget.
- Fokusringe sichtbar (Token `--focus-ring`), nie `outline: none` ohne Ersatz.

## Reihenfolge (je Scheibe eigener Branch, PR, CI; Release nur auf Marcs Wort)

1. **Scheibe 15 — Fundament ohne sichtbare Änderung.** `main.ts` in Store,
   Komponenten, Ansichten, Features aufteilen — **mit den heutigen Grenzen**:
   Dateiliste und Diff bleiben (wie heute) in `BranchesView`, `CommitView` ist nur
   das Formular; das Verschieben in die Commit-Ansicht ist Scheibe 16. CSS in Tokens/
   Basis/Layout/Komponenten/Ansichten; vitest einrichten, `npm test` in CI; reine
   Teile (Theme-Auflösung, Persistenz, Formatierung, Fokus-Retter, Picker-Zustand
   inkl. Sequenzschutz) testen. Nachweis „keine Verhaltensänderung“: DOM-Auszug von
   `#app` auf einem festen Smoke-Repo vorher/nachher per Skript vergleichen plus
   Browser-Smoke.
2. **Scheibe 16 — Neues Layout und Themes.** Shell mit Seitenleiste, Topbar, breitem
   Arbeitsbereich; Dateiliste + Diff wandern in die Commit-Ansicht unter die
   Commit-Leiste; Branches und History neu geordnet; helles Theme, `boot.js`,
   Theme-Menü, Systemstart; Picker als Modal-Komponente; Komponenten für Menüs/Dialoge.
3. **Scheibe 17 — Diff-Viewer.** Parser + Darstellung (Zeilennummern, Hunks,
   Statistik, Einklappen, ＋20 Zeilen/ganze Datei, Seite-an-Seite,
   Leerzeichen, Kürzungshinweis); Server `context`/`ignore_whitespace`/`truncated`,
   `FileDto.add/del`; Diff im History-Detail (Server-Vorgänge + UI).
4. **Scheibe 18 — Auto-Reload.** `Session::reload`, Überwacher, Ereignisbus,
   `/api/events`, Client-Strom mit Polling-Fallback, Verbindungsanzeige, Refresh-Knopf
   ins Menü, Draft-Zusammenführung.
5. **Scheibe 19 — Git-Werkzeuge I.** Stash, Amend, Cherry-pick (inkl. Abort/Continue),
   Undo/Reflog.
6. **Scheibe 20 — Git-Werkzeuge II.** Bisect (Start, Markieren, Beenden, Banner).
7. **Scheibe 21 — Tag-Werkzeug.** `next_tag`/`create_tag` im Kern, `tag_create`,
   Vorschlag in der Release-Karte, „Automatisch nach Commit taggen“ (Default an,
   nur bump-würdig, nur Standard-Branch), Hinweis auf `git push origin <tag>`.

15 → 16 ist Pflicht (Umbau vor sichtbarer Änderung). 17 und 18 sind unabhängig
voneinander; 19/20 setzen das neue Layout voraus.

## Was dem Umsetzer bleibt (Builder-Entscheidungen — nicht offen für Marc)

- Store-Zuschnitt, Abo-Mechanik, genaue Props; Schlüsselkonvention für `data-focus`
  (`bereich:objekt:aktion` ist gesetzt).
- Konkrete Abstände/Rundungen/Schatten im Tokensatz; Schwellen für „zu groß“ sind
  gesetzt (512 KiB / 20 000 Zeilen).
- Parser-Details (Tabs, `\ No newline`, Hunk-Kontextzeile).
- Bestätigungs-UI jenseits von „hard“-Reset (ein Dialog mit klarem Wort).
- Testaufbau von vitest, ob im selben `src`-Baum (ja, `*.test.ts`).
- Umgang mit Symlinks/Junctions im Überwacher; Filterliste.
- Anzeige von losgelöstem HEAD (Topbar `detached at <sha>`).

## Entscheidungen von Marc (27.12.)

1. **Gepushte Commits:** dürfen geändert werden (Amend, Undo, Reset) — mit deutlicher
   Warnung, nicht blockiert, wie in lazygit; der Weg wird gründlich getestet
   (Abschnitt 5).
2. **Git-Werkzeuge:** wie vorgeschlagen (Stash, Amend, Cherry-pick, Undo/Reflog in
   Scheibe 19, Bisect in Scheibe 20); Hunk-/Zeilen-Staging bleibt ein späteres
   eigenes Design.
3. **„Angesehen“/Viewed:** gestrichen — nur für Reviews sinnvoll, und Reviews
   passieren über die Weboberfläche.
4. **Tag-Werkzeug:** wie vorgeschlagen (Scheibe 21): Vorschlag aus dem Kern, Knopf
   in der Release-Karte, Automatik nach dem Commit default an, nur bump-würdig, nur
   Standard-Branch, nur lokal mit Push-Hinweis.
5. **Authentifizierung (27.12.):** für ein Git-Werkzeug nicht nötig. In dieser Runde
   wird **keine neue Authentifizierung** geplant: kein Login, keine Benutzer, keine
   Sitzungen. Das bestehende optionale LAN-Token aus v0.4.0 (`--host` jenseits
   Loopback verlangt `--token-file`, Host-Prüfung) bleibt als Opt-in unverändert;
   die PWA zeigt das Token-Feld nur, wenn der Server es tatsächlich verlangt (401),
   das Overflow-Menü trägt „Token…“ nur dann. SSE-Header und 401-Behandlung aus
   Abschnitt 6 gelten nur für diesen Opt-in-Fall.

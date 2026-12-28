# Scheibe 17 — Diff-Viewer

Datei: `docs/superpowers/specs/2026-12-27-web-oberflaeche-design.md`, Abschnitt 4 und 7.
Branch: `feat/slice-17-diff-viewer` ab `main` (`823b97d`).

## Ziel

Der Diff wird zum Lesegerät: Server liefert Kontext, Leerzeichen-Option, Kürzung,
Statistik und Commit-Details; die Seite parst, nummeriert, paart und zeigt ihn
mit Einklappen, ＋20 Zeilen, ganzer Datei und Seite-an-Seite.

## Schritte

- [x] **Kern (`git.rs`)**: `DiffOptions { context, ignore_whitespace }`,
  `DiffText { text, truncated }`, Grenzen 512 KiB / 20 000 Zeilen mit
  `truncate_diff`; `diff_limited` für Arbeitsbaum (`-U<n>`, `-w`); `diff_for`
  bleibt als Wrapper für die TUI. `untracked_diff` baut für unversionierte
  Dateien einen Unified-Diff aus dem Inhalt (binär → Binary-Zeile).
  `numstat` parst `git diff HEAD --numstat -z` (Umbenennung mit Altpfad);
  `changes()` füllt `ChangedFile.add/del` (unversioniert: Zeilen gezählt,
  binär 0/0). `commit_files` aus `git show --numstat -z --format= --first-parent`,
  `commit_diff` aus `git show --format= -- <pfad>` (Merge: `diff --cc <pfad>`
  als Hinweis). Unit-Tests je Funktion.
- [x] **API (`api.rs`)**: `Action::Diff { path, staged, context,
  ignore_whitespace }` (Defaults für alte Clients), `Action::HistoryDiff { id,
  path, context, ignore_whitespace }`, `DiffDto.truncated`, `FileDto.add/del`,
  `CommitFileDto`, `CommitDetailDto` (Kopf, `merge`, Dateien, `diff`),
  `Snapshot.commit`. Parse-/Roundtrip-Tests.
- [x] **Session (`session.rs`)**: `Diff` nutzt Optionen und `untracked_diff`;
  `HistorySelect` lädt `commit` (Kopf + Numstat) und leert den alten Diff;
  `HistoryDiff` setzt `commit.diff` (lädt den Kopf bei Bedarf); Aufräumen:
  Basiswechsel/Commit/Checkout leeren `commit`, `reload` behält ihn nur, wenn
  die ID noch in der Liste steht. Session- und HTTP-Tests (Kontext,
  Leerzeichen, Kürzung, Historie-Diff, Merge-Hinweis).
- [x] **Web-Parser (`features/diff/diff.ts`, `pair.ts`)**: rein, ohne DOM —
  Hunks mit fortgeschriebenen Zeilennummern, `meta` für `\ No newline …`,
  binär, Merge-Hinweis (`diff --cc`/`diff --combined`); `pairRows` paart
  Lösch-/Hinzufügen-Läufe und setzt Kontextzeilen auf beide Seiten. Tests für
  ungleiche Läufe, Kontext, fehlende Zeilenangaben, CRLF.
- [x] **Web-Ansicht (`features/diff/view.ts`)**: Dateikopf (Pfad, `alt → neu`,
  `+n −m`, Einklappen), Hunk-Köpfe, Zeilen `[alt#] [neu#] [+|−| ] [text]` mit
  `tab-size: 4`; Schalter Inline/Seite-an-Seite, Leerzeichen ignorieren,
  ＋20 Zeilen, Ganze Datei, ⚙-Menü (Pfad kopieren, Rohdiff in neuem Tab per
  Blob-URL); Hinweise für Kürzung, binär, keine Änderungen, Merge, Laden.
- [x] **Zustand**: `diffSideBySide`, `diffIgnoreWhitespace`, `diffContext` pro
  Repo in `localStorage` (`commitsmith.diff`, Allowlist), `reloadDiff()`**
  wiederholt den letzten Aufruf mit den aktuellen Schaltern (Grundlage für
  Auto-Reload); Token `commitsmith.diff` in `persist.ts` + Test.
- [x] **History-Detail (`HistoryView.ts`)**: Dateiliste mit `+n −m`,
  Klick auf die Datei → `history_diff`; derselbe Viewer (ohne Einklappen? mit),
  Merge-Commit zeigt den Hinweis statt Diff.
- [x] **CSS**: Tokens für `+`/`−`-Zeilen, Nummernspalten, Paar-Layout; kein
  `innerHTML` für Daten.
- [x] **Gate**: fmt, clippy `-D warnings`, `cargo test`; Web-Build + Tests;
  Browser-Smoke auf dem Smoke-Repo (Diff laden, Kontext, Seite-an-Seite,
  History-Detail mit Datei-Diff).
- [x] **Plan/PR**: Haken setzen, PR mit Zusammenfassung, Review-Subagent.

## Build-Entscheidungen

- Die Kürzung lebt im Kern (`truncate_diff`), damit TUI-Wrapper und Server
  dieselbe Regel haben; `diff_for` bleibt ohne Kürzung (TUI-Verhalten).
- Unversionierte Dateien bekommen serverseitig einen synthetischen
  Unified-Diff (`--- /dev/null`, alles `+`), damit der Parser eine Form kennt.
- Merge-Commits liefern `diff --cc <pfad>`, der Parser setzt `notice: "merge"`
  → die Ansicht zeigt „Merge-Commit — kein Diff“; die Dateiliste kommt aus
  `--first-parent --numstat`.
- Schalter wirken auf Arbeitsbaum- und Commit-Diff gleich (HistoryDiff trägt
  dieselben optionalen Felder).
- Der Viewer hängt an `.diff-tools` ein Menü `menu:diff` (gleiche Komponente
  wie Theme/Überlauf); `app.ts` klappt ein Menü, das unten aus dem Viewport
  ragen würde, per Klasse `.up` nach oben (kein Inline-Style, CSP).
- `app.ts` merkt sich die Scrollstände aller `[data-scroll]`-Container (`.main`,
  Dateiliste, Diff-Body, History-Spalten): jedes Neurendern nach einem Schalter
  baute den DOM neu und sprang sonst an den Anfang des Diffs zurück.
- `prefs.ts` schreibt einen JSON-Block unter `commitsmith.diff`
  (`{ "<repo>": { sideBySide, ignoreWhitespace, context } }`); Lesefehler und
  ungültige Einträge fallen auf die Defaults zurück, Kontext > 100 000 wird beim
  Schreiben verworfen.

## Review-Fixes (Verdikt: Found 12 issues, rest fine)

- **Seite-an-Seite-Linearnummern (mittel):** `sideCell` bekam die Seite nicht und
  zeigte in der Alt-Spalte `line.newNo ?? line.oldNo` — bei Kontextzeilen nach
  Einfügungen also die falsche Nummer. Neuer reiner Helfer `sideNumber(line,
  side)` in `pair.ts` (streng eigene Seite), Test mit versetzter Kontextzeile.
- **Schalter luden den versteckten Commit-Diff (mittel):** `reloadOpenDiff`
  bevorzugte `snapshot.commit.diff`; richtet sich jetzt nach `state.view`. Der
  Layout-Schalter (Inline/Seite-an-Seite) löst keinen Server-Aufruf mehr aus.
- **⚙-Menü rechts abgeschnitten (mittel):** `fitOpenMenus` klappt zusätzlich
  horizontal (`right`-Klasse, `left: auto; right: 0`), wenn das Popup über den
  rechten Rand liefe.
- **Seite-an-Seite schnitt lange Zeilen ab (mittel):** Zellen sind jetzt
  `max-content`-breit, die Spalten `minmax(max-content, 1fr)`, `.diff-body`
  scrollt waagerecht statt `overflow: hidden`.
- **Kontrast der Gutter-Nummern (mittel):** neues Token `--diff-gutter-text`
  (dunkel `#e8e8ee` → 6,6:1/7,9:1 auf den Guttern; hell `#1b2a22` → 11,5:1/8,8:1,
  gemessen mit `contrast_diff.py`).
- **Unversionierte Dateien (nit):** `untracked_stats` zählt Zeilen in 64-KiB-
  Blöcken und bricht bei NUL ab (konstanter Speicher); `untracked_diff` liest
  höchstens 512 KiB + 1 und markiert den Rest als `truncated`.
- **Kontext/Größe (nit):** `context` wird serverseitig auf `MAX_CONTEXT`
  (100 000) geklemmt; `process::git_capped` liest git-stdout höchstens
  `DIFF_MAX_BYTES`, killt das Kind danach — `diff_limited` und `commit_diff`
  nutzen es (Test in `process.rs`).
- **Einklapp-Zustand (nit):** `diffCollapsed` wird beim Öffnen eines anderen
  Diffs zurückgesetzt (Datei-, Commit- und History-Dateiklick).
- **Basiswechsel (nit):** `setHistoryBasis` lädt nach `history_basis` den
  ausgewählten Commit per `history_select` neu, damit Zeile und Detail zusammen-
  passen (Server-Aufräumregel unverändert).
- **aria-label (nit):** `.diff-body` trägt `role="region"`.
- **Kürzungs-Tests (nit):** Session-Test mit 20 005-Zeilen-Datei (`truncated`
  true, auf 20 000 Zeilen geschnitten), HTTP-Test mit derselben Datei; die
  Hinweiszeile selbst ist als reines `diffNotice` getestet (`diff.test.ts`).
- **Umbenennung + Statistik (nit):** `changes()` faltet bei `origin` auch die
  Numstat-Zeile des Altpfads in `add/del`; Test in `session_tests.rs`.

Offen als Rest-Risiko (bewusst): ein Browser-Smoke der UI-Fixes war in diesem
unattended Lauf nicht möglich (Browser-Tool gesperrt); Server-Pfade sind per
HTTP-Test und curl geprüft, die reinen Teile per vitest.

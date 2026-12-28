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

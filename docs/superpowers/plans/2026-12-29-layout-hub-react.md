# Layout-Makeover „Hub“ + React-Umstellung

Stand: 29.12.2026. Entscheidungen: Entwurf **B (Hub)**, React + TypeScript +
Vite, Reihenfolge L0 → L1 → L2 → L3 → L4 → L5 → L6 → L7.

## Leitlinien

- Aktionen stehen oberhalb der Arbeitsfläche; jede Aktion hat einen
  verständlichen Tooltip (Hover und Tastaturfokus).
- Navigationsbegriffe nach Aufgaben: Übersicht, Änderungen, Verlauf,
  Branches, (Stashes ab L1); Einstellungen als Zahnrad.
- Vite bleibt das Build-Werkzeug (TS/JSX, Produktionsbundle, Dev-Server);
  `@vitejs/plugin-react` ist die einzige React-Ergänzung.
- Backend und `api.ts` bleiben unverändert; reine Fachmodule und deren
  Vitest-Suite werden wiederverwendet.
- Blockierende Aktionen nutzen das vorhandene Overlay; Fetch läuft im
  Hintergrund mit Fortschrittszeile und Aktionstext. Branch-Vorschau ist
  entprellt (250 ms) und nie global blockierend.
- Das offene Repository ist die kanonische Quelle für die Auswahl im
  Repo-Dropdown; ein abweichend gespeicherter Pfad darf das Feld nicht leeren.

## Scheiben

### L0 · React-Shell + Layout

- [x] **L0a** React/Vite-Grundlage, Hub-Shell (Topbar, Navigation,
  Aktionsleiste, Tooltips, globaler Fortschritt, Übersicht), Legacy-Ansichten
  als Übergang eingebettet.
  - [x] Repo-Auswahl aus dem offenen Snapshot (`selectedRepoValue`, Tests).
  - [x] Branch-Vorschau entprellt, ohne globales `busy`; Öffnen des Dialogs
    löst keine Anfrage mehr aus.
  - [x] Fetch blockiert die Seite nicht mehr; Fortschritt nennt die Aktion.
- [x] **L0b** Änderungen/Commit-Ansicht als React-Komponenten portieren
  (Dateiliste, Diff, Commit-Formular, Staging, Verwerfen, Konfliktbanner).
- [x] **L0c** Verlauf/History als React portieren (Commit-Liste, Details,
  Reflog, Release-Notes).
- [x] **L0d** Branches, Remote, Integration und Stash-Karte als React portieren.
- [x] **L0e** Einstellungen portieren und bereinigen: `profile` aus der
  Normalansicht entfernen (Config bleibt lesbar); `user`/`prefix` durch klare
  Co-Autor-Felder ersetzen; jedes verbleibende Feld zeigt seine Wirkung.
- [x] **L0f** Alte imperative Ansichten und `dom.ts`-Reste entfernen; Browser-
  Smoke auf 1440/1100/760px.

### L1 · Stash-Verwaltung

- [x] Eigene Stashes-Ansicht: anlegen (Nachricht, untracked), Diff-Vorschau
  pro Datei, anwenden, pop, verwerfen. Backend um `stash_show` erweitern.

### L2 · Commit-Graph

- [x] Graph im Verlauf mit Zweigen, Merge-Linien, Auswahl und Details.

### L3 · Vergleich zweier Commits

- [x] Zwei Commits markieren, Dateiliste und Diff-Vergleich in eigenem Tab.

### L4 · Hunk-/Zeilen-Staging

- [x] Hunk- und Zeilenaktionen im Diff-Arbeitsplatz mit Fokusmodus:
  Hunk/Zeilen stagen und unstagen (Mehrfachauswahl, Index-/Arbeitsbaum-Umschalter
  bei teilweise gestagten Dateien), Diff-Fokusmodus per Button/Esc.

### L5 · Merge-Konflikt-Zauberstab

- [x] Zauberstab im Konflikt-Dialog: Vorschau über `git merge-file`
  (eine Seite = Basis, gleiche Änderungen, nicht überlappende Stellen),
  „Sichere Teile übernehmen“ schreibt nur den Arbeitsbaum und lässt Marker
  sowie Index unangetastet; vollständig sichere Fälle werden gestaged, nie
  automatisch committet. Binär-, Symlink-, Add/Delete- und Löschkonflikte
  bleiben manuell; Unit-/Session-Tests und Browser-Smoke.

### L6 · Interaktiver Rebase

- [x] Commit-Liste mit pick/reword/squash/drop, Vorschau, Konfliktfluss:
  `rebase_plan` + `rebase_interactive` mit generierter Todo-Datei; UI im
  Branches-Bereich mit Aktionen, Nachrichtenfeldern, Stale-Schutz und
  Abbruch; Konflikte laufen über das bestehende Operationsbanner. Merge-
  Commits im Bereich werden abgelehnt; Tests für alle Aktionen und
  Konflikt/Abbruch.

### L7 · Worktrees

- [ ] Worktree-Liste in Branches: öffnen, anlegen, entfernen.

## Hub-Findings (Dezember 30)

Kleinere Punkte direkt erledigt, größere in L4–L7 bzw. hier eingeplant.

- [x] Appname und Version auf eine Linie bringen (`v0.12.0` ohne doppeltes `v`).
- [x] Repo-Dropdown: nur Repo-Namen, offenes Repo nicht doppelt (auch bei
  abweichender Pfadschreibweise; `repositoryOptions` mit Tests).
- [x] Repo-Wechsel zeigt den globalen Fortschrittsbalken „Repository wird
  geöffnet …“ und sperrt die Auswahl währenddessen.
- [x] Tooltips laufen über eine einzige globale Blase: 3 s Verzögerung beim
  Hovern, sofort bei Tastaturfokus, Kollision an den Bildschirmrändern, keine
  doppelten nativen Titel mehr.
- [x] Funktionsloses Einstellungsicon oben rechts entfernt (Einstellungen
  bleiben in der Navigation).
- [x] „Basis“-Commit wird beim Repo-Wechsel zurückgesetzt.
- [x] Commit-Befunde als eine zusammengehörige Box (Kopf, Liste, Reparieren).
- [x] Button-Texte kürzer, mit Icon und ausführlichem Tooltip; Layoutsprünge
  durch feste Höhe/Gewicht reduziert.
- [x] Fetch/Pull/Push nur noch in Branches; „Neuer Branch“ nur noch dort.
- [x] Footer-Schlüsselwort steht vor der Co-Autor-Zeile im Commit-Footer.
- [x] Konventionelle Commit-Nachrichten (`feat(web): …`, `fix(web): …`,
  `perf(web): …`); gemergte Arbeitsbranches werden aufgeräumt.
- [x] Performance: Legacy-Host wird ohne Dialog/Banner nicht mehr pro Render
  neu gebaut; History-Graph/Layout werden über Commit-IDs memoisiert,
  Zeilen nutzen `content-visibility: auto`.
- [x] L4 Hunk-/Zeilen-Staging mit Fokusmodus (erledigt).
- [x] L5 Merge-Konflikt-Zauberstab (erledigt).
- [x] L6 Interaktiver Rebase (erledigt).
- [ ] L7 Worktrees (eigener Arbeitsblock).

## Hub-Findings (2)

- [x] Zeilen-Stage-Checkboxen größer und besser treffbar machen (22-px-
  Schaltflächen, größere Grid-Spalte, auch Seite-an-Seite).
- [x] Branches-Dropdown neben dem Repo mit Branch-Liste und „Neuer Branch“;
  Branches-Ansicht hat keinen eigenen Anlegen-Knopf mehr.
- [x] Separate Branches-Ansicht entfernt: Branch-Wechsel und Anlegen im
  Topbar-Dropdown, Fetch/Pull/Push in der Aktionsleiste, Merge/Rebase/
  Interaktiv in der Übersicht; Stash-Karte war bereits doppelt und entfällt.
- [x] „Vorlage aus der History“ beschleunigt: Aktion ohne blockierendes
  Overlay, History-Cache im Server; lokale Messung ~30 ms statt ~48 ms.
- [x] Topbar-/Unterseiten-Redundanz bereinigt: Branches-Ansicht und doppelte
  Stash-/Branch-Anlegen-Wege entfernt; Dateiaktionen bleiben bewusst
  granulär pro Datei.
- [x] Typwechsel im Commit-Formular ohne Gedenksekunde: Formular und Vorschau
  werden sofort optimistisch aktualisiert, Serverantwort korrigiert danach.
- [x] Commit-Auswahl: Auswahl wird sofort markiert; History-DTOs werden im
  Server gecacht statt pro Snapshot neu geprüft/serialisiert.
- [ ] Aktionsleiste/Buttons in der Topbar behalten, aber gleiche Funktionen in
  Unterseiten entfernen (Audit: Dateiaktionen, Dialoge, Doppelungen; erste
  Doppelung „Neuer Branch“ ist entfernt).
- [ ] Echte Navigation mit Browser-History-API: Ansicht/Repo in der URL,
  Maus-Zurück/Vorwärts und Browser-Zurück funktionieren, ohne Zustand zu
  verlieren (größerer Umbau, eigener Arbeitsblock).

## Offene Punkte vor Abschluss von L0

- Legacy-Ansichten von `app.ts` auf React-Komponenten umstellen und die
  doppelten Aktionsknöpfe (Shell + alte Panels) entfernen.
- `anchor`-Rollen und Fokusführung der Dialoge in React übernehmen.
- `profile`/`user`/`prefix` in den Einstellungen gemäß L0e bereinigen.

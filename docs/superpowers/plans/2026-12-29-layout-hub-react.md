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
- [ ] **L0f** Alte imperative Ansichten und `dom.ts`-Reste entfernen; Browser-
  Smoke auf 1440/1100/760px.

### L1 · Stash-Verwaltung

- [ ] Eigene Stashes-Ansicht: anlegen (Nachricht, untracked), Diff-Vorschau
  pro Datei, anwenden, pop, verwerfen. Backend um `stash_show` erweitern.

### L2 · Commit-Graph

- [ ] Graph im Verlauf mit Zweigen, Merge-Linien, Auswahl und Details.

### L3 · Vergleich zweier Commits

- [ ] Zwei Commits markieren, Dateiliste und Diff-Vergleich in eigenem Tab.

### L4 · Hunk-/Zeilen-Staging

- [ ] Hunk- und Zeilenaktionen im Diff-Arbeitsplatz mit Fokusmodus.

### L5 · Merge-Konflikt-Zauberstab

- [ ] Vorschau lösbarer Teile (eine Seite = Basis, beide gleich,
  nicht überlappende Änderungen); nur sichere Auflösungen anwenden, nie
  automatisch committen; Binär-/Symlink-/Löschfälle manuell.

### L6 · Interaktiver Rebase

- [ ] Commit-Liste mit pick/reword/squash/drop, Vorschau, Konfliktfluss.

### L7 · Worktrees

- [ ] Worktree-Liste in Branches: öffnen, anlegen, entfernen.

## Offene Punkte vor Abschluss von L0

- Legacy-Ansichten von `app.ts` auf React-Komponenten umstellen und die
  doppelten Aktionsknöpfe (Shell + alte Panels) entfernen.
- `anchor`-Rollen und Fokusführung der Dialoge in React übernehmen.
- `profile`/`user`/`prefix` in den Einstellungen gemäß L0e bereinigen.

# Scheibe 14 — Repo-Dialog in der PWA (Pfadauswahl) — Plan

Datum: 2026-12-27. Basis: `main` bei `b8346db` (v0.4.0). Auftrag (Marc):
„in der Web Oberfläche ein repo auswählen, per Dialog und Pfadauswahl“.

## Entwurf

- **Server:** `GET /api/browse[?path=<dir>]` listet ein Verzeichnis: `path`,
  `parent` (nur wenn noch in den Wurzeln), `repo` (`.git` vorhanden), `roots`
  und `entries` (nur Unterordner, ohne Punkt-Namen, sortiert; je `name`, `path`,
  `repo`).
- **Suchwurzeln (`--browse-root`, wiederholbar; Default: Home-Verzeichnis):**
  Der Dialog darf nur innerhalb dieser Wurzeln blättern; Kanonisierung löst
  `..`/Symlinks auf. Fehlende/Nicht-Ordner-Einträge fallen beim Start raus.
  Ohne irgendeine Wurzel (z. B. kein HOME) → 400 `no browse roots configured`.
- **Öffnen:** `POST /api/open` akzeptiert weiter Allowlist-Einträge **und**
  zusätzlich jeden Repo-Root innerhalb der Suchwurzeln. `..`-Ausbruch und
  Unterverzeichnisse bleiben abgelehnt (Root-Prüfung wie bisher, Meldung
  unverändert `not a configured repository` außerhalb von Allowlist ∪ Wurzeln).
  Ohne `--browse-root`-Aufruf in Tests (keine Wurzeln) ist alles wie vorher.
- **Sicherheit:** `/api/browse` liegt hinter dem Token-Schutz und der
  Host-Prüfung (alle `/api/*` außer `/api/health`); der Dialog ersetzt keine
  Rechte — dieselbe Vertrauensgrenze wie TUI. Listing blockiert nicht hinter
  langen Aktionen (Wurzeln werden vor dem Lesen aus dem Lock kopiert).
- **PWA:** Knopf „Repo wählen…“ in der Kopfzeile öffnet einen modalen Dialog
  (`role=dialog`, `aria-modal`): Pfad-Eingabe (Enter springt), „↑ Übergeordnet“,
  Wurzel-Chips, Ordnerliste mit „Repo“-Badge, Fehlerbanner im Dialog, Fußzeile
  mit „Öffnen“ (nur bei Repo) / „Abbrechen“; Esc und Klick auf den Hintergrund
  schließen. Ein per Dialog geöffnetes Repo erscheint als eigene Option im
  Repo-Select (auch ohne Allowlist-Eintrag); Reload behält es über die offene
  Session.
- **Nicht in dieser Scheibe:** Repos dauerhaft in die Config schreiben,
  Datei-Browser (nur Ordner), Mehrfach-Auswahl, Favoriten.

## Tasks

- [x] **Task 1 — browse.rs + DTOs.** `BrowseRoots` (`new`, `roots`, `is_empty`,
  `contains`, `listing`) mit Unit-Tests (Sortierung, versteckte Ordner,
  Repo-Markierung, Wurzelgrenze, `..`, fehlende Pfade, `~`-Expansion, leere
  Wurzeln); DTOs `BrowseDto`/`BrowseEntryDto` in `api.rs`.
- [x] **Task 2 — Routen & Session.** `GET /api/browse` (Query `path`),
  `SessionManager::with_roots/roots`, `open()` erlaubt Wurzeln;
  `--browse-root` in `main.rs` (Default Home, Startzeile nennt `browse: …`).
- [x] **Task 3 — HTTP-Tests.** Listing/Navigation, 400 außerhalb/fehlend,
  Öffnen ohne Allowlist, Unterordner abgelehnt, außerhalb abgelehnt,
  `/api/browse` ohne Token 401.
- [x] **Task 4 — PWA-Dialog.** `api.ts` (`browse`, DTO-Typen), Dialog in
  `main.ts` (Zustand, Esc, Overlay, Option im Select, Leertext), CSS.
- [x] **Task 5 — Doku & Gate.** README (Route-Tabelle, PWA-Abschnitt,
  `--browse-root`), dieser Plan; fmt/clippy/tests/`npm run build`; Browser-Smoke.
- [ ] **Task 6 — PR, Review, Fixes.** Read-only Review, Befunde, CI grün;
  Merge/Release nach Marc.

## Review-Fokus

1. Pfadausbruch: nur Wurzeln (`starts_with` komponentenweise auf kanonischen
   Pfaden), keine Symlink-Flucht aus der Wurzel, kein `..`, Datei statt Ordner
   abgelehnt; `~` nur als Eingabe, nie als Antwortpfad.
2. Öffnen: Root-Prüfung bleibt (Unterordner öffnet nicht den Eltern-Repo);
   Allowlist-Verhalten ohne Wurzeln unverändert; Meldungen stabil.
3. Schutz: `/api/browse` und alle `/api/*` hinter Token + Host-Prüfung;
   keine neuen Daten auf dem statischen Shell.
4. PWA: Dialog per Tastatur (Enter/Esc), kein `innerHTML`, Token-Header wird
   über `api.browse` mitgeschickt, Fokus/Caret-Verhalten stabil.
5. Qualität: keine Duplikate (Pfad-Expansion aus `repos.rs`), Tests an den
   Regeln, kleine Module.

## Umsetzungsnotizen

- `repos::expand` ist jetzt `pub(crate)` und wird vom Dialog mitgenutzt.
- `browse::listing` liefert kanonische Pfade; `parent` wird an der Wurzelgrenze
  `null` (kein Rauswandern per „Übergeordnet“).
- Browser-Smoke (Debug-Server, `--browse-root` auf Scratch-Baum):
  „Repo wählen…“ → Liste `other`, `work`; `work` → `demo` mit Badge „Repo“;
  Pfad `/etc` → Fehlerbanner im Dialog; Pfad-Sprung zurück; „Öffnen“ → Session
  `demo · main · rev 0`, Select zeigt `demo (main) · offen`; Reload behält das
  Repo (Session offen); Esc schließt den Dialog.

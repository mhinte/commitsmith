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
- [x] **Task 6 — PR, Review, Fixes.** Read-only Review, Befunde, CI grün;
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

## Review-Fixes (Verdikt: changes requested, minor; 0 kritische, 2 wichtige Befunde)

- **Symlink-Einträge im Listing:** Ein Symlink innerhalb der Wurzel, der
  außerhalb zeigt, erschien mit „Repo“-Badge und war dann nicht öffenbar.
  `listing` filtert jetzt über `self.contains(&entry.path())` (kanonisiert vor
  dem Vergleich) und überspringt Nicht-UTF-8-Namen; Unit-Test (Unix) für
  äußeren Link (nicht gelistet, nicht blätterbar) und inneren Link (nutzbar).
- **Dialog-Fokus/Accessible Name:** `aria-labelledby="picker-title"` (h2 mit
  `id`), der Dialog setzt den Fokus beim Öffnen und nach jeder Navigation auf
  das Pfadfeld (`data-focus="picker-path"`), die Seite dahinter ist während
  des Dialogs `inert` (keine Tab-Stops, keine Klicks im Hintergrund).
- **Nits umgesetzt:** Doppelte Select-Option vermieden (Server-`open`-Flag ist
  kanonisch; Dialog-Repo erscheint nur, wenn kein Allowlist-Eintrag offen ist);
  eine fehlgeschlagene Pfadeingabe bleibt im Feld stehen (Picker speichert
  `input`); überlappende Listings sind per Sequenznummer abgesichert; „lade …“
  erscheint auch bei vorhandener Liste; kaputte Query (`?path=a&path=b`) ist
  jetzt 400-JSON `bad query: …`; `home_roots()` nutzt `repos::home()` (public
  statt Duplikat); `BrowseRoots::new` expandiert nur UTF-8-Eingaben; TOCTOU-
  Kommentar in `SessionManager::open`.
- **Tests ergänzt:** Symlink-Fälle, Punkt-Ordner per Pfad erreichbar,
  Wurzel-Dedupe mit Schlussschrägstrich, HTTP-`..`-Ausbruch, `bad query`,
  Default-Wurzel = Home-Verzeichnis (main), Symlink im HTTP-Test (Unix gated).
- **Bewusst nicht geändert:** Listing-Größenlimit/Sortierkosten (hinter Token,
  Nit) und das `\?\`-Pfadformat auf Windows (bestehendes Verhalten).

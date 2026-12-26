# Slice 8 — Die Findings zu v0.1.0, plus der Git-Alias

**Datum:** 26.12.2026
**Status:** Plan

**Goal:** Die TUI-Punkte aus Marcs Durchgang mit `v0.1.0` beheben und `git smith`
zurückbringen: `commitsmith alias [Name]` legt den globalen Git-Alias an (ohne
PATH-Eingriff, ohne Adminrechte), `--remove` nimmt ihn wieder weg.

## Findings (Marc, wörtlich) — und was daraus wird

1. **reuse friert ein, außerhalb eines Git-Repos** — `Enter` auf `reuse` mit leerer
   Historie tut gar nichts (kein Overlay, keine Meldung); `↑`/`↓` sind auf der
   Reuse-Zeile und auf `checks` toter Weg, man bleibt dort „hängen".
   → Meldung `no earlier commits to reuse` in der Fußzeile; `↑`/`↓` bewegen auch
   von `reuse` und `checks` aus den Fokus weiter.
2. **Hilfetexte zu weit eingerückt, außer `reuse`** — die Feld-Hints begannen mit
   zwei Leerzeichen nach dem Marker, die Reuse-Zeile nicht.
   → Hints starten wie der Wert direkt hinter dem Marker (eine Spalte für alle).
3. **type soll mit dem ersten Item vorbelegt sein** — nach `reuse` eines Commits
   ohne Typ (Merge, „plain") war `type` leer; außerdem fehlte der Rückfall, wenn
   ein Branch-Typ nicht in der Profilliste steht.
   → `type` fällt immer auf das erste Item des Profils zurück, sobald es leer wäre.
4. **`↑` im type-Feld springt ins Hauptmenü** — `↑` am ersten Feld landete in der
   Sidebar.
   → Am ersten Feld tut `↑` nichts; die Sidebar bleibt `Esc` vorbehalten.
5. **Footer entweder `Co-authored-by:` oder Ticketreferenz, wie in V1** — bisher
   stand beides gleichzeitig im Footer.
   → Ist der Co-Autor an (und gibt es einen Namen), steht nur
   `Co-authored-by: <Name>` im Footer; sonst die Ticketreferenz `Refs TICKET-12`.
   Das ist die „wahlweise"-Entscheidung aus `co_author` in der Config.
6. **Version fehlt** — die Sidebar zeigt nur `commitsmith`, nirgends die Version.
   → Footer links `⎇ <branch> · v<version>` (bzw. `no git repository · v…`).
7. **„terminal too small" ist unpraktikabel** — 60×20 ist zu streng.
   → Unter 56 Spalten wird die Sidebar ausgeblendet, unter 20 Zeilen fallen
   Preview/Checks (bzw. Details/Release, Diff-Split) weg, das Formular bleibt
   nutzbar; erst unter 36×10 kommt `terminal too small (36x10 needed)`.
   (Lazygit macht es ähnlich: es quetscht die Panels auf 1–3 Zeilen und zeigt
   erst unter einer harten Grenze eine Meldung.)
8. **Tab/Shift+Tab wechselt trotz `Enter` in eine Sektion durch alle Panes; Diff
   bleibt bei Dateiwechsel stehen** — `Tab` lief über die Sidebar mit, und ein
   offener Diff wurde beim Wechsel der Auswahl nicht neu geladen.
   → `Tab`/`Shift+Tab` bleiben innerhalb der Sektion (kein Sidebar-Stop mehr);
   wechselt die Dateiauswahl bei offenem Diff, wird der Diff für die neue Datei
   geladen, ohne den Fokus zu klauen.
9. **Space soll stage und unstage** — bisher stage-only, dazu ein separater
   `r`-Key fürs Unstage.
   → `Space` schaltet um: etwas im Worktree → stage, sonst gestaged → unstage.
   `r` ist **nicht** mehr gebunden — Marc will keine doppelten Belegungen.
10. **Gestagte Dateien farblich kennzeichnen** — bisher wirkte es nur wie ein
    verschobener Modified-Anzeiger.
    → Gestagte Dateien (nur Index) grün, teilweise gestagte gelb, ungestagte
    normal; die Zustandsbuchstaben bleiben wie sie sind.
11. **Scrollen soll sichtbar sein** — nirgends ein Hinweis auf Scrollbarkeit.
    → Schmale Scrollbar am rechten Rand jedes scrollbaren Panes (Liste, Details,
    Release, Diff, Overlay), nur wenn der Inhalt nicht passt.
12. **Neuer Branch mit Conventional-Branch-Hilfe** (conventionalbranch.org) —
    `n` fragt nur einen nackten Namen ab.
    → Popup mit Typ-Auswahl (`feat/`, `fix/`, `hotfix/`, `release/`, `chore/`,
    `docs/`; Tab/Shift+Tab wechselt) und Beschreibungszeile; Enter bildet
    `<typ>/<slug>` mit `BranchSlug::from_text` (Leerzeichen → Bindestriche,
    Kleinschreibung, ≤ 50 Zeichen). Trunk-Namen ohne Präfix bleiben möglich,
    indem man die Beschreibung leer lässt und den ganzen Namen in die Zeile
    tippt? Nein: eigener Schalter „ohne Präfix" ist nicht Teil dieses Schritts —
    ein nackter Name geht weiterhin über `git checkout -b`.
13. **Git-Alias wie in V1** — `git smith` statt PATH-Gebastel.
    → `commitsmith alias [Name]` (Default `smith`): `git config --global
    alias.<name> '!"<Pfad mit Schrägstrichen>"'` auf das laufende Binary;
    `commitsmith alias --remove [Name]` nimmt es heraus; Ausgabe nennt
    `git <name> → <Pfad>`.

## Global Constraints

- Gate: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --quiet` (Windows-Tests laufen in der CI mit).
- Domain bleibt pur (keine Terminal-Crates im Kern), Farben nur über `ui/theme.rs`.
- Kein Layout/Provider-Änderung, keine erfundenen Pfade/IDs.
- Die bestehenden TUI-Tests, die das alte Verhalten pinnen (Tab-Wrap in die
  Sidebar, leerer type nach reuse, space-only-stage), werden mitgezogen.

## Tasks

- [x] **Task 1 — Git-Alias.** `infrastructure::git::{set_alias, remove_alias, shell_command}`
  (Test über `GIT_CONFIG_GLOBAL`), `cli::alias` + `Command::Alias { name, remove }`
  in `main.rs`, Binärtests (Anlegen/Entfernen/Default-Name/unbekanntes Repo),
  README-Abschnitt.
- [x] **Task 2 — Composer-Fokus und -Felder.** reuse-Meldung bei leerer Historie;
  `↑`/`↓` auf `reuse`/`checks`; `↑` am ersten Feld inert; Hints ohne Extra-Einrückung;
  `type`-Rückfall auf das erste Profil-Item (seed_type, reuse); Footer wahlweise
  Co-Autor oder Ticket (`prefill::footer_lines` + App).
- [x] **Task 3 — Sektionen und Dateien.** `Tab` bleibt in der Sektion; Diff lädt
  bei Auswahlwechsel neu, ohne Fokus zu klauen; `Space` toggelt stage/unstage;
  Zeilenfarbe nach Stage-Zustand; Scrollbar in allen scrollbaren Panes.
- [x] **Task 4 — Kleine Terminals und Version.** Layout-Degradation (Sidebar
  unter 56 Spalten aus, untere Panes unter 20 Zeilen aus, Minimum 36×10), Version
  im Footer (`env!("CARGO_PKG_VERSION")`), UI-Tests.
- [x] **Task 5 — Neuer Branch.** Typ-Auswahl im Popup, Slug über
  `BranchSlug::from_text`, `NewBranch` um `kind` erweitert, Tests (Typ wechseln,
  Name gebildet, Cursor).
- [ ] **Task 6 — Reviewer-Runde** (read-only Subagent), Fixes, Gate, PR.

## Umsetzung (26.12.)

- Task 1 in `bcd606c`, Task 2–5 in `41c840f`. Alias: `git::set_alias_in` /
  `remove_alias_in` (Test über `GIT_CONFIG_GLOBAL`, `--unset` mit Exit 5 =
  "war nicht gesetzt"), `cli::alias` prüft den Namen (`^[a-z0-9][a-z0-9-]*$`).
- reuse: Meldung je nach Fall (`no git repository to reuse commits from` /
  `no earlier commits to reuse`); `↑`/`↓` auf `reuse`/`checks` gehen durch die
  Stops; `↑` am ersten Feld ist inert; `Tab` bleibt in der Sektion (Sidebar nur
  `Esc`, von Sidebar `Tab` zur ersten, `Shift+Tab` zur letzten Station).
- `type` fällt in `seed_type` auf das erste Profil-Item zurück, auch nach `reuse`
  (ein `reuse` eines Commits mit fremdem Typ → erstes Item); übrige Reuse-Felder
  unverändert.
- Footer: `prefill::footer_lines` gibt **entweder** `Co-authored-by: <Name>`
  (wenn `co_author` an und Name da) **oder** die Ticketreferenz zurück; `co_author
  = false` ist damit der Schalter für die Ticketreferenz.
- Version: Footer links `⎇ <branch> · v<version>` bzw. `no git repository · v…`.
- Kleine Terminals: `< 56` Spalten Sidebar aus; `Compose < 20` Zeilen nur Formular;
  `History < 40` breit oder `< 12` hoch nur Log; `Branches < 44` breit nur
  Branch-Liste, Diff-Split nur ab 12 Zeilen; Minimum `36x10`, Meldung wrappt.
- Dateien: `Space` toggelt (unstaged → `Stage`, sonst „Unstage"); `r` ist
  ungebunden (Marc: keine doppelten Belegungen); gestagte Zeilen grün,
  teilweise gestagte gelb; offener Diff lädt bei
  Auswahlwechsel nach, `set_diff` lässt den Fokus in der Liste.
- Scrollbar (`Scrollbar`, VerticalRight, `█`/`│`) an jeder Liste, Details,
  Release, Diff und im Overlay, nur wenn `total > visible`.
- Neuer Branch: `NewBranch { kind, text, cursor }` mit `BranchKind::ALL`
  (`feat/ fix/ hotfix/ release/ chore/ docs/`), `Tab`/`Shift+Tab` wechselt,
  `Enter` bildet `<typ>/<slug>` über `BranchSlug::from_text`; ein getippter
  Name mit `/` wird unverändert genommen; leere Beschreibung → Meldung im Footer.

## Review Focus

1. Tab-Grammatik: Sidebar nur per `Esc`, nie per `Tab`; von Sidebar hinein in die
   erste Station.
2. reuse: Meldung statt Stille, kein Fokus-Verlust; `↑`/`↓` bewegen überall.
3. Footer: nur Co-Autor ODER nur Ticket; `co_author = false` → Ticket.
4. Kleine Terminals: kein Panic bei 36×10, 40×10, 55×12; 80×24 unverändert.
5. Branch-Popup: ungültige Eingabe erzeugt keinen Branch; Slug-Grenzen.
6. Alias: Pfad mit Leerzeichen und Backslashes (Windows) korrekt gequotet;
   `--remove` ist idempotent.

## Out of scope

- Keine Release-Nummer; `v0.1.0` bleibt der aktuelle Tag, Marc entscheidet über
  `v0.2.0`.
- Kein Installer, kein Setup-Wizard in diesem Schritt (der Alias-Befehl genügt).
- Keine v1-Parität bei Hooks oder Update-Prüfung.

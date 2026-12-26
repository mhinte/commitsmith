# commitsmith V2 — Design

Datum: 2026-12-26
Status: Entwurf, wartet auf Freigabe durch Marc
Grundlage: V1 = `/opt/data/repos/commitsmith` @ `v0.37.0` (MVP, bleibt unangetastet)

## Absicht und Warum

V1 (0.37.0) ist ein funktionierender, täglich benutzter Commit-Composer als Terminal-UI.
Was V1 gelernt hat: Die **Interaktion** ist der Schwachpunkt. Die Tasten sind nicht
durchdacht, weil die Modifier-Ebene (`Ctrl+…`, `Alt+1-3`) im Terminal der IDE
fremdbestimmt ist — je nach Terminal und IDE belegt, durchgereicht oder geschluckt.
Dazu kommt ein zweites Layout (Miniatur-Ansicht unter 24 Zeilen / 62 Spalten), das
gepflegt werden muss und sich von der Hauptansicht entfernt.

V2 ist eine **Neuentwicklung**: neues Repo, neue Oberfläche, neues Bedienmodell.
Mitgenommen wird, was Wissen ist (die Domain-Regeln und ihre Tests), nicht die
Oberfläche. Ziel ist ein Werkzeug, das man Kollegen in einem Satz erklären kann, damit
mehr Menschen Conventional Commits benutzen.

## Ziele

- **Ein Bedienmodell überall:** Fokus-Modell („Tab wechselt, Enter drückt, tippen tippt,
  Esc zurück") — kein Modus, keine Modifier-Tasten.
- **Tabs links:** Bereiche in einer Sidebar statt oben; dadurch volle Höhe für den Inhalt.
- **Ein Layout:** keine Miniatur-Version; dieselbe Oberfläche bei jeder Größe.
- **V1-Know-how erhalten:** Domain-Regeln + Tests aus V1 übernommen, nicht neu erfunden.
- **Iterativ:** Kern zuerst, Ränder danach; jede Scheibe ist lauffähig.

## Nicht-Ziele / Anti-Ziele

- Kein Weiterbau von V1: V1 bleibt bei 0.37.x eingefroren (nur noch Blocker-Fixes).
- Keine neuen Funktionen über den V1-Kern hinaus in V2.0 (kein Monorepo, kein
  Hunk-Staging, keine Maus, keine Palette).
- Anti-Ziel: ein zweites Layout; Keymap-Profile; Chords, die nur in manchen Terminals
  ankommen; stille Fallbacks, die je nach IDE anders sind.
- Kein Rewrite der Domain-Logik um der Umbenennung willen.

## Entscheidene Wege (mit Trade-offs)

### Bedienmodell: Fokus (A), mit Einzelbuchstaben in Listen (B)

- **A — Fokus-Modell (gewählt):** Alles ist fokussierbar (Sidebar, Felder, Prüf-Pane,
  Listen). `Tab`/`Shift+Tab` bewegt den Fokus, `Enter` aktiviert, Buchstaben sind Text
  nur im Feld. Erklärung: „Tab wechselt, Enter drückt, tippen tippt, Esc zurück."
- **B — LazyGit-Modell:** Einzelbuchstaben sind überall Befehle, Textfelder öffnen als
  Prompt. Schnell, aber zwei Modi; Marc findet B gut, hält A aber für das sinnvollere Modell.
- **C — getestete Chords behalten:** funktioniert nur im eigenen Terminal; nicht
  erklärbar, nicht übertragbar. Verworfen.

**Entscheidung:** A als Grammatik, B als Vokabular *in nicht-Text-Bereichen*: Wo kein
Textfeld fokussiert ist, sind Einzelbuchstaben Befehle wie in V1 (`v` Diff, `r` aus dem
Index, `space` stagen, `E` reworden, `e` exportieren, `b` Basis). Genau das macht V1 auf
den Listen schon; V2 macht daraus eine Regel: **Textfeld = tippen, sonst Einzelbuchstabe.**

### Layout: Sidebar links, ein Layout

`compose` / `branches` / `history` stehen links in einer 12–14 Spalten breiten Sidebar,
rechts ist der Bereich mit voller Höhe. Die Einträge heißen kurz und prägnant wie in
modernen Web-Apps, für den Anfang die V1-Namen: `commit`, `branches`, `history` (aus
„Historie & Release" wird `history`, weil die Sidebar schmal ist). Die Miniatur-Ansicht
entfällt; es gibt genau eine
Oberfläche. Unter einer Mindestgröße (Vorschlag: 60 Spalten × 20 Zeilen) zeigt das
Programm eine Zeile „terminal too small"; darunter wird nichts anderes gezeichnet.

```
┌──────────────┬────────────────────────────────────────────────────────┐
│ commitsmith  │  compose                                                │
│              │  type      [ feat ]                                     │
│ ▸ commit     │  scope     api                                          │
│   branches   │  subject   speed up the diff walk                       │
│   history    │  body      walk once instead of twice                   │
│              │  footer    Refs TICKET-12                               │
│              │  breaking  Hooks now receive the raw list               │
│              ├───────────────────────────┬────────────────────────────┤
│              │  preview                  │  checks · 0 errors         │
│  ? help      │  feat(api)!: speed up …   │  ✓ ready                   │
│              │                           │  Enter: commit             │
└──────────────┴───────────────────────────┴────────────────────────────┘
```

### Repo: neues Repo (A)

- **A — neues Repo (gewählt):** V1 bleibt als `v0.37.x` unangetastet; das neue Repo
  startet mit einem Cargo-Projekt, dessen erster Commit `src/domain` + Tests übernimmt.
  Kein Altcode schleicht sich zurück, CI und Releases bleiben einfach. Preis: Issues und
  Releases getrennt; der Name wandert am Ende (Repo umbenennen oder 2.0.0 veröffentlichen).
  Working Title: `mhinte/commitsmith-v2`; wenn V2 steht, wird es in `commitsmith`
  umbenannt und das alte Repo archiviert oder gelöscht.
- **B — `v2`-Branch im selben Repo:** Historie bleibt an einem Ort, aber `main` und `v2`
  laufen wochenlang auseinander und die CI muss beide bedienen. Verworfen.

### Umfang: iterativ, Kern zuerst

Gewählt: V2.0 = Kern (Schreiben + Prüfung, Branches/Staging/Diff, Historie/Release-Text).
Ränder (Hooks-Installation, Updater, Installer, Reword, Stash/Discard, Amend,
Palette) kommen in späteren Scheiben. So entsteht früh ein benutzbares V2.

### Stack (Vorschlag des Builders, von Marc nicht widersprochen)

- **Rust + ratatui + crossterm**, wie V1; `ratatui::init()`/`restore()` wie V1 (Alternate
  Screen, Raw Mode, Panic-Hook; keine Maus-Capture).
- **Nur die git-CLI** als Backend. `gix` fällt weg (V1 hatte zwei Backends, zusammen
  192 Crates im Abhängigkeitsbaum). Die git-Aufrufe und Parser aus V1
  (`infrastructure/git_cli.rs`, `infrastructure/process.rs`) sind Vorlage und werden auf
  die neuen Ports zugeschnitten, inklusive der bekannten Fallen (`status --porcelain=v1
  -z`, Rename-Origin, `for-each-ref` mit `%(upstream:track)`).
- **Plattformen wie V1:** CI baut `linux-gnu`, `linux-musl` und `windows-msvc`; kein
  macOS/ARM (niemand kann es testen). Konfigurationspfade: XDG auf Linux, `%APPDATA%` auf
  Windows; `.commitsmith.toml` im Repo gilt überall.
- **Konfiguration:** dieselben Dateien wie V1 (`$XDG_CONFIG_HOME/commitsmith/config.toml`,
  `.commitsmith.toml`), Kernschlüssel kompatibel: `scopes`, `emoji`, `max_subject`,
  `recommended_subject`, `ticket_prefix`, `reference`, `branch_template`, `co_author`,
  `author`, `user`. Profil-/Typ-Listen bleiben lesbar; ein Umschalter ist nicht V2.0.

## Bedienmodell im Detail

**Fokus.** Genau ein Element hat den Fokus; sichtbar am hellen Rahmen (V1-Regel).
`Tab` geht zum nächsten fokussierbaren Element, `Shift+Tab` zurück; die Reihenfolge ist
die Lesereihenfolge: Sidebar → Felder (type, scope, subject, body, footer, breaking) →
`reuse` → Prüf-Pane → Sidebar. `preview` ist reine Anzeige und nicht fokussierbar.

**Enter.** Aktiviert das fokussierte Element:
- Sidebar: springt in den gewählten Bereich (Fokus auf das erste Feld).
- Einzeilige Felder: zum nächsten Feld (Formularfluss).
- `type` und `scope` (wenn `scopes` konfiguriert sind): **`Enter` öffnet den Picker**
  (Liste mit Pfeilen, `Enter` wählt, `Esc` schließt); danach geht der Fokus weiter.
  Ziffern 1–9 springen im Picker wie in V1.
- **`reuse`** (fokussierbarer Eintrag im Commit-Bereich): **`Enter` öffnet die Liste der
  letzten Commits** (Tiefe `history_depth`). Die Auswahl füllt die ganze Form wie in V1:
  Typ, Scope, Betreff, Body; was der alte Commit nicht hatte, wird geleert, Breaking wird
  geleert, der Footer neu aus dem Branch geseedet. Das ist der Ersatz für V1s
  Palette-Eintrag „reuse a recent commit".
- Vorschlagslisten für `subject` (V1: `Ctrl+R`) gibt es in V2.0 nicht; siehe „Später".
- `body`/`breaking` (mehrzeilig): Zeilenumbruch.
- Prüf-Pane: **commit** (der Absende-Knopf; dort steht `Enter: commit`).
- Listen: Hauptaktion des Eintrags (z. B. Diff öffnen, Branch auschecken).

**Esc.** Geht eine Ebene zurück: offene Bestätigung abbrechen → Overlay schließen
(Hilfe, Picker) → Textfeld verlassen → Fokus auf die Sidebar → aus der Sidebar: beenden.
Ein `Esc` beendet nie das Programm, während ein Overlay offen ist oder eine Bestätigung
wartet.

**Sidebar.** `↑`/`↓` wechseln den Bereich sofort (wie V1-Tabs, nur ohne Chord); `Enter`
springt in den Bereich hinein. Die Sidebar ist der erste und der letzte Fokusstop.

**Buchstaben.** Außerhalb von Textfeldern sind Einzelbuchstaben Befehle des gerade
fokussierten Bereichs, exakt nach der einen Tastentabelle. Wo der Anfangsbuchstabe des
englischen Befehls frei ist, gilt er (`v` view diff, `r` unstagen/reset, `x` discard,
`z` stash, `Z` stash pop, `b` basis, `f` fetch, `M` merge, `E` reword, `e` export,
`d` delete); `space` stagt wie in V1. Ist der Anfangsbuchstabe belegt oder missverständlich,
gilt die nächstbeste Merkhilfe — festgehalten in derselben Tabelle. Der Footer
zeigt die wichtigsten Tasten für den aktuellen Fokus; `?` öffnet die vollständige Liste
(Hilfe ist außerdem der letzte Sidebar-Eintrag und damit von überall erreichbar).

**Keine Modifier.** Cores ohne `Ctrl`- oder `Alt`-Tasten. `Ctrl+C` ist Copy/SIGINT,
`Ctrl+D` ist EOF, `Ctrl+R` ist Replace — und `Ctrl+Space` funktioniert nur in manchen
Terminals. Nichts davon wird benutzt; es gibt nichts zu konfigurieren.

## Was aus V1 mitkommt

- **`src/domain`** (5.279 Zeilen, pur, kein Terminal): `commit`, `validate`, `repair`,
  `release`, `prefill`, `ticket`, `slug`, `text`, `scroll`, `log`, `history`, `branch`,
  `author`, `setup`, `hints`, `errors`, `update`, `mod`; dazu die zugehörigen Tests.
  `ports.rs` (Schnittstelle zur Infrastruktur) wird neu geschnitten.
- **git-Wissen:** `infrastructure/git_cli.rs` + `infrastructure/process.rs` als Vorlage
  für das einzige Backend (nur CLI, kein `gix`).
- **Produktwissen:** die Entscheidungen im `commitsmith`-Skill (Reparaturregeln, `repair`
  nur neutral, `status --porcelain=v1 -z`, Porcelain-Fallen, Release-Plan, Branch-Prefill)
  und die offenen Board-Tickets.
- **Tests:** Übernommen werden die Tests der portierten Module (Domain, git-Adapter).
  Die V1-Tests der Application-/UI-Schicht (sie pinnen Ctrl-Tasten, Tabs und die
  Miniatur-Ansicht) werden **nicht** übernommen — die neue Oberfläche bekommt eigene
  Tests, die Frames statt Koordinaten prüfen. V1s App-/CLI-Tests gelten als
  Verhaltensbeschreibung, nicht als Abnahmekriterium für V2.0.

## Umfang V2.0 — Scheiben

Jede Scheibe endet mit einem lauffähigen Binary und einem grünen Gate
(`cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`). Die Reihenfolge
ist entschieden (1 → 5); jede Scheibe beginnt bei den Domain-Regeln (Test zuerst, rot →
grün), dann Ports/Application, dann UI/CLI — TDD und DDD wie in V1.

1. **Skelett:** Cargo-Projekt, Konfiguration lesen (V1-Pfade), Repo öffnen, TUI
   mit Sidebar und drei leeren Bereichen, `Esc` beendet, `--version`.
2. **Composer:** sechs Felder, Typ-Picker (Enter), `reuse`-Eintrag, Validierung +
   Reparaturregeln aus `domain`, Live-Preview, Prüf-Pane mit `Enter: commit`, Commit über
   `git commit -m`; `--commit` wie in V1 (ohne Flag: Nachricht auf stdout). Scheitert
   `--commit`, geht git's Ausgabe mit einem kurzen Vortext an das aufrufende Terminal
   (z. B. `commitsmith: git commit failed — git says:`), danach wird die Nachricht erneut
   ausgegeben; Exit-Code ungleich 0.
3. **Branches:** Branch-Liste (`for-each-ref` inkl. ahead/behind), Checkout/Anlegen,
   Staging-Liste (`status --porcelain=v1 -z`, inkl. Rename-Origin), Diff-Pane (`v`),
   stagen/unstagen (`space`/`r`).
4. **Historie:** Log-Liste mit Typ-Marken, Detail-Pane, Release-Text mit Basis-Umschalter
   (`b`: Tag → Branch → letzte 20 → letzte 50; Default automatisch: das letzte erreichbare
   Versions-Tag, sonst der eigene Branch, sonst die letzten 20) und Versionsvorschlag;
   `e` exportiert die Sektion als `RELEASE-NOTES-<window>.md` (wie V1) — ohne Export käme
   der Text nicht aus dem Programm.
5. **CLI-Kern:** `commitsmith` (Composer), `--commit`, `check --file/--message/stdin
   [--fix]`. `prepare`, `branch-hint` und die Hook-Skripte kommen mit der
   Hook-Installation später; V1-Hooks sind nicht im Einsatz, Rückwärtskompatibilität wird
   nicht gebraucht.

**Später (nicht V2.0):** Hooks-Installation mit den vier Hook-Skripten (inkl. `prepare`
und `branch-hint`), Updater, Install-Skripte, `--install`, Reword (`E`), Stash/Discard
(`z`/`Z`/`x`), Amend, Palette, Maus, `init`-/Setup-Dialog, `config`-Befehl,
Branch-Fetch/Merge/Delete (`f`/`M`/…), History-Filter (`/`), Subjekt-Vorschläge.

## Offene Punkte für die Bauenden

- Sichtbarkeit des Repos (öffentlich wie V1).
- Ob die Sidebar live Zustand zeigt (z. B. `2 staged`, Branch-Name) und wie viel.
- Feinheiten der Buchstabenbelegung, wo der Anfangsbuchstabe belegt ist.

## Erfolg

- Marc arbeitet die täglichen Commits mit V2 statt V1.
- Eine Kollegin lernt die Bedienung aus Footer und Hilfe, ohne Spickzettel.
- Der Kern verhält sich wie V1: Commits, Staging, Checkout, Prüfung und Release-Text
  bestehen die portierten Tests.

## Nach dem Builder-Check entschieden (26.12.)

Ein frischer Reviewer las den Entwurf gegen V1 @ v0.37.0 und stellte sechs Fragen; die
Antworten stehen oben im Text, hier die Kurzform:

1. **Picker:** `type`/`scope` öffnen mit `Enter` einen Picker; `subject`-Vorschläge sind
   nicht V2.0 (später).
2. **Tests:** nur Tests der portierten Module sind Abnahme; V1-UI-/App-Tests werden nicht
   portiert (sie pinnen die alte Bedienung).
3. **Branch-Fetch/Merge/Delete, History-Filter:** nicht V2.0, ausdrücklich unter „Später".
4. **Plattformen:** wie V1 — linux-gnu, linux-musl, windows-msvc; kein macOS.
5. **CLI:** `check --file/--message/stdin [--fix]` ist V2.0-Kern; `prepare`, `branch-hint`
   und die Hook-Skripte kommen mit der Hook-Installation später (V1-Hooks sind nicht im
   Einsatz).
6. **Release-Text:** `e` exportiert in V2.0 (Scheibe 4), sonst hätte der Text keinen Weg
   aus dem Programm.

## Entscheidungen von Marc (26.12.)

- **Reuse statt Subjekt-Vorschläge:** Frühere Commits wiederverwenden ist V2.0-Kern
  (`reuse`-Eintrag, `Enter` öffnet die Liste, Auswahl füllt die Form wie in V1).
- **Keine Rückwärtskompatibilität:** V1-Hooks sind nicht im Einsatz; `prepare`,
  `branch-hint` und die Hook-Skripte kommen später.
- **Name:** `commitsmith-v2` als Working Title; später Umbenennung in `commitsmith`,
  altes Repo archivieren oder löschen.
- **Buchstaben:** Anfangsbuchstabe des englischen Befehls (`e` export, `v` view, …).
- **`--commit`-Fehler:** git-Ausgabe mit Vortext an das aufrufende Terminal, Nachricht
  erneut ausgeben, Exit-Code ≠ 0.
- **Slice-Reihenfolge:** beim Bauenden (hier: 1 → 5), TDD/DDD — jede Scheibe beginnt mit
  Domain-Tests.
- **Sidebar-Labels:** kurz und prägnant, für den Anfang die V1-Namen.
- **Abschluss im Composer (bestätigt 26.12.):** `Enter` im Prüf-Pane committet nur mit
  `--commit`/`-c`; ohne Flag geht die Nachricht auf stdout, der Prüf-Pane sagt
  `Enter: write` statt `Enter: commit`. Vor der Validierung läuft `domain::repair` über die
  gerenderte Nachricht (Punkt am Ende, Typ/Scope klein, Abstände), die Korrekturen
  stehen als `fixed: …` im Prüf-Pane.
- **Scrollen (26.12.):** eine Regel für alle Panes: `↑↓` eine Zeile, `PgUp`/`PgDn` zehn,
  `Home`/`End` an die Enden; das Fenster klemmt auf `0..=Zeilen − Panenhöhe` (kein leeres
  Überscrollen). Text-Panes (diff, details, release) scrollen ihren Offset, Listen bewegen
  die Auswahl und ziehen das Fenster nur nach, wenn sie hinausliefe.
- **Release-Basis (26.12.):** `Tag` und `Branch` sind beide Optionen, weil nicht überall
  mit Tags gearbeitet wird und Repos mehrere Werkzeuge enthalten. `Tag` zählt ab dem
  letzten Versionstag, der Vorfahr von `HEAD` ist; ein Präfix (`release_tag_prefix`,
  z. B. `tool-a-`) wählt eine Tag-Familie. `Branch` misst gegen `release_base_branch`
  (Default `main`/`master`/…) und nur, wenn die Basis wirklich hinter `HEAD` steht
  (Merge-Base ≠ HEAD, auch bei `origin/main` auf `main`); sonst bleibt es bei der
  nächsten Stufe. Tag- und Branch-Fenster lesen ihren ganzen Bereich — `history_depth`
  kürzt nur die `Recent`-Fenster. `!`/`BREAKING CHANGE:` stehen als Flag am Commit,
  damit Major-Bump und Breaking-Section stimmen. Ohne Tag und ohne Branch: letzte 20.
  Ein leerer Plan wird nie exportiert.

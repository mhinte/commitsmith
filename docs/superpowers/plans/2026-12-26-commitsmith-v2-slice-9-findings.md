# Slice 9 — Die Findings zu v0.2.0

**Datum:** 26.12.2026
**Status:** Plan
**Basis:** `main` `984ee1c` (v0.2.0). Der Server-Kern ist dafür auf Scheibe 10
gerückt (`docs/superpowers/plans/2026-12-26-commitsmith-v2-slice-10-server.md`,
Branch `feat/slice-9-server` → umbenannt).

**Goal:** Die TUI-Punkte aus Marcs Durchgang mit `v0.2.0` beheben: Kommando-
Modell (kein Checks-Fokus, klarer Commit-Key, Tab nur durch die Felder),
Branches (HEAD/Remote sichtbar, Ticket im neuen Branch, Scrollbar), Release-
Export ohne Mojibake und etwas mehr Farbe.

## Findings (Marc, wörtlich) → was daraus wird

### commit menu

1. **„scope hinweis ist irritierend … wenn ich enter drücke, lande ich im nächsten feld"**
   — der Hint im leeren scope-Feld sagte fest „Enter: pick", obwohl es ohne
   `scopes` in der Config keinen Picker gibt.
   → Hint wird neutral: `optional, the part it touches`. „Enter pick" steht nur
   noch in der Fußzeile, wenn `config.scopes` nicht leer ist.
2. **„mit tab und shift+tab wechsel innerhalb der panes compose und checks … warum
   sollte ich in das checks pane? da kann ich nichts ausführen"**
   → `Focus::Checks` fällt weg. Das checks-Pane ist reine Anzeige (Fehler, Fixes,
   Prompt), keine Station mehr. `Tab`/`Shift+Tab` laufen nur noch durch die
   Felder und `reuse`.
3. **„wie erstelle ich den commit … mit enter springe ich ja immer in das nächste feld"**
   → `Ctrl+C` erzeugt/committet, wie in V1 (dort hieß es `Ctrl+C create`), aus
   jedem Feld und von der Sidebar der Commit-Sektion aus; genau **ein** Key
   dafür. Die Fußzeile nennt ihn in jedem Feld (`Ctrl+C commit` bzw.
   `Ctrl+C write`), und der Prompt im checks-Pane heißt `Ctrl+C commit` /
   `Ctrl+C write`.
4. **„wenn ich in reuse bin und nach unten drücke, lande ich in checks. das fühlt
   sich nicht richtig an."**
   → Pfeile klemmen an den Enden der Stationen (↑ im ersten Feld bleibt, ↓ auf
   `reuse` bleibt); nur `Tab`/`Shift+Tab` laufen rund.

### branches menu

5. **„der aktuelle branch sollte gehightlighted werden … warum ein branch zweimal
   angezeigt wird"**
   → Die HEAD-Zeile bekommt eine eigene Farbe (grün, fett), auch wenn sie nicht
   selektiert ist; Remote-Zeilen werden blau und ohne Sync-Label gezeichnet,
   damit `main` und `origin/main` auseinanderzuhalten sind.
6. **„unterschied zwischen lokal und origin commits … das 'minus' am Ende des Namens"**
   → Das `–` (kein Upstream) verschwindet: ein Sync-Label gibt es nur noch, wenn
   wirklich ein Upstream existiert (`upstream.is_some()`), also `✓`, `↑n`, `↓n`.
7. **„neuen branch … ticket nummer eintragen, dabei verschwindet der type … und
   Daten mit Leerzeichen: Bindestriche funktionieren nicht mehr"**
   → Das Popup baut wieder einen konventionellen Namen und zwar
   `<type>[/<TICKET-n>]/<slug>`: drei Zeilen `type`, `ticket` (optional, wird
   über `TicketId::parse(input, ticket_prefix)` normalisiert), `name` (eine
   Beschreibung, immer über `BranchSlug::from_text`, also Leerzeichen → `-`).
   `Tab`/`Shift+Tab` wechseln das Eingabefeld (type → ticket → name → type); im
   type-Feld wechseln `←`/`→` den Typ. Der Sonderweg „Name mit `/` wird roh
   genommen" entfällt — er war die Ursache für beides (kein Slug, kein Typ).
8. **„scrollbar … am ende bin, ist die scrollbar noch etwas weiter oben"**
   → `ScrollbarState::new(max_offset + 1)` mit `viewport_content_length =
   visible`; ratatui rechnet `position / (content_length - 1 + viewport)`, mit
   `total` als Länge endete der Daumen vor dem Ende. Gilt für alle Panes.

### history menu

9. **„der export erzeugt ein komisches symbol hinter der version: `## 0.1.0 â€” 2026-12-26`"**
   → Der Trenner im gerenderten Release (`render_section`) ist ein ASCII-` - `
   statt Em-Dash `—`. Windows PowerShell 5 liest UTF-8 ohne BOM als ANSI, daher
   das Mojibake; Markdown mit ASCII-Trenner ist überall gleich lesbar.

### general

10. **„ich möchte nur mit enter in ein menü springen. tab und shift+tab sollen das
    nicht können"**
    → Auf der Sidebar tun `Tab`/`Shift+Tab` nichts mehr; `Enter` öffnet die
    Sektion (erste Station), wie bisher. Innerhalb der Sektion bleibt `Tab` der
    Weg durch die Felder/Panes.
11. **„etwas mehr farbe wäre schön"**
    → theme: `head()` (grün, fett), `remote()` (blau), `nav()` (cyan) für die
    nicht-aktiven Sidebar-Einträge; die Fußzeilen-Hinweise werden als Spans
    gezeichnet (Taste cyan, Beschriftung grau) statt einfarbig.

## Global Constraints

- Gate: fmt, clippy `-D warnings`, `cargo test --quiet` (CI Ubuntu + Windows).
- Farben nur über `ui/theme.rs`; Kern bleibt terminalfrei; Domain pur.
- Ein Key pro Aktion (Marc: keine doppelten Belegungen): `Ctrl+C` ist der
  einzige Commit-Key, `Space` der einzige stage/unstage-Key.
- Tests, die altes Verhalten pinnen (Checks-Station, Tab von der Sidebar,
  Slash-Branch-Namen, Em-Dash im Release), werden mitgezogen.

## Tasks

- [x] **Task 1 — Kommando-Modell.** `Focus::Checks` entfernen; `Ctrl+C` →
  `finish()` (Sektion Commit, ohne Overlay/NewBranch); Pfeile klemmen, Tab
  wrappt; Sidebar-Tab inert; `Field::hint(Scope)` neutral; `prompt()` „Ctrl+C
  commit/write"; `key_hints` in jedem Feld mit Ctrl+C, ohne Checks; Tests
  (`walk_to` beginnt mit Enter).
- [x] **Task 2 — Branches.** `theme::{head, remote, nav}`; `StagedState`-analog
  `BranchState { Head, Remote, Local }` + `App::branch_states()`; `branch_rows`
  nur mit Sync-Label, wenn `upstream.is_some()`; `draw_list` nutzt die Styles
  für die Branches.
- [x] **Task 3 — New-Branch-Popup mit Ticket.** `NewBranch { kind, focus,
  ticket, ticket_cursor, text, cursor }`, `focused_name(ticket_prefix) ->
  Result<String, String>`; Tab/Shift+Tab über die drei Felder, ←/→ Typ im
  type-Feld; Popup 5 Zeilen mit Vorschau-Prefix; Tests (Name mit Ticket, ohne
  Ticket, Slug mit Leerzeichen, ungültiges Ticket hält das Popup offen).
- [x] **Task 4 — Scrollbar + Release-Export.** `scrollbar()` mit
  `max_offset + 1`; `render_section` ASCII-Trenner + Test; Test: Scrollbar-
  Daumen sitzt am unteren Ende, wenn `offset == max_offset`.
- [x] **Task 5 — Farbe.** Sidebar `nav()`, Fußzeilen-Spans (Taste/Label),
  evtl. Titel; UI-Tests prüfen Farben (Sidebar, Head-Zeile, Hints).
- [ ] **Task 6 — Review** (read-only Subagent), Fixes, Gate, PR.

## Umsetzung (26.12.)

- **Kommando-Modell:** `Focus::Checks` ist entfernt; `COMMIT_STOPS` = Type,
  Scope, Subject, Body, Footer, Breaking, Reuse (7). `Ctrl+C` ruft `finish()`
  (nur Sektion Commit, nicht bei offenem Overlay/Popup); `prompt()` heißt
  `Ctrl+C: write|commit`; `key_hints` nennen `Ctrl+C` in jedem Feld und auf der
  Sidebar. `Tab`/`Shift+Tab` auf der Sidebar sind inert (nur `Enter` öffnet);
  `step_focus` wrappt innerhalb der Sektion, `step_focus_clamped` ist der Weg
  der Pfeile (↑ im Type-Feld inert, ↓ auf Reuse bleibt). `Field::hint(Scope)` =
  `optional, the part it touches`; Picker-Hinweis nur in der Fußzeile, wenn
  `config.scopes` gesetzt ist.
- **Branches:** `BranchState {Head, Remote, Local}` + `App::branch_states`;
  `theme::{head (grün bold), remote (blau), nav (cyan), key (cyan)}`. Sync-Label
  nur noch bei `upstream.is_some()` und lokalen Branches (kein `–` mehr).
- **New-Branch-Popup:** `NewBranch { kind, focus: BranchField{Type,Ticket,Name},
  ticket, ticket_cursor, text, cursor }`, Start im Name-Feld, `Tab`/`Shift+Tab`
  wechseln die Zeile, `←/→/↑/↓` wechseln den Typ in der type-Zeile; `Enter`
  erzeugt `<type>[/<TicketId>]/<BranchSlug>` via `name(ticket_prefix)`; `lead()`
  zeigt den kanonischen Ticket-Präfix (`1234` → `TICKET-1234`). Ungültiges
  Ticket/Slug: Meldung, Popup bleibt. Der frühere Sonderweg „Name mit `/` roh"
  ist entfernt (Ursache des Findings); `valid_new_name` bleibt in der Domain.
  Popup 5 Zeilen (type/ticket/name), label+marker im Form-Layout.
- **Scrollbar:** `ScrollbarState::new(max_offset + 1)` + `position.min(max_offset)`
  + `viewport_content_length = visible`.
- **Export:** `render_section` nutzt `## 0.2.0 - 2026-12-26` (ASCII-Hyphen).
- **Farbe:** Sidebar-Fremdeinträge cyan; Footer-Hinweise als Spans (Taste cyan,
  Label grau); Checks-Titel bleibt idle (kein Fokus mehr).

## Review Focus

1. Commit-Weg: `Ctrl+C` aus jedem Feld, von der Sidebar, bei Fehlern bleibt die
   App offen und springt aufs Fehlerfeld; kein anderer Key committet.
2. `Tab` auf der Sidebar inert; innerhalb der Sektion Wrap, Pfeile geklemmt.
3. Branch-Zeilen: HEAD grün, Remote blau, kein `–`; Selektion überschreibt die
   Farbe nicht kaputt.
4. Branch-Name: `feat` + leer → `feat/<slug>`; mit Ticket → `feat/TICKET-12/<slug>`;
   Slug ersetzt Leerzeichen; ungültiges Ticket/Popup bleibt offen.
5. Scrollbar endet unten; alle Panes (Liste, Details, Release, Diff, Overlay).
6. Export enthält nur ASCII im Trenner; PowerShell-`cat` sauber.
7. Keine doppelten Key-Belegungen neu eingeführt.

## Out of scope

- Server-Kern (Scheibe 10), PWA (Scheibe 12), Branches/Staging im Server (11).
- Kein neues Layout-System, keine Provider-Änderung.

# Webansicht — Findings Runde 3: Analyse und Plan

Stand: `main` @ `69c6015` (v0.7.0). **Fassung 2** (28.12.2026, nach Review mit
21 Befunden eingearbeitet). Verfasser: Hermes.
Grundlage: Marcs Findings-Liste (14 Punkte) plus die Entscheidung, die TUI
nicht weiterzuverfolgen und das Repo in Backend und Frontend aufzuteilen.
Dieses Dokument ist ein **Plan** — noch kein Code. Wo eine Entscheidung Marc
gehört, steht sie unter „Offene Entscheidungen“.

## 0. Kurzfassung

- 13 der 14 Findings treffen zu; **Finding 7 ist in den Zeilen bereits
  umgesetzt**: Branch-Namen haben `flex:1; min-width:0; text-overflow:ellipsis`
  (`components.css:177-183`), und die Zeilen enthalten gar keine Aktionen
  („Wechseln“ steht in der Detailkarte). Betroffen ist eher die Detail-
  Überschrift `.panel h2` (kein `overflow-wrap`) — am echten Fall nachstellen.
- Die **Repo-Aufteilung kommt zuerst** (R0): `backend/` + `frontend/`. R0 ist
  mehr als ein Umzug: `release.yml` liest die Version aus der Root-
  `Cargo.toml` (`:54`), baut und raucht **zwei** Binaries (`commitsmith` und
  `commitsmith-server`, `:103,128-146`), kopiert beide ins Archiv
  (`:162-163,184-185`) und baut aus `web/` (`:110,165`); `.gitignore` kennt
  nur `/target`; `web.rs` sucht `web/dist`. Das alles wird in R0 mitgezogen.
- Mit dem TUI-Crate verschwindet heute auch die CLI `commitsmith check`,
  `commitsmith alias` (`git smith`) und `commitsmith hooks …` — das wird
  **Entscheidung E2**, nicht Nebenwirkung.
- Danach: **R1a** Layout (Breite, Scrollmodell/Menü-Clipping, Dateiliste,
  Branch-Überschrift), **R1b** Texte/Vorschau/Toasts, **R2** Release-Notes,
  **R3** Tag-Werkzeug (alte Scheibe 21), **R4** Auto-Reload (alt 18),
  **R5** Repos & Einstellungen, **R6** Revert + Branch-Wizard, **R7**
  Git-Werkzeuge I (alt 19), **R8** Merge/Rebase mit Vorschau, **R9** Bisect
  (alt 20). Die alten Scheiben 18–21 sind damit eingeordnet (E8, Marc 28.12.).
- Entscheidungen vom 28.12.: TUI **komplett** raus, auch `hooks`, `alias`,
  `check`; Settings wie vorgeschlagen; Revert **pro Datei oder alle**;
  Merge/Rebase wie vorgeschlagen; Release-Datei fest **`Release-Notes.md`**;
  Toasts/Bestätigungen wie vorgeschlagen.
- „Alle Release-Notes auf einmal?“ — **Nein**, siehe Punkt 12: ein Klick
  schreibt genau eine Datei; gleicher Name wird ohne Rückfrage überschrieben,
  eine andere Basis ergibt eine weitere Datei.

## 1. Findings einzeln

### 1. Repo automatisch aufnehmen und verwalten

**Heute.** Die Allowlist ist statisch (`--repo`, `--repos` oder `repos = [...]`
aus der User-Config, `main.rs:76-92`, `repos.rs:AllowList`). Der Dialog
`/api/browse` darf Repos unter den Browse-Roots öffnen (`/api/open`), aber ein
so geöffnetes Repo landet **nicht** in der Liste; `/api/repos` zeigt nur die
Allowlist. Kein Schreibweg, keine Einstellungsseite. `Config::repos` wird
gelesen/zurückgeschrieben (Test `the_repos_allowlist_is_read_and_written_back`).
Zu beachten: steht `--repos` auf der Kommandozeile, wird `config.repos` beim
Start ignoriert (`main.rs:80-92`); eine Projektdatei mit `repos` ersetzt die
User-Liste (`config.rs:381-387`).

**Vorschlag.**
- `/api/open` (aus dem Picker) nimmt das kanonische Repo-Root automatisch in
  Allowlist **und** User-Config auf — **einziger Schreibweg**; ein separates
  `/api/repos/add` entfällt (sonst zwei Wege mit Lücken). Idempotent,
  `root_at`-Prüfung wie heute. Die Allowlist wird mutabel.
- Sidebar-Seite **Einstellungen** (4. Eintrag). Sie muss **auch ohne offene
  Session** erreichbar sein (die Einträge sind heute `disabled:
  !state.snapshot`, `AppShell.ts:167-190`) — genau dann braucht man die
  Repo-Verwaltung.
- Block *Repositories*: Liste (Name, Pfad, Branch), Entfernen (nur aus der
  Liste; Dateien bleiben), „Hinzufügen über Dialog…“ (Picker). Entfernen des
  offenen Repos schließt die Session (Leerzustand).
- Weitere Blöcke aus V1s Setup/Config: *Identität* (`author`, `user`,
  `prefix`), *Commits* (`profile`, `ticket_prefix`, `reference`,
  `branch_template`, `emoji`, `co_author`, `co_author_name`, `scopes`,
  `max_subject`, `recommended_subject`), *Release* (`release_tag_prefix`,
  `release_base_branch`), *Historie* (`history_depth`).
- Schreiben nur in die **User-Config**; die Projektdatei übersteuert weiter
  und wird **nur lesend** angezeigt. „Übersteuert“ ohne neues Tracking:
  effektive Config gegen User-Config vergleichen.
- Liste nicht editierbar (`--repos` oder Projekt-`repos`): Hinweis in der
  Seite; Auto-Add/Entfernen antworten 409 mit Grund, statt still zu
  verschwinden.
- Schreiben: **eine** Kernfunktion, die die User-Config als Dokument mit
  `toml_edit` (neue Workspace-Dependency) ändert — Kommentare und Reihenfolge
  bleiben. Heute ist es nicht `write_user` (das schreibt Text atomar),
  sondern `save_setup`/`Config::to_toml`, das in `toml::Table` parst und neu
  serialisiert (`config.rs:581-660`); daran anknüpfen, keine zweite
  Schreiblogik. Ist die vorhandene User-Config nicht parsebar: **nicht
  schreiben**, 400 mit Pfad.
- Nach dem Speichern wirkt die Config sofort: `Composer` bekommt die neue
  Config, **ohne** den Entwurf zu leeren (neue Methode am Composer; ein neues
  `Session::open` reseedet und wäre falsch).

**Server-Vertrag (Vorschlag).** `GET /api/settings` → `{values, editable:
{repos, …}, overridden: [...], user_config}`; `POST /api/settings {patch}`;
`POST /api/repos/remove {path}`; `/api/open` wie oben. Validierung mit den
Kerntypen (`AuthorSlug`, `Reference`, `BranchTemplate`, `TicketId`, `Slug`),
400 mit Feldnamen. `/api/open` wird dadurch schreibend — im LAN-Token-Betrieb
wie jede andere Aktion geschützt.

**Aufwand.** Mittel. **Slice R3.**

### 2. Breite des Fensters (> maximale Breite)

**Heute.** `.page { max-width: 1680px; margin: 0 auto; height: 100vh }`
(`layout.css:3-9`): darüber toter Rand links/rechts. Was genau „das Layout
bricht“, ist **nicht reproduziert** — erster Schritt ist eine Messung bei
1280/1920/2560 × 900 (Screenshots, `scrollWidth` gegen `clientWidth`), keine
Annahme. Kandidaten: `.split.work` ist `minmax(320px, 400px) 1fr`,
`.branches-split` `minmax(320px, 420px) 1fr`, `.history-split` zwei
`minmax(380px, 1fr)`; `.topbar` bricht um (`flex-wrap`); `.main` ist
Scrollcontainer.

**Vorschlag.** Messen, dann: Maximalbreite entfernen (`width:100%`), Topbar
und Shell volle Breite; die Dateiliste bleibt bewusst bei max. 400 px
(Lesbarkeit), Diff-/History-Spalte wächst mit. Akzeptanz: kein horizontales
Scrollen der Seite, alle Zeilen-Aktionen sichtbar, Menüs vollständig im
Fenster bei 1280/1920/2560. Der Scrollmodell-Umbau (Punkt 4) gehört dazu →
**R1a**.

### 3. „Nur schreiben“ ist unklar

**Heute.** Button `Nur schreiben` (`CommitView.ts:125`) schickt
`Action::Write`; der Server ruft `finish_message()` → `Composer::finish()`
und antwortet **409**, solange ein Fehler-Befund bleibt (`session.rs:277-281`).
Unfertige Entwürfe (leerer Subject) kann `write` also nicht liefern. Die
Vorschau gibt es bereits clientseitig: `previewText(form)` (`format.ts:7-23`).

**Vorschlag.** Button heißt **„Vorschau“** und öffnet ein Modal
(`role="dialog"`, `aria-labelledby`) mit `previewText(form)` in `<pre>`,
Titel „Vorschau der Commit-Nachricht“, Hinweis „Wird nicht geschrieben.“,
Knopf „Schließen“. **Kein Serveraufruf**, repariert nichts still, kein
Clipboard-Knopf (fehlt im LAN-HTTP-Kontext). `Action::Write` bleibt im API.
**R1b.**

### 4. Diff-Menü verschwindet hinter der rechten Seite

**Heute.** Der Popup liegt `position: absolute` relativ zum `.menu`-Auslöser
ganz rechts im `.diff-tools`; `fitOpenMenus` klappt gegen den **Viewport**
(`right`/`up`). Aber `.main` hat `overflow-y: auto` (`layout.css:107-115`)
und klippt auch horizontal — ragt der Popup über die rechte Kante des
Main-Scrollers, ist er abgeschnitten (auf breiten Fenstern, Auslöser rechts).

**Vorschlag (Wurzel).** Scrollmodell umstellen: das **Dokument** scrollt,
Topbar `position: sticky; top: 0`; die Sidebar bleibt normale Spalte (kein
`sticky`, ihre Höhe hinge sonst an der umbrechenden Topbar), ihre Liste
scrollt weiter für sich. `.main` verliert `overflow-y: auto`, `.page` wird
`min-height: 100vh` statt `height: 100vh`. Damit hat kein Menü mehr einen
klippenden Vorfahren; `fitOpenMenus` bleibt für die Fensterkanten. `app.ts`
merkt künftig `window.scrollY` statt `.main.scrollTop`; `[data-scroll]`-
Container bleiben. Portal mit Koordinaten bräuchte Inline-Styles → verworfen.
Smoke bei 2560 px: ⚙ öffnen, `elementFromPoint` mitten im Popup, beide
Einträge lesbar. **R1a.**

### 5. Änderungen in der Dateiliste reverten

**Heute.** Nur Stagen/Entstagen; kein Verwerfen im Server. V1 hatte `x`
(`git restore -- <pfad>`) mit Bestätigung.

**Vorschlag.** `Action::Revert { paths: Vec<String> }` (Arbeitsbaum, nicht
Index), UI: pro Datei „Verwerfen“ und ein Sammelknopf **„Alle verwerfen“**
(für alle Dateien mit Arbeitsbaum-Anteil, inklusive unversionierter), beide
mit Bestätigungs-Modal (Pfadliste bzw. Anzahl, „nicht umkehrbar“):
- tracked, Arbeitsbaum geändert/gelöscht: **immer nur** `git restore --
  <path>` (Quelle = Index). Bei gestagter Umbenennung **nicht** beide Pfade
  übergeben: der Altpfad existiert im Index nicht mehr, `restore -- alt neu`
  scheitert; `path` allein stellt den Index-Stand der neuen Datei her.
- rein index-only (gestagte Umbenennung, gestagte neue Datei): 409 „nichts im
  Arbeitsbaum zu verwerfen — erst Unstage“.
- unversioniert: `std::fs::remove_file` (kein rekursives Löschen).
- gestagt **und** geändert: `restore -- <path>` setzt nur den Arbeitsbaum auf
  den Index zurück; Index bleibt.
- Erfolg: frische Liste, offener Diff der Datei zu, Toast.
- Tests: modified, deleted, staged+modified, staged rename (409), untracked,
  fehlender Pfad, Pfad mit `..` abgelehnt; Sammel-Revert meldet „n Dateien
  verworfen, m übersprungen“ und lehnt leere Liste 400 ab. **R6.**

### 6. Dateiliste: Aktionen bei langen Pfaden nicht sichtbar

**Heute.** `.file-row` ist Flex ohne `min-width: 0` am Pfad, kein Ellipsis;
die Knöpfe (Stage/Unstage) stehen dahinter → Zeile wächst über die Spalte.

**Vorschlag (Marсs Vorschlag validiert, mit Ergänzung).** Pfad kürzen, aber
nicht nur den Dateinamen (sonst sind `src/api/mod.ts` und `tests/mod.ts` nicht
zu unterscheiden):
- `[Badge] [Pfad flex:1; min-width:0] [Statistik] [Stage] [Unstage]`,
  alles außer dem Pfad `flex: none`.
- Pfad: **Dateiname fett zuerst**, davor der Ordner gedimmt; der Ordner wird
  mit Ellipsis gekürzt, der Dateiname bleibt ganz; `title` = voller Pfad.
  Umbenennung `alt → neu` in derselben Form. `.file-row-main` nimmt die volle
  Breite. **R1a.**

### 7. Branches: Aktionen bei langen Namen

**Heute (geprüft).** Branch-Zeilen nutzen bereits `class="grow"` → `flex:1;
min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap`
(`components.css:177-183`), und die Zeilen enthalten **keine** Aktionsknöpfe
(„Wechseln“ sitzt in der Detailkarte). Der Vorschlag aus Fassung 1 war ein
No-op. Nicht abgedeckt: die Detail-Überschrift `.panel h2` („Details ·
<langer Name>“) hat kein `overflow-wrap`.

**Vorschlag.** Zuerst Marcs Fall mit einem 80-Zeichen-Namen nachstellen
(Liste, Detailkarte, Topbar-Anzeige). Dann: `.panel h2 { overflow-wrap:
anywhere }` + `title`; lange Upstream-/Sync-Badges `flex: none`; keine
Doppelregel für `.list-row .grow`. **R1a.**

### 8. `Merge into` und `Rebase onto` mit Vorschau („dry-run“)

**Heute.** Nichts im Server; die Architektur-Tests verbieten nur
`push`/`pull`/`fetch`-Literale (auch in Kommentaren, `tests/architecture.rs:
67-88`); der Kern-Test verbietet `std::process`/`std::fs` in `src/domain` —
Merge-/Rebase-Code lebt in `infrastructure/git.rs`.

**Richtung (korrigiert, E4).** Beide Aktionen lassen `HEAD` auf dem
**aktuellen** Branch:
- **„`<B>` in `<aktuell>` mergen“**: `git merge <B>` auf HEAD.
- **„`<aktuell>` auf `<B>` rebasen“**: `git rebase <B>` auf HEAD (B wird
  neues Upstream, HEAD umgeschrieben). Die alte Formulierung „Quelle auf Ziel
  rebased“ hätte B auschecken müssen und HEAD woanders hinterlassen.
- Remote-Zeilen nur als **B** erlaubt, nie als aktueller Branch; B == HEAD →
  Knopf deaktiviert.

**Vorschau** (`Action::BranchPreview { kind, source }`): temporärer Worktree,
`git worktree add --detach <tmp> HEAD`, dort `git merge --no-commit <B>` bzw.
`git rebase <B>` mit `GIT_EDITOR=true`, `GIT_SEQUENCE_EDITOR=true`; lesen:
Commits, FF ja/nein, Konfliktdateien; danach `worktree remove --force`, bei
Fehler/Timeout `worktree prune`. Repo-Hooks laufen mit (geteiltes
`.git/hooks`) → Hinweis „Vorschau führt Repo-Hooks aus“. Rückgabe enthält
die **gepeelten Commit-IDs** von HEAD und B; Ausführen schickt sie mit und
bekommt 409, wenn eine Ref sich bewegt hat (sonst ist die Vorschau kein
bindender Plan). `git merge-tree --write-tree` (git ≥ 2.38) wäre leichter,
zeigt beim Rebase aber keine Konflikte pro Commit — Temp-Worktree bleibt.

**Anzeige.** Modal: Commits, Konfliktdateien rot, „X Commits, Fast-Forward
ja/nein“, „Ausführen“ nur wenn sauber.

**Ausführen.** `Action::BranchMerge { source, head, source_id }` /
`Action::BranchRebase { source, head, source_id }`. Vorbedingung:
Arbeitsbaum sauber (strikt 409 mit Dateiliste; kein „stört nicht“-Modus).
Konflikt **nicht** aus dem Exit-Code raten: `MERGE_HEAD` bzw.
`rebase-merge`/`rebase-apply` oder unmerged Einträge = Konflikt; sonst ist
ein Fehlschlag eine Ablehnung (z. B. „local changes would be overwritten“).
- Zustand **aus git abgeleitet**, nicht nur im Speicher: `refresh_workspace`
  liest `MERGE_HEAD`, `rebase-merge`, `rebase-apply` →
  `Snapshot.operation = {kind, source, conflicts, can_continue}`. Banner
  erscheint damit auch nach Neustart oder externem Merge im Terminal.
- **Stage bleibt erlaubt** (Konfliktlösung geht nur so; Datei wird im
  Editor/IDE bearbeitet, die App hat keinen Editor); `FileState::Conflicted`
  existiert. Gesperrt: Commit, Checkout, Branch anlegen, neues Merge/Rebase,
  Revert. „Weiter“ aktiv, sobald keine unmerged Dateien mehr im Index stehen
  (`--continue` mit `GIT_EDITOR=true`); „Abbrechen“ → `--abort`.
- Tests: Preview sauber/Konflikt/FF + Cleanup im Fehlerfall; 409 schmutziger
  Baum; OID-Mismatch 409; Konflikt setzt Operation; Stage auf Konfliktdatei,
  Continue erst danach; Abort; Zustand nach Neustart/externem Merge; keine
  verbotenen Wörter in Produktionskommentaren.

**Aufwand.** Groß. **R5a (Merge), R5b (Rebase)** — zwei Scheiben, damit jede
prüfbar bleibt.

### 9. Branch-Wizard (klein)

**Heute.** „Anlegen“ ist ein freies Textfeld; Server nimmt `create_branch`
roh an (nur leer → 400). Die TUI baute Namen als `type[/TICKET-n]/slug`
(`commitsmith-tui/src/app/new_branch.rs:88-142`) — fällt mit R0 weg. Der Kern
hat `BranchKind::ALL` (feat/fix/hotfix/release/chore/docs — **nicht**
`config.types`), `AuthorSlug`, `TicketId`, `BranchSlug`, `BranchTemplate`
(Standard `{type}/{author}/{ticket}/{slug}`) und
`ConventionalBranchName::render`.

**Vorschlag.** Kleines Modal mit **Typ** (6 `BranchKind::ALL`), **Ticket**
(optional, `ticket_prefix`), **Name** (geslugt), Live-Vorschau. Der Name wird
**im Kern** gebaut (Template + Autor aus der Config), keine zweite Regel im
TS: `branch::compose(kind, author, ticket, description, template)` plus
Server-Vorgang `Action::SuggestBranch { kind, ticket, description }` (ohne
Mutation; `{name}` oder Feldfehler), den der Wizard beim Tippen aufruft;
`CreateBranch { name }` bleibt der letzte Schritt. `ConfigDto` bekommt
`author`, `branch_template`, `ticket_prefix`. Beispiel mit Standardvorlage:
`feat/mmu/TICKET-7/add-a-thing`. **R4.**

### 10. Meldungen als Toasts

**Heute.** `snapshot.message` wird als Panel „Meldung“ gerendert
(`app.ts:81`) und **bleibt kleben** (Commit, Checkout, Export, Write setzen
es; spätere Aktionen räumen es nicht) — ein Toast nach `revision` würde alte
Meldungen wiederholen. Beim Öffnen trägt `message` auch Config-Warnungen
(„ignoring <pfad>: TOML parse error“) — die dürfen nicht nach 5 s verschwinden.

**Vorschlag.** Server: `message_id: u64` (0 = keine) und `kind`
(`note`/`problem`). Client: Toast nur bei neuer ID; Config-/Ladewarnungen als
bleibendes, schließbares Banner; Region als **Geschwister von `#app`** in
`index.html` (render leert `#app`), `aria-live="polite"`, Fehler
`role="alert"`, unten rechts. Notiz 5 s, Fehler 8 s, jedes schließbar, Hover
hält an, gleiche Meldung nicht doppelt. Panel „Meldung“ entfällt. **R1b.**

### 11. „Release-Plan“ → „Release-Notes“

**Heute.** UI: Karte `Release-Plan` (`HistoryView.ts:157`), Hinweise; API
bleibt `plan`, Aktion `export`.

**Vorschlag.** Sichtbare Texte auf **Release-Notes** (Karte, Knopf,
Leerzustände, Hinweise), Doku/README mit; API-Namen bleiben. **R1b.**

### 12. „Kann es sein, dass alle Release-Notes auf einmal geschrieben werden?“

**Antwort: Nein.** `Action::Export` schreibt pro Klick genau **eine** Datei
`RELEASE-NOTES-<WINDOW>.md` ins Repo-Root (`session.rs:384-407`,
`release::note_name`), mit `render_section` für ein Fenster. Kein
Schleifen-Write, kein Anhängen. Der Test `history_select_basis_and_export_work`
prüft die Meldung und liest diese eine Datei — er **zählt die Dateien im
Verzeichnis nicht** (wird ergänzt).
**Was du gesehen hast:** Der Name enthält das Fenster (`BRANCH-MAIN`,
`LAST-20-COMMITS`, `TAG-V1-0-0`, …). Verschiedene Basen ergeben verschiedene
Dateien nebeneinander, alle untracked im Repo-Root; nach einem neuen Commit
ändert sich das Fenster und damit der Name. Eine Datei gleichen Namens wird
per `fs::write` **ohne Rückfrage überschrieben**.

**Vorschlag.** Vorschau-Modal (Punkt 13) nennt Zielpfad und „existiert
bereits, wird überschrieben“; Toast danach mit Dateiname. Nach E5: eine
feste Datei **`Release-Notes.md`** im Repo-Root, jede Ausgabe überschreibt
sie (mit Hinweis im Modal), alte `RELEASE-NOTES-*.md` werden nicht mehr
erzeugt. **R2.**

### 13. Vorschau für die Release-Notes (wie „Nur schreiben“)

**Heute.** Karte zeigt `plan.lines`; „Notiz exportieren“ schreibt sofort. Der
Client kennt den Dateinamen nicht — er entsteht serverseitig aus Basis,
`last_tag` und `release_base_branch` (`release::note_name`, `Basis::window`);
auch „existiert?“ ist ein Server-Check.

**Vorschlag.** `PlanDto` bekommt `file_name: String` (nach E5 immer
`Release-Notes.md`) und `exists: bool` (Server: `Path::exists`). Knopf
**„Vorschau…“** öffnet ein
Modal mit dem Markdown (Monospace, scrollbar), Kopf „Release-Notes · Ziel:
<file_name>“ plus „wird überschrieben“ wenn `exists`, Hinweis „Nichts wird
geschrieben“, Knöpfe „Schließen“ und **„Als Datei schreiben“** (ersetzt den
direkten Export; dieses Modal **ist** die Bestätigung). Danach Toast mit
Dateiname; Datei erscheint in der Dateiliste. **R2.**

### 14. „weiter“-Knopf im Release-Plan

**Heute.** Basis-Leiste `[auto] [seit Tag] [Branch] [letzte 20] [weiter]` →
`BasisDto::Next` (`HistoryView.ts:112`, `session.rs:308-319`).

**Vorschlag.** Knopf in der UI entfernen (vier bleiben); `BasisDto::Next`
und `Basis::next()` bleiben API-kompatibel und ungenutzt (E9). **R1b.**

## 2. Backend/Frontend aufteilen, TUI beenden

**Zielstruktur.**

```
/ (Repo-Wurzel)
  backend/   Cargo.toml (Workspace), Cargo.lock, crates/commitsmith-core,
             crates/commitsmith-server (+ ggf. crates/commitsmith-cli, E2)
  frontend/  heute web/ (Vite + TS + PWA)
  docs/, .github/, README.md, LICENSE
```

**R0 ist Umzug plus Pfad-Fixes; was konkret bricht und mitgezogen wird:**
1. `git mv crates/ backend/crates/`, `Cargo.toml`/`Cargo.lock` nach
   `backend/`, `web/` → `frontend/`; `crates/commitsmith-tui` löschen (E2),
   seine Tests `tests/cli.rs` mit.
2. `.gitignore`: `/target` → `/backend/target` (sonst landet `backend/target`
   im Repo).
3. `web.rs`: Kandidat `cwd/frontend/dist` statt `cwd/web/dist`; Modul-Doku,
   `--web-dir`-Hilfe (`main.rs:39`) und der Test
   `the_directory_is_found_by_priority` (`web.rs:189`) nachziehen.
4. `release.yml`: Version-`awk` auf `backend/Cargo.toml`; `cargo build` mit
   Arbeitsverzeichnis `backend` (oder `--manifest-path`); PWA aus
   `frontend/` (Lock-Cache-Pfad); Smoke/Packaging ohne TUI-Binary (bzw. mit
   dem CLI-Crate aus E2); `frontend/dist` → ins Archiv weiterhin **`web/`**.
5. Archiv: bleibt Binary(s) + `web/` + README + LICENSE. Heute sind **zwei**
   Binaries drin (`commitsmith`, `commitsmith-server`, README:255); nach E2
   sind es eine oder zwei — Änderung im Changelog nennen.
6. CI: `working-directory: backend` für cargo, `frontend` für npm; Cache-
   Pfade; Windows-Pfade.
7. README/Doku: Aufbau, Start (`backend/target/debug/commitsmith-server`),
   Frontend-Build, TUI-Abschnitte raus. Ein `scripts/`-Verzeichnis gibt es im
   Repo nicht — Verweis streichen.
8. TUI-nahe Kernmodule (`overlay`, `window`, `input`, … — `application::keys`
   existiert nicht) bleiben in R0 liegen; Entfernen in einem **zweiten**
   reinen PR, damit R0 als Umzug prüfbar bleibt.
9. Kein Release für R0; Version bleibt 0.7.0.

**E2 ist entschieden (Marc, 28.12.): die TUI-App geht komplett, auch keine
Hooks, kein `alias`, kein `check`.** Das Crate `commitsmith-tui` samt Binary
`commitsmith` wird gelöscht; README/Changelog nennen den Wegfall von
`commitsmith check`, `commitsmith hooks …`, `git smith` und `commitsmith
update` ausdrücklich. Damit sind bestehende, in Repos installierte Hooks
nicht mehr bedienbar — das gehört in die Release-Notes, nicht in eine
Fußnote. Das Archiv enthält danach **ein** Binary (`commitsmith-server`).

**Risiken.** Pfade in Tests (`CARGO_MANIFEST_DIR`, `include_str!`),
CI-Caches, Archiv-`web/` vs. `frontend/dist`, Windows-Pfade. Prüfung: Gate +
CI beide OS + `workflow_dispatch` (baut, veröffentlicht nicht) + entpacktes
Archiv startet und liefert `/`.

## 3. Scheiben und Reihenfolge

Jede Scheibe: Branch ab `main`, Plan-Haken, Gate, PR, CI grün, Review-
Subagent (read-only), Merge nach Grün; Releases nur auf Marcs Wort.

| Slice | Inhalt | Findings / Herkunft |
|---|---|---|
| **R0** | Umzug `backend/` + `frontend/`, TUI-Crate samt CLI (check/hooks/alias/update) weg, Pfade in CI/Release/README/web.rs/.gitignore | E2; alt: Struktur |
| **R1a** | Breite (nach Messung), Scrollmodell Dokument + Menü-Clipping, Dateiliste (6), Branch-Überschrift (7) | 2,4,6,7 |
| **R1b** | „Vorschau“ clientseitig (3), Release-Notes-Name (11), „weiter“ raus (14), Toasts mit `message_id` (10) | 3,10,11,14 |
| **R2** | Release-Notes-Vorschau + Export auf feste `Release-Notes.md` (`PlanDto.file_name/exists`) | 12,13, E5 |
| **R3** | Tag-Werkzeug: `next_tag`/`create_tag` im Kern, `tag_create`, Tag-Vorschlag in der Release-Notes-Karte, „automatisch nach Commit taggen“ (Default an, nur bump-würdig, nur Standard-Branch), Hinweis `git push origin <tag>` | alt Scheibe 21 |
| **R4** | Auto-Reload: `Session::reload` ohne Draft-Verlust, Überwacher, Ereignisbus, `/api/events` (SSE), Client-Strom mit Polling-Fallback, Verbindungsanzeige, Refresh-Knopf, Draft-Zusammenführung | alt Scheibe 18 |
| **R5** | Repos verwalten (Auto-Add beim Öffnen, Entfernen, gesperrt bei `--repos`/Projektliste) + Einstellungsseite (V1-Felder, `toml_edit`), `message_id`-Toasts aus R1b nutzen | 1 |
| **R6** | Revert **pro Datei und alle** (Arbeitsbaum, Bestätigung) + Branch-Wizard (Kern-Builder, `SuggestBranch`) | 5,9 |
| **R7** | Git-Werkzeuge I: Stash, Amend, Cherry-pick (inkl. Abort/Continue), Undo/Reflog; Amend/Undo/Reset warnend auch auf gepushtem Kopf | alt Scheibe 19 |
| **R8** | Merge in den aktuellen Branch und Rebase des aktuellen auf einen markierten Branch, je mit Dry-Run-Vorschau (Temp-Worktree, OIDs), Konfliktzustand aus git, Stage erlaubt, Continue/Abort | 8 |
| **R9** | Bisect: Start, Markieren, Beenden, Banner | alt Scheibe 20 |

Begründung der Einordnung: R3 (Tag) hängt direkt an der Release-Notes-Karte
aus R2; R4 (Auto-Reload) ist Infrastruktur, von der jede spätere Scheibe
profitiert und die zu den Toasts aus R1b passt; R7 (Stash/Undo) kommt vor
R8, weil Stash den schmutzigen Arbeitsbaum vor Merge/Rebase aufräumt und
Undo/Reflog nach einem Rebase der Rettungsanker ist; R9 (Bisect) zuletzt.
Jede Scheibe ist einzeln mergebar; die Reihenfolge ist ein Vorschlag, kein
Zwang.

## 4. Entscheidungen (Marc, 28.12.2026)

- **E1 Settings.** Ja, wie vorgeschlagen: V1-Felder + Repos, Schreiben nur
  User-Config, Projekt-Overrides lesend, Liste gesperrt bei `--repos`/
  Projekt-`repos`, Entfernen des offenen Repos schließt die Session,
  Config-Änderung wirkt ohne Entwurf-Verlust.
- **E2 TUI.** Komplett raus — TUI-App **und** kein CLI-Ersatz: `check`,
  `hooks`, `alias`, `update` entfallen; das Archiv hat danach ein Binary
  (`commitsmith-server`). Wegfall in README und Release-Notes nennen.
- **E3 Revert.** Nur Arbeitsbaum (`git restore -- <path>`), unversionierte
  Datei löschen, Index unberührt; index-only → Hinweis; **pro Datei und
  gesamte Liste** („Alle verwerfen“), jeweils mit Bestätigungs-Modal.
- **E4 Merge/Rebase.** Ja: Merge = markierter Branch in den aktuellen,
  Rebase = aktueller Branch auf den markierten; HEAD wechselt nie; Remote nur
  als markierter Branch; schmutziger Baum → 409; Vorschau im Temp-Worktree
  (Hooks laufen mit), OIDs binden die Ausführung; Konflikt: extern bearbeiten,
  in der App stagen, „Weiter“/„Abbrechen“.
- **E5 Release-Datei.** Fest **`Release-Notes.md`** (genau diese Schreibweise),
  im Repo-Root, wird überschrieben; Vorschau-Modal zeigt Ziel und „existiert
  bereits“. `note_name` wird darauf umgestellt; die alten
  `RELEASE-NOTES-<FENSTER>.md` entstehen nicht mehr neu.
- **E6 Toasts.** Ja: Notizen 5 s, Fehler 8 s, schließbar, Hover hält an;
  Config-Warnungen als bleibendes Banner; Region außerhalb `#app`, Server
  liefert `message_id`/`kind`.
- **E7 Bestätigungen.** Ja: Revert, Merge, Rebase mit eigenem Bestätigungs-
  Modal; Release-Vorschau-Modal ist die Bestätigung.
- **E8 Reihenfolge.** Alte Scheiben sind eingebaut: R0 → R1a → R1b → R2 →
  R3 (Tag, alt 21) → R4 (Auto-Reload, alt 18) → R5 (Repos/Settings) → R6
  (Revert + Wizard) → R7 (Git-Werkzeuge I, alt 19) → R8 (Merge/Rebase) →
  R9 (Bisect, alt 20). Siehe Begründung in §3.
- **E9** (klein, offen): `BasisDto::Next` wird in R1b nur aus der UI
  entfernt; ob es und die TUI-nahen Kernmodule später ganz verschwinden,
  entscheidet ein eigener Aufwasch (oder bleibt ungenutzt).

## 5. Prüfplan

- Je Scheibe Rust-Tests (Kern, Session, HTTP), vitest für reine Teile, Gate
  lokal + CI Ubuntu/Windows; Browser-Smokes mit festem Repo.
- R0: Testanzahl vor/nach (minus TUI-Tests), CI beider OS,
  `workflow_dispatch` (baut ohne Publish), Archiv entpacken und starten,
  `/` liefert `web/index.html`; `.gitignore`-Probe (`git status` nach Build).
- R1a: Messung 1280/1920/2560 vor/nach (Screenshots, `scrollWidth`), Menü
  offen mit `elementFromPoint`; lange Pfade/80-Zeichen-Branch.
- R1b/R2: Toast-Lebensdauer/Dopplung, Vorschau bei leeren/fehlerhaften
  Entwürfen, Export nennt Pfad/Existenz, „weiter“ fehlt.
- R3: Auto-Add persistiert und übersteht Neustart; `--repos`-Fall 409;
  kaputte User-Config wird nicht überschrieben; Kommentare bleiben
  (`toml_edit`); Entfernen des offenen Repos.
- R4: Revert-Fälle (modified/deleted/staged+modified/staged rename/
  untracked); Wizard: Vorschau, Ticket-Normalisierung, ungültige Eingaben an
  der richtigen Zeile.
- R5: Preview sauber/Konflikt/FF, Cleanup, OID-Mismatch, Konflikt →
  Operation aus git, Stage+Continue, Abort, Neustart/externer Merge, keine
  Editor-Hänger (`GIT_EDITOR=true`), Architektur-/Wort-Tests grün.
- Doku: Design-Ergänzung (Punkt 9: Aktionen/Settings), README, Skill
  `commitsmith` nachziehen.

## 6. Review-Fixes gegenüber Fassung 1

- R0: `release.yml` (fünf Stellen), Archiv mit zwei Binaries, `.gitignore`,
  `web.rs`-Test/Doku/`--web-dir`, README:255; E2 als Entscheidung mit
  CLI-Folgen (check/hooks/alias).
- R5: Rebase-Richtung korrigiert (HEAD auf B, kein Branch-Wechsel); Stage
  bleibt während Konflikt erlaubt; Operation aus git abgeleitet; Preview mit
  OIDs statt „bindend“; Konflikt über git-Zustand statt Exit-Code;
  `GIT_EDITOR`/`GIT_SEQUENCE_EDITOR`, Hooks-Hinweis, `worktree prune`;
  strikt 409 bei schmutzigem Baum, Remote nur als Quelle.
- Branch-Wizard: `BranchKind::ALL` statt `config.types`, Builder in den Kern,
  Standardvorlage `{type}/{author}/{ticket}/{slug}`, `ConfigDto` um `author`,
  `branch_template`, `ticket_prefix`; Beispiel korrigiert.
- R3: Settings ohne Session, Config-Reload ohne Entwurf-Verlust, keine
  `--repos`-Falle, Herkunft durch Vergleich statt Tracking, `toml_edit`-
  Begründung korrigiert, eine Schreibfunktion neben `save_setup`.
- R2: `PlanDto` um `file_name`/`exists`; richtige Test-Aussage.
- R1: Layout-Refactor und Text/Toast in R1a/R1b getrennt; `previewText`
  clientseitig statt `Write` (409); Toasts mit `message_id`, Config-
  Warnungen als Banner, Region außerhalb `#app`; Finding 7 als bereits
  umgesetzt korrigiert; Breiten-Vorschlag widerspruchsfrei (Dateiliste bleibt
  max. 400 px, erst messen).

## 7. Release nach R5 (Marc, 28.12.2026)

Nach Abschluss von R5 (Einstellungen/Repos) wird ein neues Release geschnitten,
damit Marc R0–R5 testen kann. Vorgeschlagene Version: **0.8.0** (Minor: neue
Funktionen und der Umbau in backend/ + frontend/; R0–R5, alte Scheiben 18–21
sind eingeordnet). Release-Ablauf wie bisher: Release-Branch + PR, Tag v0.8.0,
Release-Workflow, Assets/Prüfsummen verifizieren, Windows-ZIP bereitstellen.
Danach folgen R4? — nein: R4 (Auto-Reload) liegt vor R5; Release erst nach R5.

# Webansicht — Findings Runde 4 (Release 0.8.1)

Stand 28.12.2026, Marc. Vier Findings nach 0.8.0. Version **0.8.1** ist dafür
freigegeben und enthält alle vier Punkte. Jede Scheibe: Branch ab `main`, Gate,
PR, CI grün, Review read-only, Merge; Release erst nach W3.

## Findings

1. **Einstellungen wirken bisher nicht.** Die Seite speichert und die Config
   kommt im Server an, aber mehrere Felder haben im Alltag keine sichtbare
   Wirkung: `emoji` wird in der Typauswahl gar nicht gelesen (kein Feld im
   `ConfigDto`/`TypeDto`), `reference`/`co_author` nur beim Öffnen in den
   Footer, `ticket_prefix` erscheint nicht im Footer-Hinweis, `branch_template`
   und `author` haben noch keinen Verbraucher (Branch-Wizard kommt in R6),
   `release_tag_prefix`/`release_base_branch`/`history_depth` wirken nur, wenn
   die abgeleiteten Daten neu gebaut werden. Gewünscht: jede Einstellung hat
   eine erkennbare Wirkung bzw. ist als „wirkt ab Branch-Wizard“ gekennzeichnet.
2. **Git-Config-Sektion.** Kleine Sektion in Einstellungen für Git-Identität
   (`user.name`, `user.email`), wirksam für Commits. Vorschlag: effektive Werte
   lesen (lokal vor global), nur global schreiben (`git config --global`);
   lokale Overrides werden gelesen angezeigt („lokal überschrieben“).
3. **Push/Pull/Fetch in der Branches-Ansicht.** Bisher verbietet der
   Architektur-Test jede Fernoperation im Server. Gewünscht sind drei bewusste
   Aktionen in der Branches-Ansicht: Fetch, Pull, Push; kein Force, kein
   automatischer Merge.
4. **Checkbox „Automatisch nach Commit taggen“** liegt nicht in einer Zeile mit
   Text und Hinweis (Label-Flexbox fehlt/falsch).

## Scheiben

### W0 · Kleinheiten & Version (sofort)
- `label.row.tag-auto`: `display:flex; align-items:center; gap` so, dass
  Checkbox, Text und Hinweis in einer Linie stehen; Hinweis darf bei schmaler
  Breite sauber umbrechen, Checkbox bleibt auf der ersten Zeile.
- Version: Server liefert `version` (CARGO_PKG_VERSION) in `/api/repos`,
  `/api/settings` und im Snapshot; Topbar zeigt `v0.8.1` als kleines Badge,
  Einstellungsseite nennt sie im Kopf. Kein Cache-Problem (Shell network-first).

### W1 · Einstellungen wirken
Felder und Verbraucher (alle getestet):
- `profile`: Typenliste/Validator neu (bestehend).
- `scopes`, `max_subject`, `recommended_subject`, `reference`: Validierung,
  Counter, Footer-Hinweis im Commit-View (`z. B. <reference> <ticket_prefix>12`).
- `emoji`: `TypeDto.emoji` + `ConfigDto.emoji`; Typauswahl zeigt Emoji-Icon vor
  dem Namen, wenn `emoji` an ist.
- `co_author`, `co_author_name`, `reference`: Auto-Footer beim Öffnen und nach
  Config-Wechsel **nur**, wenn der Footer im Entwurf noch unverändert dem alten
  Auto-Footer entspricht; ein vom Nutzer bearbeiteter Footer bleibt stehen.
- `ticket_prefix`: Hinweis/Platzhalter im Footer (`<reference> <prefix>12`).
- `release_tag_prefix`, `release_base_branch`, `history_depth`: nach dem
  Speichern History, Release-Notes-Plan und Tag-Vorschlag neu berechnen
  (`Session::update_config`), damit sie sofort im Snapshot stehen.
- `author`, `user`, `prefix`, `branch_template`: sichtbar als Branch-Vorschau
  bzw. Footer-Hinweis; endgültige Branch-Namensetzung mit dem Wizard in R6;
  das Feld `author` zeigt im Hinweis, dass es erst mit dem Branch-Wizard zieht.
- Ohne offene Session: nächste Öffnung lädt die gespeicherte User-Config.

### W2 · Git-Config-Sektion
- `GET /api/git-config` → `{name, email, name_source, email_source, local_name,
  local_email, global_path}`; Quellen `local|global|unset`, lokal vor global.
- `POST /api/git-config {patch:{name?, email?}}` schreibt nur `--global`
  (`git config --global user.name|user.email`), validiert nicht leer/Zeilen-
  umbrüche, 400 bei Git-Fehler; Antwort wie GET + `message_id`-fähige Meldung
  über das bestehende Snapshot-Muster (oder settings-ähnlich `{git_config,
  snapshot}`).
- Einstellungsseite: Block „Git“ mit zwei Feldern; lokale Overrides als
  read-only-Hinweis („lokal: …“), funktioniert ohne offene Session.
- Architektur: Git-Config-Aufrufe in einem eigenen Core-Modul/Funktionen
  (`infrastructure/git_config.rs`), keine Shell-Strings.

### W3 · Fetch/Pull/Push (Branches)
- Architektur-Test wird bewusst angepasst: Fernoperationen nur in einer
  dedizierten Core-Funktionsgruppe (`git::fetch/pull/push` + `remote.rs`-Aufrufer),
  Server-Produktionscode enthält weiterhin keine rohen Argumentlisten; kein
  Force (`--force`/`+refspec` verboten), kein globaler Hook-Umweg.
- Core:
  - `fetch(root, remote?)`: `git fetch --prune <remote>`; ohne Remote den
    Upstream-Remote bzw. `origin`; Remote muss konfiguriert sein.
  - `pull(root)`: nur aktueller Branch, `git pull --ff-only`; schmutziger
    Arbeitsbaum oder divergiert/nicht-FF → Fehler 409 mit Git-Meldung, kein
    Merge-Commit, kein Rebase; während laufender Operation (Merge/Rebase/
    Cherry-pick) 409.
  - `push(root)`: aktueller Branch; Upstream vorhanden → `git push`, sonst
    `git push -u origin <branch>`; nie Force; abgelehnt (non-FF/Rechte) → 502/409
    mit Git-stderr; während laufender Operation 409.
- Server: `POST /api/remote/fetch|pull|push` (unter `/api`, Token/Host wie
  alles andere), `spawn_blocking`, Session-Lock über die Dauer, danach
  `reload()`/History/Plan neu, Antwort `{snapshot, message}`; Netzfehler klar
  melden, UI bleibt bedienbar. Kein Remote-URL-Parameter (nur konfigurierte
  Remotes/Upstream); Zeitlimit über Git selbst (kein Promise auf Credentials;
  fehlende Credentials → Fehlermeldung).
- UI Branches: Knöpfe „Fetch“, „Pull“, „Push“ in den Details (plus Hinweis
  Upstream/ahead-behind); Push mit Bestätigungs-Modal („Push ist nicht
  umkehrbar“); Pull/Fetch ohne Modal; Busy-Zustand, Fehler als Toast/Banner;
  Buttons aus während Konflikt/Rebase/Merge.
- Tests: lokales Bare-Remote in Temp-Dir: Fetch holt neuen Commit, Pull
  fast-forward, Pull nicht-FF abgelehnt, Push aktualisiert Remote, Push ohne
  Upstream setzt Upstream, kein Force; HTTP 401/409; UI-Build.

### W4 · Gate, Browser-Smoke, Review
- Rust-Tests + Clippy, Web-Tests/Build, Browser: Version sichtbar, Settings
  ändern → Typauswahl/Footer/Hinweis/Release-Plan ändern sich, Git-Config
  speichert/zeigt Quelle, Fetch/Pull/Push gegen lokales Bare-Remote, Checkbox
  in einer Zeile (Messung bounding boxes).
- Read-only Review-Subagent; Befunde einarbeiten.

### W5 · Release 0.8.1
Version-Bump (Cargo/package/Locks, Server-Dependency), PR, CI, Tag `v0.8.1`,
Release-Workflow, Assets + SHA256SUMS prüfen, Windows-ZIP bereitstellen.

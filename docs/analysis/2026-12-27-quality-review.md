# Qualitätsanalyse commitsmith v0.3.0 (Runde 27.12.2026)

Grundlage: `main` bei `10516b6` (v0.3.0). Rund 20.300 Zeilen Rust in drei
Crates und 1.270 Zeilen TypeScript/PWA; 497 Tests. Bewertet nach SOLID, DRY,
YAGNI, DDD und TDD. Die Runde ist als eigener Branch `refactor/quality-round`
mit einem PR umgesetzt (`docs/superpowers/plans/2026-12-27-commitsmith-v2-quality-round.md`).

## Kennzahlen (vorher → nachher)

- Tests: **497 → 506** (core 240 → 247, tui 212, server 45 → 47).
- Größte Dateien: `app/mod.rs` 1.575 → **1.403** (+ `app/new_branch.rs` 186),
  `session.rs` 1.325 → **607** (+ `session_tests.rs` 719),
  `api.rs` 650 → 754, neu `application/composer.rs` 390.
- Kompositionsregeln (Type/Footer-Seeding, Repair-Bericht, Abschlussprüfung,
  Reuse) liegen an **einer** Stelle statt in TUI und Server doppelt;
  Netto rund **−250 Zeilen** Logik in den Oberflächen.
- Tote öffentliche API: **7 Einträge entfernt**.
- `unwrap`/`expect` im Produktionscode: 2, beide mit Begründung
  (`hints.rs` „just pushed“, `config.rs` „at least one profile“).

## Bewertung je Kriterium

### DDD — sehr gut

- Der Kern ist sauber geteilt: `domain` (commit, branch, validate, repair,
  release, prefill, slug, ticket, workspace …) kennt weder IO noch Serde noch
  Terminal; `application` ist terminal- und HTTP-frei; `infrastructure` kapselt
  git/config/process; TUI, Server und Web sind austauschbare Oberflächen.
- Architekturtests halten die Richtung fest (Kern ohne Terminal/HTTP-Crates,
  Server ohne push/pull/fetch, keine Farben außerhalb von `ui/theme.rs`).
- Ubiquitous Language stimmt durchgängig (Form, Issue, Fix, Basis, Plan,
  StagedState, `Revision` als Versionszähler).
- **Schwäche vor der Runde:** Die Regeln des *Composer*-Use-Case (Branch-Implikate,
  Footer-Vorschlag, `type_touched`, Reuse-Sequenz, Abschlussprüfung) standen
  nicht in der Application-Schicht, sondern je einmal in den Oberflächen. Das
  ist jetzt ein echter Application-Baustein (`application::composer::Composer`).

### SOLID — gut → sehr gut

- S: Vorher trugen `tui::app::App` und `server::session::Session` jeweils die
  Compose-Regeln mit, `Session` zusätzlich das DTO-Mapping für Branches/Dateien
  und 720 Zeilen Tests in derselben Datei. Jetzt: Regeln im `Composer`, Mapping
  im Vertragsmodul `api.rs` (bei den DTOs), Tests in `session_tests.rs`, das
  New-Branch-Popup als eigenes Modul `app/new_branch.rs`.
- O: `Form` bleibt ein Datencontainer mit Cursorlogik; `Composer` kapselt die
  Regeln – eine neue Oberfläche (etwa eine CLI) kann ihn direkt nutzen, ohne
  TUI- oder Server-Code zu kennen.
- L: Keine `dyn`-Gymnastik; die Domain ist rein funktional, Oberflächen hängen
  nur vom Kern ab.
- I: Kleine Traits sind nicht nötig; die Architekturtests prüfen die
  Abhängigkeiten statt Traits zu erfinden (YAGNI).
- D: `Composer` hält eine `Config` als Wert. Das ist eine bewusste Ausnahme
  (Config ist reine Daten und wurde in `application` schon für Overlays genutzt);
  ein eigenes Settings-Interface wäre Spekulation.

### DRY — Schwachpunkt → gut

- Die größte Doppelung war der Composer: `seed_type`, `seed_footer`,
  `co_author_name`, `suggested_footer`, `revalidate`, `repair`, `finish`,
  Reuse-Sequenz und die Footer-Rücksetzregel existierten in
  `crates/commitsmith-tui/src/app/mod.rs` **und**
  `crates/commitsmith-server/src/session.rs`. Beide waren schon leicht
  auseinandergelaufen (Typ-`touched` setzt der Server explizit, die TUI über
  `Form::set`). Diese Regeln leben jetzt in `core/application/composer.rs` mit
  7 eigenen Tests; TUI und Server delegieren nur noch.
- Rest-Duplikate sind klein und bewusst: TS-DTOs spiegeln `api.rs` von Hand
  (Alternative wäre Codegen – für zwei Oberflächen unverhältnismäßig),
  Test-Helfer (Temp-Repos, Config-Fabriken) liegen je Crate, die
  `previewText`-Vorschau im Web ist eine bewusst einfache Client-Nachbildung.

### YAGNI — gut

- Keine spekulativen Features oder Abstraktionsschichten gefunden; die
  Release-Vorbereitung (Scheibe 13: Token/LAN/TLS) ist bewusst nicht im Code.
- Entfernt: `api::fixed_words`, `SessionManager::is_open`, `theme::FOCUS_MARKER`,
  `theme::focused_value`, `log::parse_filter`, `setup::with_reference`,
  `Config::needs_setup` – alles öffentlich, aber ohne Aufrufer.
- Offen (nicht in dieser Runde): `app/mod.rs` bleibt mit ~1.400 Zeilen groß.
  Eine weitere Aufteilung nach Tasten-/Listenabschnitten ist möglich, aber die
  Methoden greifen eng auf `App`-Felder zu; der Nutzen rechtfertigt das Risiko
  erst beim nächsten größeren Eingriff.

### TDD — sehr gut

- 506 Tests von Domain bis HTTP; TUI-Tastengrammatik, Servertransport,
  Architekturtests und der Release-Workflow sind damit gepinnt. Der Umbau lief
  testgetrieben: zuerst die Regeln in `Composer` mit eigenen Tests, dann die
  Oberflächen auf den gemeinsamen Baustein umgestellt – alle bestehenden Tests
  blieben grün, ohne einen Test anzupassen.
- Lücken, die bleiben: die PWA hat keine automatisierten Tests (Browser-Smoke
  war manuell); ein kleiner Runner (Vitest für `previewText`, Playwright-Smoke)
  wäre der nächste sinnvolle Schritt, sobald die Oberfläche wächst.
- Test-Helfer wiederholen sich in den Testmodulen; ein `#[cfg(test)]`-Modul
  `test_support` je Crate könnte das bündeln.

## Was die Runde geändert hat (Kurzfassung)

1. `application::composer::Composer` (neu, core): Formular, Befunde,
   Reparaturbericht und die Regeln für Seeding, Reuse, Repair, Abschluss und
   Branchwechsel. TUI (`App`) und Server (`Session`) halten ihn und delegieren.
2. Server: DTO-Abbildung für Branches/Dateien in `api.rs` (`branch_dtos`,
   `file_dtos`) mit 2 Tests; `session.rs` auf 607 Zeilen, Tests ausgelagert.
3. TUI: New-Branch-Popup (Typen, Namensfehler, Tasten) in `app/new_branch.rs`.
4. Sieben tote öffentliche Einträge entfernt; ungenutzte Importe bereinigt.
5. Gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -D
   warnings`, `cargo test --quiet` (506), `npm run build` grün.

## Empfehlung für danach

- Scheibe 13 (Betrieb) wie geplant – die Application-Schicht ist jetzt der
  richtige Ort, falls dort mehr Logik landet (z. B. Token-Prüfung bleibt im
  Server, nicht im Kern).
- Bei wachsender PWA zuerst einen kleinen Test-Runner einführen, bevor neue
  Views entstehen.
- `previewText` im Web entweder durch Server-Vorschau ersetzen oder mit einem
  Test gegen `Commit::render` absichern, bevor die Änderungsrate dort steigt.

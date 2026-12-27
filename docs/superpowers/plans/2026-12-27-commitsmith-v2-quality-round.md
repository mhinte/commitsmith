# Qualitätsrunde (Scheibe 12.5) — Plan

Datum: 2026-12-27. Grundlage: `main` bei `10516b6` (v0.3.0), Qualitätsanalyse
`docs/analysis/2026-12-27-quality-review.md`. Kriterien: SOLID, DRY, YAGNI, DDD,
TDD. Auftrag: Verhalten bleibt gleich (JSON-Vertrag, Tastengrammatik,
CLI-Verhalten); kleine Lücken (Fehlerfälle, Tests) dürfen geschlossen werden;
DDD-Grenzen dürfen geschärft werden. Nach grünem Review: Merge und Patch-Release
v0.3.1.

## Review-Fokus

1. `Composer` enthält die Regeln genau einmal; TUI und Server verhalten sich
   unverändert (Seeding, Footer-Rücksetzregel, `type_touched`, Reuse, Repair,
   `finish`-Fehler, Branchwechsel).
2. Keine tote öffentliche API mehr; entfernte Items werden nirgends referenziert.
3. DDD-Grenzen: `application::composer` kennt weder Terminal noch HTTP noch
   Serde; `domain` bleibt rein; Architekturtests unverändert grün.
4. `api.rs` hält DTOs und ihre Abbildung zusammen; `session.rs` bleibt frei von
   Vertragsdetails.
5. Tests: neue Composer-/Mapping-Tests; alle 497 bestehenden Tests unverändert
   grün (kein Test angepasst); Gate inkl. clippy `-D warnings`.

## Tasks

- [x] **Task 1 — Composer in den Kern.** `crates/commitsmith-core/src/application/composer.rs`:
  `Composer::new(config, branch)` (Seeding Type/Footer, Erstprüfung),
  `set_field` (Server-Pfad), `edited(field)` (TUI-Tippen), `pick_type`
  (Validierung gegen Profil), `pick_scope`, `apply_reuse`, `repair`,
  `finish()` → `Result<String, Issue>`, `set_branch`, Zugriffe
  `config/rules/branch/form/form_mut/issues/fixes/clear_fixes/revalidate`.
  7 Unit-Tests.
- [x] **Task 2 — TUI nutzt den Composer.** `App` hält `Composer` statt
  `config/form/rules/issues/fixes`; Accessoren delegieren; `set_branch`,
  `finish`, `edited`, `left_right`, Overlay-Übernahme nutzen ihn; die
  duplizierten Helfer (`seed_type`, `seed_footer`, `co_author_name`,
  `suggested_footer`, `revalidate`, `repair_message`) entfallen. Popup nach
  `app/new_branch.rs` verschoben.
- [x] **Task 3 — Server nutzt den Composer.** `Session` hält `Composer`;
  `apply` rollt den Composer als Ganzes zurück; `finish_message` mappt
  `Issue` → 409; `after_branch_change` delegiert; DTO-Abbildung
  `branch_dtos`/`file_dtos` liegt jetzt in `api.rs` (+2 Tests); Tests nach
  `session_tests.rs` ausgelagert.
- [x] **Task 4 — YAGNI/Aufräumen.** Tote öffentliche Einträge entfernt
  (`api::fixed_words`, `SessionManager::is_open`, `theme::FOCUS_MARKER`,
  `theme::focused_value`, `log::parse_filter`, `setup::with_reference`,
  `Config::needs_setup`); ungenutzte Importe bereinigt; Moduldoku in
  `session.rs` und README nachgezogen.
- [x] **Task 5 — Doku & Gate.** Analyse- und Plandatei; `cargo fmt --all
  --check`, `cargo clippy --workspace --all-targets -D warnings`,
  `cargo test --quiet` (510), `npm run build`.
- [ ] **Task 6 — Review, Merge, Release.** Read-only Review-Subagent, Befunde
  abarbeiten, PR mergen, `chore(release): 0.3.1`, Tag `v0.3.1`, Release-Assets
  prüfen (beide Binaries, `web/`, SHA256).

## Ergebnis (Verhalten)

Das Verhalten ist gepinnt durch die unveränderten Tests: TUI 168 + 25 + 1 + 18,
Server 35 + 1 + 3 + 8, Kern 248 + 3. Einzige bewusste Verfeinerung: nach einem
Branchwechsel werden die Befunde immer neu geprüft (vorher in der TUI nur, wenn
auch der Footer neu befüllt wurde); der Server tat das bereits.

## Review-Fixes (Reviewer-Verdict: approve with minor changes, 0 kritische Befunde)

- **Toter Accessor / doppelte Branch-Quelle:** `Session` hält kein eigenes
  `branch`-Feld mehr; `Session::branch()` liest `composer.branch()`. Der
  Commit-Pfad nutzt `Composer::note_branch()` (Branch merken ohne Neu-Seeding,
  wie bisher), `after_branch_change` setzt `set_branch`. Die TUI liest
  `App::branch()` aus dem Composer; `repo.branch` bleibt nur Anzeige und wird
  in `set_branch` synchron gehalten (repo-loses App seedet wie bisher aus „“).
- **Deklarierte Verfeinerung gepinnt:** Test
  `set_branch_revalidates_even_when_the_footer_is_typed` (Fehler nach rohem
  Edit erscheint nach Branchwechsel auch bei getipptem Footer).
- **Regel ganz im Composer:** `Composer::cycle_type()` für die Pfeiltasten im
  Typfeld (räumt den Reparaturbericht wie `pick_type`), `Composer::repair()`
  leert den Bericht selbst; Server-Repair ruft nur noch `repair` + `revalidate`.
- **Mehr Tests:** leerer Footer über `set_field` (auch nur Leerzeichen),
  `pick_type`/`cycle_type` räumen `fixes`, `note_branch` seedet nicht,
  `branch_dtos` 0/0-Fall ohne Track-Zeile; irreführenden Testnamen korrigiert.
- **Bewusst so gelassen:** `Composer` hält `Config` (Daten; Präzedenz in
  `overlay.rs`/`history.rs`, ein Settings-Interface wäre YAGNI); `apply` klont
  den ganzen Composer (einfacher, korrekter Rollback); `seed_footer` validiert
  am Ende (für `set_branch` nötig, doppelte Aufrufe in `new` entfernt).
- **Gate nach Fixes:** fmt, clippy `-D warnings`, `cargo test --quiet`
  (**510** Tests: Kern 248 + 3, TUI 212, Server 35 + 1 + 3 + 8), `npm run build`.

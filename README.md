# commitsmith

Terminal UI for writing and linting Conventional Commits. V2 in progress — see
`docs/superpowers/specs/` and `docs/analysis/`.

## Aufbau

Cargo-Workspace mit zwei Crates:

- `crates/commitsmith-core` — Domain (Regeln), Git-Adapter und die terminalfreien
  Application-Teile (Formularzustand, Listen, Fensterlogik, Effekte). Kennt weder
  `ratatui` noch `crossterm` noch `clap`; ein Architekturtest wacht darüber.
- `crates/commitsmith-tui` — die Tasten-Grammatik (`app`), die Darstellung (`ui`), die
  CLI und das Binary `commitsmith` (Composer + `check`).

Server und PWA folgen als eigene Crates bzw. unter `web/` (siehe
`docs/analysis/2026-12-26-commitsmith-server-client.md`).

## Bauen

```
cargo build
cargo test
cargo run -- --help
cargo run -- check --message "feat(api): add a thing"
```

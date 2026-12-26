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

## Git-Alias

`git smith` startet das laufende Binary, ohne PATH-Eintrag und ohne
Administratorrechte — der Alias steht in der eigenen globalen Git-Konfiguration:

```
commitsmith alias            # git smith -> <Pfad zum Binary>
commitsmith alias cs         # eigener Name
commitsmith alias --remove   # wieder entfernen
```

## Releases

Ein Tag `vX.Y.Z` (muss zur Version in `Cargo.toml` passen) startet den
Release-Workflow: erst läuft der Gate auf Linux und Windows, dann werden drei
Pakete gebaut, das Binary darin auf dem jeweiligen Runner gestartet und
geprüft, und alles mit `SHA256SUMS` veröffentlicht:

- `commitsmith-<version>-x86_64-unknown-linux-gnu.tar.gz` (braucht aktuelles glibc)
- `commitsmith-<version>-x86_64-unknown-linux-musl.tar.gz` (statisch, läuft überall)
- `commitsmith-<version>-x86_64-pc-windows-msvc.zip`

Jedes Paket enthält das Binary, README und LICENSE. Ein manueller Lauf
(`workflow_dispatch` mit Tag-Eingabe) baut und verpackt nur — er veröffentlicht
nichts. Entpacken, `sha256sum -c SHA256SUMS`, das Binary in ein eigenes
Verzeichnis auf dem `PATH` legen (`~/bin` bzw. `%USERPROFILE%\bin`): es gibt
keinen Installer und es braucht keine Administratorrechte.


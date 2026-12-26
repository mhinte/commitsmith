//! The domain layer carries the rules and never touches the terminal or the process:
//! no `ratatui`, no `crossterm`, no `std::fs`, no `std::process`, no `Command::new`.
//! The application layer under it is terminal-free as well, and the manifest does
//! not pull a terminal crate into the core.

#[test]
fn the_domain_layer_stays_pure() {
    for entry in std::fs::read_dir("src/domain").unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for banned in [
            "ratatui",
            "crossterm",
            "std::process",
            "std::fs",
            "Command::new",
        ] {
            assert!(!text.contains(banned), "{} names {banned}", path.display());
        }
    }
}

#[test]
fn the_core_manifest_names_no_terminal_crates() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    for banned in ["ratatui", "crossterm", "clap"] {
        assert!(
            !manifest.contains(banned),
            "the core manifest names {banned}"
        );
    }
}

#[test]
fn the_application_layer_stays_terminal_free() {
    for entry in std::fs::read_dir("src/application").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for banned in ["ratatui", "crossterm"] {
            assert!(!text.contains(banned), "{} names {banned}", path.display());
        }
    }
}

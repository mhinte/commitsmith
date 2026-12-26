//! The domain layer carries the rules and never touches the terminal or the process:
//! no `ratatui`, no `crossterm`, no `std::fs`, no `std::process`, no `Command::new`.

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

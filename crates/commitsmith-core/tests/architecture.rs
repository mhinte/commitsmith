//! The core carries the rules and stays free of the terminal: no `ratatui`, no
//! `crossterm`, no `clap`. The domain never touches the process either: no
//! `std::process`, no `std::fs`, no `Command::new`; the application parts under
//! it hold state and windows, nothing that draws.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`, relative to this crate.
fn sources(dir: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir), &mut out);
    out
}

fn assert_clean(dir: &str, banned: &[&str]) {
    let files = sources(dir);
    assert!(!files.is_empty(), "{dir} has no sources to check");
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        for word in banned {
            assert!(!text.contains(word), "{} names {word}", path.display());
        }
    }
}

#[test]
fn the_domain_layer_stays_pure() {
    assert_clean(
        "src/domain",
        &[
            "ratatui",
            "crossterm",
            "std::process",
            "std::fs",
            "Command::new",
        ],
    );
}

#[test]
fn the_application_layer_stays_terminal_free() {
    assert_clean("src/application", &["ratatui", "crossterm"]);
}

#[test]
fn the_core_manifest_names_no_terminal_crates() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    // Comments may talk about what is banned here; only the declarations count.
    let declarations: Vec<&str> = manifest
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .collect();
    for banned in ["ratatui", "crossterm", "clap"] {
        assert!(
            !declarations.iter().any(|line| line.contains(banned)),
            "the core manifest names {banned}"
        );
    }
}

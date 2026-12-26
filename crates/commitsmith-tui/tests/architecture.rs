//! The key grammar is the TUI's own layer and takes its own `Key`: nothing in
//! `src/app` names a terminal crate.

use std::path::PathBuf;

#[test]
fn the_app_layer_takes_no_terminal_types() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app");
    let mut files = Vec::new();
    let mut pending = vec![root.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    assert!(!files.is_empty(), "src/app has no sources to check");
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        for banned in ["ratatui", "crossterm", "clap"] {
            assert!(!text.contains(banned), "{} names {banned}", path.display());
        }
    }
}

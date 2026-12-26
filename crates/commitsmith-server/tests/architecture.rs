//! The server is a client of the core, never a second copy of the TUI: no
//! terminal crates in its manifest, and the core stays free of the server's
//! HTTP stack. The server also never pushes, pulls or fetches.

use std::path::{Path, PathBuf};

fn declarations(manifest: &str) -> Vec<&str> {
    manifest
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .collect()
}

fn manifest_of(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name)
        .join("Cargo.toml");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn sources() -> Vec<PathBuf> {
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
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

#[test]
fn the_server_manifest_names_no_terminal_crates() {
    let manifest = manifest_of("commitsmith-server");
    for banned in ["ratatui", "crossterm"] {
        assert!(
            !declarations(&manifest)
                .iter()
                .any(|line| line.contains(banned)),
            "the server manifest names {banned}"
        );
    }
}

#[test]
fn the_core_manifest_stays_free_of_the_http_stack() {
    let manifest = manifest_of("commitsmith-core");
    for banned in ["axum", "tokio", "tower", "hyper"] {
        assert!(
            !declarations(&manifest)
                .iter()
                .any(|line| line.contains(banned)),
            "the core manifest names {banned}"
        );
    }
}

#[test]
fn the_server_never_pushes_pulls_or_fetches() {
    for path in sources() {
        let text = std::fs::read_to_string(&path).unwrap();
        // Tests may name what the parser refuses (`"action": "push"`); only the
        // production code must stay free of them.
        let production = text.split("\n#[cfg(test)]").next().unwrap_or(&text);
        for banned in [
            "\"push\"",
            "\"pull\"",
            "\"fetch\"",
            "git push",
            "git pull",
            "git fetch",
        ] {
            assert!(
                !production.contains(banned),
                "{} names {banned}",
                path.display()
            );
        }
    }
}

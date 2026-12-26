//! What the binary promises on the command line.

#[test]
fn the_help_names_the_commit_flag() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_commitsmith"))
        .arg("--help")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(text.contains("--commit"), "{text}");
    assert!(text.contains("-c"), "{text}");
}

#[test]
fn the_version_prints_the_crate_version() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_commitsmith"))
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        text.trim(),
        format!("commitsmith {}", env!("CARGO_PKG_VERSION"))
    );
}

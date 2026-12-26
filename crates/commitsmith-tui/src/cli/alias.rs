//! `commitsmith alias [NAME]`: makes `git smith` start this binary.
//!
//! The alias name has to be a git config key: a lower-case letter first, then
//! lower-case letters, digits and dashes. Anything else is refused before git
//! sees it.

use std::path::Path;
use std::process::ExitCode;

use commitsmith_core::infrastructure::git;

/// The name V1 used and the docs suggest.
pub const DEFAULT_NAME: &str = "smith";

/// Sets or removes the alias. `binary` is what `git <name>` will start —
/// normally the path of the running executable.
pub fn run(name: Option<&str>, remove: bool, binary: &Path) -> ExitCode {
    let name = name.map(str::trim).unwrap_or(DEFAULT_NAME);
    if let Err(reason) = check_name(name) {
        eprintln!("commitsmith: {reason}");
        return ExitCode::FAILURE;
    }
    if remove {
        return remove_alias(name);
    }
    let path = binary.to_string_lossy();
    match git::set_alias(name, &path) {
        Ok(()) => {
            println!("git {name} -> {path}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("commitsmith: the alias was not set: {}", error.reason());
            ExitCode::FAILURE
        }
    }
}

fn remove_alias(name: &str) -> ExitCode {
    match git::remove_alias_in(name, None) {
        Ok(()) => {
            println!("removed git {name}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("commitsmith: the alias was not removed: {}", error.reason());
            ExitCode::FAILURE
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let valid = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not an alias name: a lower-case letter first, then lower-case letters, digits and dashes"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::check_name;

    #[test]
    fn alias_names_are_plain_lowercase_keys() {
        assert!(check_name("smith").is_ok());
        assert!(check_name("commitsmith").is_ok());
        assert!(check_name("cs-2").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("Smith").is_err());
        assert!(check_name("a b").is_err());
        assert!(check_name("a.b").is_err());
        assert!(check_name("-x").is_err());
        assert!(check_name("2foo").is_err(), "a digit cannot lead a key");
    }
}

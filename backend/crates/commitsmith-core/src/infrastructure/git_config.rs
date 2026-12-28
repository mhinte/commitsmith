//! The user's Git identity: what commits are signed with, read from git's own
//! config, and written only to the global file.

use std::path::Path;

use crate::domain::errors::GitError;
use crate::infrastructure::process;

/// Effective Git identity and where each half came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitConfig {
    /// Effective `user.name` (local overrides global).
    pub name: String,
    /// Effective `user.email` (local overrides global).
    pub email: String,
    /// `local`, `global` or `unset`.
    pub name_source: String,
    pub email_source: String,
    /// The repository-local values, empty when unset.
    pub local_name: String,
    pub local_email: String,
    /// Path of the global config file, empty when it cannot be determined.
    pub global_path: String,
}

/// Reads the effective Git identity. `root` is the open repository, whose local
/// config overrides the global one for `name`/`email` and fills `local_*`.
pub fn git_config_read(root: Option<&Path>) -> GitConfig {
    git_config_read_with(root, None)
}

/// Same as [`git_config_read`], with an explicit global config file (used by
/// tests instead of the machine's `~/.gitconfig`).
pub fn git_config_read_with(root: Option<&Path>, global_config: Option<&Path>) -> GitConfig {
    let global_text = global_config.map(|path| path.display().to_string());
    let env: Vec<(&str, &str)> = match global_text.as_deref() {
        Some(path) => vec![("GIT_CONFIG_GLOBAL", path)],
        None => Vec::new(),
    };
    let local_name = root
        .and_then(|root| local_value(root, "user.name"))
        .unwrap_or_default();
    let local_email = root
        .and_then(|root| local_value(root, "user.email"))
        .unwrap_or_default();
    let global_name = global_value(&env, "user.name").unwrap_or_default();
    let global_email = global_value(&env, "user.email").unwrap_or_default();

    let (name, name_source) = if !local_name.is_empty() {
        (local_name.clone(), "local")
    } else if !global_name.is_empty() {
        (global_name, "global")
    } else {
        (String::new(), "unset")
    };
    let (email, email_source) = if !local_email.is_empty() {
        (local_email.clone(), "local")
    } else if !global_email.is_empty() {
        (global_email, "global")
    } else {
        (String::new(), "unset")
    };

    GitConfig {
        name,
        email,
        name_source: name_source.to_string(),
        email_source: email_source.to_string(),
        local_name,
        local_email,
        global_path: global_config_path(&env),
    }
}

/// Writes the given keys to the global Git config. Missing keys are left alone;
/// empty values and values containing a line break are refused before anything
/// is written.
pub fn git_config_write_global(name: Option<&str>, email: Option<&str>) -> Result<(), GitError> {
    git_config_write_global_with(name, email, None)
}

/// Same as [`git_config_write_global`], with an explicit global config file
/// (used by tests).
pub fn git_config_write_global_with(
    name: Option<&str>,
    email: Option<&str>,
    global_config: Option<&Path>,
) -> Result<(), GitError> {
    let name = name.map(clean_value).transpose()?;
    let email = email.map(clean_value).transpose()?;
    if name.is_none() && email.is_none() {
        return Ok(());
    }
    let global_text = global_config.map(|path| path.display().to_string());
    let env: Vec<(&str, &str)> = match global_text.as_deref() {
        Some(path) => vec![("GIT_CONFIG_GLOBAL", path)],
        None => Vec::new(),
    };
    for (key, value) in [("user.name", name), ("user.email", email)] {
        let Some(value) = value else { continue };
        let output = process::run(None, &["config", "--global", key, &value], &env)?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let said = if said.is_empty() {
                String::from_utf8_lossy(&output.stdout).trim().to_string()
            } else {
                said
            };
            return Err(GitError::remote(
                "git config",
                if said.is_empty() {
                    "git config failed".to_string()
                } else {
                    said
                },
            ));
        }
    }
    Ok(())
}

fn clean_value(value: &str) -> Result<String, GitError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(GitError::invalid_state("git identity must not be empty"));
    }
    if trimmed.contains(['\n', '\r']) {
        return Err(GitError::invalid_state(
            "git identity must not contain a line break",
        ));
    }
    Ok(trimmed.to_string())
}

fn local_value(root: &Path, key: &str) -> Option<String> {
    // Not every open path is inside a repository yet (a scratch dir in tests);
    // git simply fails there and the value stays unset.
    let output = process::run(Some(root), &["config", "--local", "--get", key], &[]).ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn global_value(env: &[(&str, &str)], key: &str) -> Option<String> {
    let output = process::run(None, &["config", "--global", "--get", key], env).ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// git may quote an origin path in C style (e.g. a Windows path with
/// backslashes). Strip the quotes and undo `\\`/`\"` so it is a usable path.
fn unquote_origin(text: &str) -> String {
    let Some(inner) = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return text.to_string();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn global_config_path(env: &[(&str, &str)]) -> String {
    let Ok(output) = process::run(
        None,
        &["config", "--global", "--list", "--show-origin"],
        env,
    ) else {
        return String::new();
    };
    if !output.status.success() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let Some((origin, _)) = line.split_once('\t') else {
            continue;
        };
        let raw = origin.trim();
        let path = raw.strip_prefix("file:").unwrap_or(raw);
        let path = unquote_origin(path);
        if !path.is_empty() {
            return path;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::{git_config_read_with, git_config_write_global_with, unquote_origin};
    use crate::domain::errors::GitError;
    use crate::infrastructure::process::git;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-gitconfig-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unset_global_and_local_report_unset_without_inventing_values() {
        let dir = scratch("unset");
        let global = dir.join("global.gitconfig");
        let config = git_config_read_with(None, Some(&global));
        assert_eq!(config.name, "");
        assert_eq!(config.email, "");
        assert_eq!(config.name_source, "unset");
        assert_eq!(config.email_source, "unset");
        assert_eq!(config.local_name, "");
        assert_eq!(config.local_email, "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quoted_origin_paths_are_unquoted() {
        assert_eq!(
            unquote_origin("\"C:\\\\Users\\\\runner\\\\global.gitconfig\""),
            "C:\\Users\\runner\\global.gitconfig"
        );
        assert_eq!(
            unquote_origin("C:/Users/runner/.gitconfig"),
            "C:/Users/runner/.gitconfig"
        );
    }

    #[test]
    fn global_values_are_effective_without_a_local_override() {
        let dir = scratch("global");
        let global = dir.join("global.gitconfig");
        git_config_write_global_with(Some("Marc Hinte"), Some("marc@example.com"), Some(&global))
            .unwrap();
        let config = git_config_read_with(None, Some(&global));
        assert_eq!(config.name, "Marc Hinte");
        assert_eq!(config.email, "marc@example.com");
        assert_eq!(config.name_source, "global");
        assert_eq!(config.email_source, "global");
        assert_eq!(config.local_name, "");
        assert_eq!(config.local_email, "");
        assert!(
            config.global_path.ends_with("global.gitconfig"),
            "global path was {:?}",
            config.global_path
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn local_values_override_global_and_are_reported_as_local() {
        let dir = scratch("local");
        let global = dir.join("global.gitconfig");
        git_config_write_global_with(
            Some("Global Name"),
            Some("global@example.com"),
            Some(&global),
        )
        .unwrap();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        git(&repo, &["config", "--local", "user.name", "Local Name"]).unwrap();
        git(
            &repo,
            &["config", "--local", "user.email", "local@example.com"],
        )
        .unwrap();
        let config = git_config_read_with(Some(&repo), Some(&global));
        assert_eq!(config.name, "Local Name");
        assert_eq!(config.email, "local@example.com");
        assert_eq!(config.name_source, "local");
        assert_eq!(config.email_source, "local");
        assert_eq!(config.local_name, "Local Name");
        assert_eq!(config.local_email, "local@example.com");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn writing_one_key_leaves_the_other_untouched() {
        let dir = scratch("partial");
        let global = dir.join("global.gitconfig");
        git_config_write_global_with(Some("Name"), Some("one@example.com"), Some(&global)).unwrap();
        git_config_write_global_with(None, Some("two@example.com"), Some(&global)).unwrap();
        let config = git_config_read_with(None, Some(&global));
        assert_eq!(config.name, "Name");
        assert_eq!(config.email, "two@example.com");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_values_are_refused_before_anything_is_written() {
        let dir = scratch("invalid");
        let global = dir.join("global.gitconfig");
        for value in ["", "   ", "a\nb", "a\r\nb"] {
            let error = git_config_write_global_with(Some(value), None, Some(&global))
                .expect_err("invalid name");
            assert!(matches!(error, GitError::InvalidState { .. }), "{error:?}");
        }
        assert!(
            !global.exists(),
            "a refused value must not create or change the global config"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

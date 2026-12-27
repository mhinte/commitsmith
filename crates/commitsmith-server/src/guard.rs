//! Who may reach the server: the bearer token and the Host allowlist.
//!
//! Loopback needs neither. A server bound beyond loopback must be started with
//! a token file, and only answers to `localhost`, IP literals and the host
//! names given with `--allowed-host` — a browser tricked by DNS rebinding
//! sends the attacker's name in `Host` and is refused.

use std::net::IpAddr;
use std::path::Path;

/// The checks the router applies. `open()` is the historical loopback mode.
#[derive(Debug, Clone, Default)]
pub struct Access {
    token: Option<String>,
    allowed_hosts: Vec<String>,
    check_hosts: bool,
}

impl Access {
    /// Local mode: no token, no Host check.
    pub fn open() -> Self {
        Self::default()
    }

    /// The checks for a binding at `bind`: beyond loopback the Host header is
    /// checked against `localhost`, IP literals and `allowed_hosts`.
    pub fn new(token: Option<String>, allowed_hosts: Vec<String>, bind: IpAddr) -> Self {
        Self {
            token: token.filter(|value| !value.is_empty()),
            allowed_hosts: allowed_hosts
                .into_iter()
                .map(|host| normalize_host(&host))
                .filter(|host| !host.is_empty())
                .collect(),
            check_hosts: !bind.is_loopback(),
        }
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    pub fn checks_hosts(&self) -> bool {
        self.check_hosts
    }

    /// True when the request may proceed past the token check.
    pub fn token_ok(&self, header: Option<&str>) -> bool {
        let Some(expected) = &self.token else {
            return true;
        };
        let Some(header) = header else {
            return false;
        };
        let Some((scheme, value)) = header.split_once(' ') else {
            return false;
        };
        scheme.eq_ignore_ascii_case("bearer")
            && same_secret(value.trim().as_bytes(), expected.as_bytes())
    }

    /// True when the `Host` header may reach a server with this access. Without
    /// a Host check (loopback binding) everything passes.
    pub fn host_ok(&self, host_header: Option<&str>) -> bool {
        if !self.check_hosts {
            return true;
        }
        let Some(raw) = host_header else {
            return false;
        };
        let host = normalize_host(raw);
        if host.is_empty() {
            return false;
        }
        if host == "localhost" || host.parse::<IpAddr>().is_ok() {
            return true;
        }
        self.allowed_hosts.iter().any(|allowed| allowed == &host)
    }
}

/// Lowercase host name without port: `UnRaid.LAN:8787` → `unraid.lan`,
/// `[::1]:8787` → `[::1]` (kept bracketed so it parses no longer as an IP —
/// the brackets are stripped below into the plain literal).
fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        // Bracketed IPv6 literal, optionally followed by `:port`.
        rest.split(']').next().unwrap_or(rest).to_string()
    } else if let Some((name, port)) = trimmed.rsplit_once(':') {
        if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) {
            name.to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        trimmed.to_string()
    };
    host.to_ascii_lowercase()
}

/// The token from `path`: one line, surrounding whitespace (the usual trailing
/// newline) trimmed. Empty files and tokens with inner whitespace are refused,
/// because a bearer token is a single header word.
pub fn read_token(path: &Path) -> Result<String, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read token file {}: {error}", path.display()))?;
    let token = raw.trim();
    if token.is_empty() {
        return Err(format!("token file {} is empty", path.display()));
    }
    if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!(
            "token file {} must hold one token without whitespace",
            path.display()
        ));
    }
    Ok(token.to_string())
}

/// Compares two secrets without returning early on the first differing byte.
/// The length comparison is allowed to show the length; the contents are not.
pub fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    if given.len() != expected.len() {
        return false;
    }
    given
        .iter()
        .zip(expected)
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::{Access, read_token, same_secret};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    fn lan(allowed: &[&str]) -> Access {
        Access::new(
            Some("s3cret".to_string()),
            allowed.iter().map(|host| host.to_string()).collect(),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        )
    }

    #[test]
    fn open_access_lets_everything_through() {
        let access = Access::open();
        assert!(!access.has_token());
        assert!(!access.checks_hosts());
        assert!(access.token_ok(None));
        assert!(access.token_ok(Some("Bearer anything")));
        assert!(access.host_ok(None));
        assert!(access.host_ok(Some("evil.example")));
    }

    #[test]
    fn a_token_is_a_single_bearer_word_case_insensitively() {
        let access = lan(&[]);
        assert!(access.has_token());
        assert!(!access.token_ok(None));
        assert!(!access.token_ok(Some("Bearer wrong")));
        assert!(!access.token_ok(Some("Basic s3cret")));
        assert!(!access.token_ok(Some("s3cret")));
        assert!(!access.token_ok(Some("Bearer ")));
        assert!(!access.token_ok(Some("Bearer s3cret again")));
        assert!(access.token_ok(Some("Bearer s3cret")));
        assert!(access.token_ok(Some("bearer s3cret")));
    }

    #[test]
    fn the_secret_comparison_compares_every_byte() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"ab"));
        assert!(same_secret(b"", b""));
    }

    #[test]
    fn a_loopback_binding_does_not_check_hosts() {
        let access = Access::new(None, Vec::new(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(!access.checks_hosts());
        assert!(access.host_ok(None));
        assert!(access.host_ok(Some("evil.example:8787")));
        let v6 = Access::new(None, Vec::new(), IpAddr::V6(Ipv6Addr::LOCALHOST));
        assert!(!v6.checks_hosts());
    }

    #[test]
    fn beyond_loopback_localhost_and_ip_literals_pass_and_names_only_when_allowed() {
        let access = lan(&["UnRaid.LAN"]);
        assert!(access.checks_hosts());
        assert!(access.host_ok(Some("localhost:8787")));
        assert!(access.host_ok(Some("LOCALHOST")));
        assert!(access.host_ok(Some("127.0.0.1:8787")));
        assert!(access.host_ok(Some("192.168.1.20:8787")));
        assert!(access.host_ok(Some("[::1]:8787")));
        assert!(access.host_ok(Some("unraid.lan:8787")));
        assert!(access.host_ok(Some("UNRAID.lan")));
        assert!(!access.host_ok(Some("evil.example")));
        assert!(!access.host_ok(Some("evil.example:8787")));
        assert!(!access.host_ok(Some("evil.example:notaport")));
        assert!(!access.host_ok(Some("")));
        assert!(!access.host_ok(Some(":8787")));
        assert!(!access.host_ok(None));
    }

    #[test]
    fn the_token_file_is_trimmed_and_empty_or_broken_files_are_refused() {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-guard-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good");
        std::fs::write(&good, "  tok-123\n").unwrap();
        assert_eq!(read_token(&good).unwrap(), "tok-123");

        let spaces = dir.join("spaces");
        std::fs::write(&spaces, "tok 123\n").unwrap();
        assert!(read_token(&spaces).unwrap_err().contains("whitespace"));

        let empty = dir.join("empty");
        std::fs::write(&empty, " \n").unwrap();
        assert!(read_token(&empty).unwrap_err().contains("empty"));

        let missing = dir.join("missing");
        assert!(read_token(&missing).unwrap_err().contains("cannot read"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

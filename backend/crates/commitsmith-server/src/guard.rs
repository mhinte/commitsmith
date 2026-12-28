//! Who may reach the server: the bearer token and the Host allowlist.
//!
//! Loopback needs neither. A server bound beyond loopback must be started with
//! a token file, and only answers to `localhost`, IP literals and the host
//! names given with `--allowed-host` — a browser tricked by DNS rebinding
//! sends the attacker's name in `Host` and is refused.

use std::net::IpAddr;
use std::path::Path;

/// The checks the router applies. `open()` is the historical loopback mode.
#[derive(Clone, Default)]
pub struct Access {
    token: Option<String>,
    allowed_hosts: Vec<String>,
    check_hosts: bool,
}

impl std::fmt::Debug for Access {
    /// Redacted: the token never shows up in a `{:?}`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access")
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("allowed_hosts", &self.allowed_hosts)
            .field("check_hosts", &self.check_hosts)
            .finish()
    }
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

/// Lowercase host name without port and without a trailing dot (`nas.lan.`):
/// `UnRaid.LAN:8787` → `unraid.lan`, `[::1]:8787` → `::1`. Anything that is
/// not a well-formed host — junk after a bracketed IPv6 literal, a missing
/// bracket, a non-numeric port suffix — normalizes to the empty string and is
/// refused by `host_ok`.
fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        // Bracketed IPv6 literal: only `[addr]` and `[addr]:port` are hosts.
        let Some((addr, tail)) = rest.split_once(']') else {
            return String::new();
        };
        let port_ok = tail.is_empty()
            || tail.strip_prefix(':').is_some_and(|port| {
                !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())
            });
        if !port_ok || addr.parse::<std::net::Ipv6Addr>().is_err() {
            return String::new();
        }
        addr.to_string()
    } else if let Some((name, port)) = trimmed.rsplit_once(':') {
        if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) {
            name.to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        trimmed.to_string()
    };
    host.trim().trim_end_matches('.').to_ascii_lowercase()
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
    // Only visible ASCII can travel in an HTTP header: a token with accented
    // letters or a byte-order mark would start fine and then refuse every
    // request.
    if let Some(bad) = token.chars().find(|c| !is_token_char(*c)) {
        return Err(format!(
            "token file {} must hold one token of visible ASCII (letters, digits, - . _ ~ + / =); found {bad:?}",
            path.display()
        ));
    }
    Ok(token.to_string())
}

/// The characters RFC 6750 allows in a bearer token.
fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~' | '+' | '/' | '=')
}

/// The access for a start: a binding beyond loopback needs a token file, and
/// the file must hold one visible-ASCII token. One place decides both.
pub fn for_binding(
    bind: IpAddr,
    token_file: Option<&Path>,
    allowed_hosts: &[String],
) -> Result<Access, String> {
    if !bind.is_loopback() && token_file.is_none() {
        return Err(format!(
            "binding {bind} is not loopback: pass --token-file <path> so remote clients can authenticate"
        ));
    }
    let token = match token_file {
        Some(path) => Some(read_token(path)?),
        None => None,
    };
    Ok(Access::new(token, allowed_hosts.to_vec(), bind))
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
    use super::{Access, for_binding, read_token, same_secret};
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
        assert!(
            access.host_ok(Some("unraid.lan.")),
            "a trailing dot is the same name"
        );
        assert!(!access.host_ok(Some("[::1]evil.example")));
        assert!(!access.host_ok(Some("[::1")));
        assert!(!access.host_ok(Some("[not-ip]:8787")));
        assert!(!access.host_ok(Some("")));
        assert!(!access.host_ok(Some(":8787")));
        assert!(!access.host_ok(None));
    }

    #[test]
    fn a_lan_binding_needs_a_token_file_and_loopback_starts_open() {
        assert!(
            for_binding(IpAddr::V4(Ipv4Addr::UNSPECIFIED), None, &[])
                .unwrap_err()
                .contains("--token-file")
        );
        assert!(for_binding(IpAddr::V6(Ipv6Addr::UNSPECIFIED), None, &[]).is_err());
        assert!(for_binding(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)), None, &[]).is_err());
        let open = for_binding(IpAddr::V4(Ipv4Addr::LOCALHOST), None, &[]).unwrap();
        assert!(!open.has_token());
        assert!(!open.checks_hosts());
        let open = for_binding(IpAddr::V6(Ipv6Addr::LOCALHOST), None, &[]).unwrap();
        assert!(!open.checks_hosts(), "::1 is loopback");
        let other_loopback =
            for_binding(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)), None, &[]).unwrap();
        assert!(!other_loopback.has_token());
    }

    #[test]
    fn the_debug_print_never_shows_the_token() {
        let text = format!("{:?}", lan(&[]));
        assert!(!text.contains("s3cret"), "{text}");
        assert!(text.contains("redacted"), "{text}");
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

        let umlaut = dir.join("umlaut");
        std::fs::write(&umlaut, "tök-ü\n").unwrap();
        assert!(read_token(&umlaut).unwrap_err().contains("visible ASCII"));

        let bom = dir.join("bom");
        std::fs::write(&bom, "\u{feff}abc\n").unwrap();
        assert!(read_token(&bom).unwrap_err().contains("visible ASCII"));

        let allowed = dir.join("allowed");
        std::fs::write(&allowed, "Ab-._~+/=9\n").unwrap();
        assert_eq!(read_token(&allowed).unwrap(), "Ab-._~+/=9");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

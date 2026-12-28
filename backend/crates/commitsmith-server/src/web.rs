//! Where the built PWA lives and how `/` maps request paths to files.

use std::path::{Path, PathBuf};

/// The directory holding the built PWA: the explicit flag wins, then `web`
/// next to the binary (that is how a release package ships it), then
/// `frontend/dist` under the working directory (that is a checkout). A
/// directory counts only when it has an `index.html`.
pub fn web_dir(flag: Option<&Path>, exe_dir: Option<&Path>, cwd: &Path) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = match flag {
        Some(flag) => vec![flag.to_path_buf()],
        None => {
            let mut list = Vec::new();
            if let Some(dir) = exe_dir {
                list.push(dir.join("web"));
            }
            list.push(cwd.join("frontend/dist"));
            list
        }
    };
    candidates
        .into_iter()
        .find(|dir| dir.join("index.html").is_file())
}

/// The file a request path names inside `dir`, or the SPA entry when the path
/// names no file. `None` when the path tries to leave `dir` or names a missing
/// asset — a missing `.js` must stay a 404, not become the HTML entry.
pub fn file_for(dir: &Path, request_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(request_path);
    let relative = decoded.trim_start_matches('/');
    let mut safe = PathBuf::new();
    for part in relative.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if !is_plain_name(part) {
            return None;
        }
        safe.push(part);
    }
    let candidate = if safe.as_os_str().is_empty() {
        dir.join("index.html")
    } else {
        dir.join(&safe)
    };
    if candidate.is_file() {
        return Some(candidate);
    }
    let last = safe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if last.contains('.') {
        return None;
    }
    let index = dir.join("index.html");
    index.is_file().then_some(index)
}

/// One path segment that cannot leave the directory on any platform: no `..`,
/// no separators, drive colons or characters Windows refuses, and no Windows
/// device names (`CON`, `NUL`, `COM1`, …) — `C:/Users/…` would otherwise replace
/// the base directory on Windows when joined.
fn is_plain_name(part: &str) -> bool {
    if part == ".." || part.ends_with(' ') || part.ends_with('.') {
        return false;
    }
    if part
        .chars()
        .any(|c| matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control())
    {
        return false;
    }
    let device = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
    let numbered = (device.starts_with("COM") || device.starts_with("LPT"))
        && device.len() == 4
        && device.as_bytes()[3].is_ascii_digit();
    !(matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered)
}

/// The content type for a file, by its extension.
pub fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("txt") => "text/plain; charset=utf-8",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// `%XX` sequences to bytes; anything malformed stays as it is.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{content_type, file_for, percent_decode, web_dir};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "commitsmith-web-{name}-{}-{}",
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
    fn a_path_maps_to_its_file_or_the_entry_and_never_leaves_the_directory() {
        let dir = scratch("paths");
        std::fs::write(dir.join("index.html"), "entry").unwrap();
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("assets/app.js"), "js").unwrap();

        assert_eq!(file_for(&dir, "/"), Some(dir.join("index.html")));
        assert_eq!(
            file_for(&dir, "/assets/app.js"),
            Some(dir.join("assets/app.js"))
        );
        assert_eq!(
            file_for(&dir, "/history/whatever"),
            Some(dir.join("index.html")),
            "a client-side route falls back to the entry"
        );
        assert_eq!(
            file_for(&dir, "/assets/missing.js"),
            None,
            "a missing asset is not the entry"
        );
        assert_eq!(file_for(&dir, "/../Cargo.toml"), None);
        assert_eq!(file_for(&dir, "/assets/../../Cargo.toml"), None);
        assert_eq!(
            file_for(&dir, "/%2e%2e/Cargo.toml"),
            None,
            "an encoded dot-dot is decoded before the check"
        );
        assert_eq!(file_for(&dir, "/a%5cb"), None);
        // Windows: a drive prefix would replace the base directory on join.
        assert_eq!(file_for(&dir, "/C:/Windows/win.ini"), None);
        assert_eq!(file_for(&dir, "/C:/Users/someone/.ssh/id_rsa"), None);
        assert_eq!(file_for(&dir, "/c:secret"), None);
        // Windows device names and characters the file system refuses.
        assert_eq!(file_for(&dir, "/CON"), None);
        assert_eq!(file_for(&dir, "/nul.txt"), None);
        assert_eq!(file_for(&dir, "/com1"), None);
        assert_eq!(file_for(&dir, "/a*b"), None);
        assert_eq!(file_for(&dir, "/a."), None);
        assert_eq!(file_for(&dir, "/a "), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_directory_is_found_by_priority() {
        let base = scratch("dirs");
        let exe = base.join("bin");
        let cwd = base.join("checkout");
        let explicit = base.join("explicit");
        for dir in [&exe.join("web"), &cwd.join("frontend/dist"), &explicit] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(explicit.join("index.html"), "explicit").unwrap();
        // Without index.html a directory does not count.
        assert_eq!(web_dir(None, Some(&exe), &cwd), None);
        std::fs::write(exe.join("web/index.html"), "exe").unwrap();
        assert_eq!(web_dir(None, Some(&exe), &cwd), Some(exe.join("web")));
        assert_eq!(
            web_dir(Some(&explicit), Some(&exe), &cwd),
            Some(explicit.clone()),
            "the flag wins"
        );
        assert_eq!(
            web_dir(Some(&cwd), Some(&exe), &cwd),
            None,
            "an explicit flag is not a hint: no index, no directory"
        );
        std::fs::remove_file(exe.join("web/index.html")).unwrap();
        std::fs::write(cwd.join("frontend/dist/index.html"), "cwd").unwrap();
        assert_eq!(
            web_dir(None, Some(&exe), &cwd),
            Some(cwd.join("frontend/dist"))
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn extensions_pick_the_content_type() {
        assert_eq!(
            content_type(&PathBuf::from("a/index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(
            content_type(&PathBuf::from("assets/app-123.js")),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            content_type(&PathBuf::from("manifest.webmanifest")),
            "application/manifest+json"
        );
        assert_eq!(content_type(&PathBuf::from("x.svg")), "image/svg+xml");
        assert_eq!(
            content_type(&PathBuf::from("x.unknown")),
            "application/octet-stream"
        );
        assert_eq!(percent_decode("/a%20b/%2e%2e"), "/a b/..");
    }
}

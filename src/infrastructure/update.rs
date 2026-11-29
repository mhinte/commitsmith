//! Fetching a release: the only part of `commitsmith update` that touches the
//! network or the file system.
//!
//! Everything here talks to the endpoints the install script already uses, so a
//! corporate proxy that allows the curl installer allows this too. Nothing is
//! written until the checksum of the downloaded archive matches the published
//! one — a failed verification has to leave the running binary untouched.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::domain::release::SemVer;
use crate::domain::update::{Decision, Platform, checksum_for, decide};

const REPO: &str = "mhinte/commitsmith";

/// The release endpoint, overridable so tests never touch GitHub.
fn api_base() -> String {
    std::env::var("COMMITSMITH_API_BASE")
        .unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}"))
}

/// What the release listing said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Latest {
    pub tag: String,
}

/// Ask GitHub for the newest release tag.
///
/// The JSON is not parsed with a library: one string field out of a known
/// response does not justify a parser dependency, and `serde_json` is not in this
/// tree. The same `sed` approach the install script uses.
pub fn latest_tag() -> Result<Latest, String> {
    let url = format!("{}/releases/latest", api_base());
    let body = curl(&url)?;
    let tag = body
        .lines()
        .find_map(|line| {
            let rest = line.split("\"tag_name\"").nth(1)?;
            let rest = rest.split('"').nth(1)?;
            (!rest.is_empty()).then(|| rest.to_string())
        })
        .ok_or_else(|| format!("no tag_name in the answer from {url}"))?;
    Ok(Latest { tag })
}

fn curl(url: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args(["-fsSL", "-H", "Accept: application/vnd.github+json", url])
        .output()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(match stderr.is_empty() {
        true => format!("cannot read {url}"),
        false => format!("cannot read {url}: {stderr}"),
    })
}

/// Download an asset into `dir` and check it against `SHA256SUMS`.
pub fn download(version: &str, asset: &str, dir: &Path) -> Result<PathBuf, String> {
    let base = std::env::var("COMMITSMITH_URL_BASE")
        .unwrap_or_else(|_| format!("https://github.com/{REPO}/releases/download"));
    let sums = curl(&format!("{base}/v{version}/SHA256SUMS")).map_err(|error| {
        format!(
            "{error}\nthe release publishes no checksums, refusing to replace a binary unverified"
        )
    })?;
    let expected = checksum_for(&sums, asset)
        .ok_or_else(|| format!("SHA256SUMS has no line for {asset}"))?
        .to_string();

    let path = dir.join(asset);
    let output = Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&path)
        .arg(format!("{base}/v{version}/{asset}"))
        .output()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot download {asset}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let actual = sha256(&path)?;
    if actual != expected {
        return Err(format!(
            "checksum mismatch for {asset}\nexpected {expected:?}\ngot      {actual:?}"
        ));
    }
    Ok(path)
}

/// The hash of a file: `sha256sum`, `shasum -a 256` or Windows' `certutil`,
/// whichever this machine has.
///
/// Git for Windows brings the first two only when its `usr/bin` is on `PATH`,
/// which it is not in PowerShell — so `certutil` is not a luxury, it is the only
/// one a plain Windows install has.
fn sha256(path: &Path) -> Result<String, String> {
    let mut tried: Vec<String> = Vec::new();
    for program in ["sha256sum", "shasum", "certutil"] {
        let mut command = Command::new(program);
        match program {
            "shasum" => command.args(["-a", "256"]),
            // `certutil -hashfile <path> SHA256`
            "certutil" => command.args(["-hashfile"]),
            _ => &mut command,
        };
        command.arg(path);
        if program == "certutil" {
            command.arg("SHA256");
        }
        let Ok(output) = command.output() else {
            tried.push(format!("{program} not found"));
            continue;
        };
        if !output.status.success() {
            tried.push(format!("{program} failed"));
            continue;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        match first_hex64(&text) {
            Some(sum) => return Ok(sum),
            None => tried.push(format!("{program} printed no sha256")),
        }
    }
    Err(format!(
        "cannot compute a sha256 here ({})",
        tried.join(", ")
    ))
}

/// The first sha256 in a tool's output.
///
/// Not "the first word": `sha256sum` prints `hash  file`, `certutil` prints the
/// hash with spaces between the byte pairs, and a Windows shell can hand a value
/// over with a `\` in front. One rule that covers all three: the first run of 64
/// hex characters, on a token of its own or squeezed out of a line that holds
/// nothing else.
fn first_hex64(text: &str) -> Option<String> {
    if let Some(token) = text.split_whitespace().find(|token| {
        let token = token.trim_start_matches(|c: char| !c.is_ascii_hexdigit());
        token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit())
    }) {
        let token = token.trim_start_matches(|c: char| !c.is_ascii_hexdigit());
        return Some(token.to_ascii_lowercase());
    }
    text.lines().find_map(|line| {
        let squeezed: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        (squeezed.len() == 64 && squeezed.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| squeezed.to_ascii_lowercase())
    })
}

/// Unpack the archive and hand back the binary inside it.
pub fn unpack(
    archive: &Path,
    platform: Platform,
    version: &str,
    dir: &Path,
) -> Result<PathBuf, String> {
    let name = archive
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    // Windows ships no `unzip`. It does ship `tar` (bsdtar, which reads zip) and
    // PowerShell; Git brings `unzip` only if its `usr/bin` is on PATH. Try in
    // that order and take the first that works.
    let attempts = unpackers(&name, archive, dir);
    let mut failures: Vec<String> = Vec::new();
    let mut unpacked = false;
    for (program, args) in &attempts {
        match Command::new(program).args(args).status() {
            Ok(status) if status.success() => {
                unpacked = true;
                break;
            }
            Ok(_) => failures.push(format!("{program} failed")),
            Err(_) => failures.push(format!("{program} not found")),
        }
    }
    if !unpacked {
        return Err(format!("cannot unpack {name}: {}", failures.join(", ")));
    }
    let relative = platform
        .binary_in_archive(version)
        .ok_or_else(|| format!("no binary path known for {platform:?}"))?;
    let binary = dir.join(&relative);
    if !binary.is_file() {
        return Err(format!("the archive did not contain {relative}"));
    }
    Ok(binary)
}

/// Replace `target` with `new`.
///
/// The running binary cannot always be overwritten or renamed on Linux
/// (`ETXTBSY`: the kernel refuses to write a file it is executing), so the update
/// has two stages. The new binary is copied next to the target as
/// `<name>.staged`, its `--version` is checked, and then:
///
/// - normally the bytes are written over the target, which keeps the same inode
///   (a hard link or a shell's path cache still points at the right file);
/// - if the file is busy, a small detached shell waits for the lock to go and
///   does the same copy. The command returns immediately and says so.
///
/// Nothing half-written is ever left: a failed check removes the staged file and
/// the old binary stays exactly as it was.
pub fn replace(target: &Path, new: &Path) -> Result<(), String> {
    let staged = sibling(target, "staged");
    std::fs::copy(new, &staged)
        .map_err(|error| format!("cannot write {}: {error}", staged.display()))?;

    let check = Command::new(&staged).arg("--version").output();
    match check {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let _ = std::fs::remove_file(&staged);
            return Err(format!(
                "the downloaded binary does not run: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            return Err(format!(
                "cannot run the downloaded binary: {error}\nthe old one is unchanged"
            ));
        }
    }

    match std::fs::copy(&staged, target) {
        Ok(_) => {
            let _ = std::fs::remove_file(&staged);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
            // Stage the finishing step and leave: this process is the one holding
            // the lock, so it cannot wait for itself to exit.
            spawn_finisher(&staged, target)?;
            Ok(())
        }
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            Err(format!(
                "cannot write {}: {error}\nthe old one is unchanged",
                target.display()
            ))
        }
    }
}

/// True when an earlier update left work for a helper: the new binary is staged
/// and waiting for the running process to end.
pub fn is_pending(target: &Path) -> bool {
    sibling(target, "staged").exists()
}

/// `path` with its suffix replaced by `suffix`, in the same directory.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "commitsmith".to_string());
    let stem = name.split('.').next().unwrap_or(&name).to_string();
    path.with_file_name(format!("{stem}.{suffix}"))
}

/// Start the detached helper that finishes a busy update.
fn spawn_finisher(staged: &Path, target: &Path) -> Result<(), String> {
    // Copy to a temporary name and rename it into place: a rename is atomic, so
    // nobody ever executes a half-written binary, and unlike writing into the
    // file in place it does not fail with `ETXTBSY` while the file runs.
    let temp = sibling(target, "tmp");
    let script = format!(
        "i=0\n\
         while [ $i -lt 60 ]; do\n\
         \tif cp \"{staged}\" \"{temp}\" 2>/dev/null; then\n\
         \t\tif mv -f \"{temp}\" \"{target}\" 2>/dev/null; then\n\
         \t\t\trm -f \"{staged}\"\n\
         \t\t\texit 0\n\
         \t\tfi\n\
         \tfi\n\
         \ti=$((i+1))\n\
         \tsleep 1\n\
         done\n\
         rm -f \"{temp}\"\n\
         exit 1\n",
        staged = staged.display(),
        temp = temp.display(),
        target = target.display()
    );
    Command::new("sh")
        .args(["-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("cannot start the finishing step: {error}"))
}

/// The commands that can unpack this archive, most likely first.
///
/// `.tar.gz` is `tar` everywhere. `.zip` needs three candidates: `tar` (bsdtar
/// ships with Windows 10 and reads zip), PowerShell's `Expand-Archive` (every
/// Windows), and `unzip` (Linux and macOS).
fn unpackers(name: &str, archive: &Path, dir: &Path) -> Vec<(&'static str, Vec<String>)> {
    let archive = archive.display().to_string();
    let dir = dir.display().to_string();
    if name.ends_with(".zip") {
        vec![
            (
                "tar",
                vec![
                    "-xf".to_string(),
                    archive.clone(),
                    "-C".to_string(),
                    dir.clone(),
                ],
            ),
            (
                "powershell",
                vec![
                    "-NoProfile".to_string(),
                    "-Command".to_string(),
                    format!(
                        "Expand-Archive -LiteralPath '{archive}' -DestinationPath '{dir}' -Force"
                    ),
                ],
            ),
            (
                "unzip",
                vec![
                    "-q".to_string(),
                    "-o".to_string(),
                    archive,
                    "-d".to_string(),
                    dir,
                ],
            ),
        ]
    } else {
        vec![(
            "tar",
            vec!["-xzf".to_string(), archive, "-C".to_string(), dir],
        )]
    }
}

/// The version the given binary reports, if it can be run.
pub fn version_of(binary: &Path) -> Option<SemVer> {
    let output = Command::new(binary).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.split_whitespace().last()?;
    SemVer::parse(version)
}

/// Everything `commitsmith update` does, in one place so `main` stays thin.
pub enum Outcome {
    UpToDate(String),
    Updated { from: String, to: String },
}

pub fn run(check_only: bool) -> Result<Outcome, String> {
    let platform =
        Platform::current().ok_or_else(|| format!("no release for {}", std::env::consts::OS))?;
    let ours = crate::domain::update::current();
    let latest = latest_tag()?;
    match decide(ours, &latest.tag) {
        Decision::Unreadable(tag) => {
            Err(format!("`{tag}` is not a version this build understands"))
        }
        Decision::UpToDate { current } => Ok(Outcome::UpToDate(current)),
        Decision::Newer { latest } => {
            if check_only {
                return Ok(Outcome::Updated {
                    from: ours
                        .map(|version| {
                            format!("{}.{}.{}", version.major, version.minor, version.patch)
                        })
                        .unwrap_or_else(|| "?".to_string()),
                    to: latest,
                });
            }
            let target = std::env::current_exe()
                .map_err(|error| format!("cannot tell where this binary lives: {error}"))?;
            let dir =
                std::env::temp_dir().join(format!("commitsmith-update-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)
                .map_err(|error| format!("cannot use {}: {error}", dir.display()))?;

            let asset = platform.asset_name(&latest);
            let result = download(&latest, &asset, &dir)
                .and_then(|archive| unpack(&archive, platform, &latest, &dir))
                .and_then(|binary| replace(&target, &binary));
            let _ = std::fs::remove_dir_all(&dir);
            result?;
            Ok(Outcome::Updated {
                from: ours
                    .map(|version| format!("{}.{}.{}", version.major, version.minor, version.patch))
                    .unwrap_or_else(|| "?".to_string()),
                to: latest,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{first_hex64, unpackers};
    use std::path::Path;

    const SUM: &str = "c316caa6479076b6e308ade3dd957f0b16fecd7b4a2357e9fa380840f290fcda";

    #[test]
    fn gnu_sha256sum_output_is_read() {
        assert_eq!(
            first_hex64(&format!(
                "{SUM}  commitsmith-0.32.4-x86_64-unknown-linux-musl.tar.gz"
            )),
            Some(SUM.to_string())
        );
    }

    #[test]
    fn certutil_output_is_read() {
        // Byte pairs, one line, a label above and a note below.
        let spaced: Vec<String> = SUM
            .as_bytes()
            .chunks(2)
            .map(|pair| String::from_utf8_lossy(pair).to_string())
            .collect();
        let text = format!(
            "SHA256 hash of file C:\\tmp\\x.zip:\n{}\nCertUtil: -hashfile command completed successfully.\n",
            spaced.join(" ")
        );
        assert_eq!(first_hex64(&text), Some(SUM.to_string()));
    }

    #[test]
    fn a_stray_prefix_does_not_hide_the_hash() {
        assert_eq!(
            first_hex64(&format!("\\{SUM}  file")),
            Some(SUM.to_string())
        );
    }

    #[test]
    fn output_without_a_hash_is_not_mistaken_for_one() {
        assert_eq!(first_hex64("CertUtil: -hashfile command failed"), None);
        assert_eq!(first_hex64(""), None);
    }

    /// Windows has no `unzip`; the plan has to know that.
    #[test]
    fn a_zip_is_unpacked_with_what_windows_has() {
        let plan = unpackers("x.zip", Path::new("a.zip"), Path::new("out"));
        let programs: Vec<&str> = plan.iter().map(|(program, _)| *program).collect();
        assert_eq!(programs, ["tar", "powershell", "unzip"], "{programs:?}");
    }

    #[test]
    fn a_tarball_uses_tar_alone() {
        let plan = unpackers("x.tar.gz", Path::new("a.tgz"), Path::new("out"));
        assert_eq!(plan.len(), 1, "{plan:?}");
        assert_eq!(plan[0].0, "tar");
    }
}

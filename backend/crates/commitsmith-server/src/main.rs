//! `commitsmith-server`: serve the action protocol; loopback by default, LAN
//! only with a bearer token (`--host` beyond loopback refuses to start without
//! `--token-file`).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use commitsmith_core::infrastructure::config::Config;
use commitsmith_server::browse::BrowseRoots;
use commitsmith_server::guard;
use commitsmith_server::repos::AllowList;
use commitsmith_server::session::SessionManager;
use commitsmith_server::shared;

/// The port of the first version; the binary binds `127.0.0.1` unless `--host` says otherwise.
pub const DEFAULT_PORT: u16 = 8787;

#[derive(Debug, Parser)]
#[command(
    name = "commitsmith-server",
    version,
    about = "Local HTTP action protocol over the commitsmith core"
)]
struct Cli {
    /// Address to bind; anything beyond loopback needs --token-file
    #[arg(long, default_value = "127.0.0.1")]
    host: IpAddr,
    /// Port to bind
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,
    /// Repository to open at start; it is added to the allowlist
    #[arg(long)]
    repo: Option<PathBuf>,
    /// Comma-separated allowlist for this run, overriding `repos` in the config
    #[arg(long)]
    repos: Option<String>,
    /// Directory with the built PWA (default: `web` next to the binary, else `frontend/dist`)
    #[arg(long)]
    web_dir: Option<PathBuf>,
    /// File holding the bearer token (one line); required when binding beyond loopback
    #[arg(long)]
    token_file: Option<PathBuf>,
    /// Host name clients send in the Host header when bound beyond loopback (repeatable)
    #[arg(long = "allowed-host")]
    allowed_hosts: Vec<String>,
    /// Directory the web dialog may browse and open repos from (repeatable);
    /// without it the home directory is the single root
    #[arg(long = "browse-root")]
    browse_roots: Vec<PathBuf>,
}

/// The default browse root: the home directory, when one is known.
fn home_roots() -> Vec<PathBuf> {
    commitsmith_server::repos::home().into_iter().collect()
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let access = match guard::for_binding(cli.host, cli.token_file.as_deref(), &cli.allowed_hosts) {
        Ok(access) => access,
        Err(message) => {
            eprintln!("commitsmith-server: {message}");
            return ExitCode::from(2);
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (loaded, _warnings) = Config::load(&cwd);
    let mut raw: Vec<String> = match &cli.repos {
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_string)
            .collect(),
        None => loaded.repos.clone(),
    };
    if let Some(repo) = &cli.repo {
        raw.push(repo.display().to_string());
    }
    let roots = if cli.browse_roots.is_empty() {
        BrowseRoots::new(&home_roots())
    } else {
        BrowseRoots::new(&cli.browse_roots)
    };
    let lock = commitsmith_server::repos::startup_repos_lock(
        cli.repos.is_some(),
        loaded.project_sets("repos"),
    );
    let mut manager = SessionManager::new(AllowList::new(&raw))
        .with_roots(roots)
        .with_working_dir(cwd.clone());
    if let Some(reason) = lock {
        manager = manager.with_repos_lock(reason);
    }
    if let Some(repo) = &cli.repo {
        if let Err(failure) = manager.open(repo) {
            eprintln!(
                "commitsmith-server: {}: {}",
                repo.display(),
                failure.message()
            );
            return ExitCode::from(2);
        }
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(std::path::Path::to_path_buf));
    let web = commitsmith_server::web::web_dir(cli.web_dir.as_deref(), exe_dir.as_deref(), &cwd);
    if let Some(flag) = &cli.web_dir {
        if web.is_none() {
            eprintln!(
                "commitsmith-server: no index.html in {} — serving the API only",
                flag.display()
            );
        }
    }
    let address = SocketAddr::new(cli.host, cli.port);
    let mut security = String::new();
    if access.has_token() {
        security.push_str("; bearer token required");
    }
    if access.checks_hosts() {
        security.push_str("; host check on");
    }
    if !manager.roots().is_empty() {
        let roots: Vec<String> = manager
            .roots()
            .roots()
            .iter()
            .map(|root| root.display().to_string())
            .collect();
        security.push_str(&format!("; browse: {}", roots.join(", ")));
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("commitsmith-server: cannot start the runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(async move {
        let listener = match tokio::net::TcpListener::bind(address).await {
            Ok(listener) => listener,
            Err(error) => {
                eprintln!("commitsmith-server: cannot bind {address}: {error}");
                return ExitCode::FAILURE;
            }
        };
        let shown = listener.local_addr().unwrap_or(address);
        match &web {
            Some(dir) => println!(
                "commitsmith-server {} listening on http://{shown} (web: {}{security})",
                env!("CARGO_PKG_VERSION"),
                dir.display()
            ),
            None => println!(
                "commitsmith-server {} listening on http://{shown} (API only, no web directory{security})",
                env!("CARGO_PKG_VERSION")
            ),
        }
        match axum::serve(
            listener,
            commitsmith_server::router_with_access(shared(manager), web, &access),
        )
        .await
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("commitsmith-server: {error}");
                ExitCode::FAILURE
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clap::Parser;

    use super::{Cli, DEFAULT_PORT};
    use std::net::{IpAddr, Ipv4Addr};
    use std::path::Path;

    #[test]
    fn the_flags_parse_and_the_port_defaults_to_eight_seven_eight_seven() {
        let cli = Cli::try_parse_from(["commitsmith-server"]).unwrap();
        assert_eq!(cli.port, DEFAULT_PORT);
        assert!(cli.repo.is_none());
        assert!(cli.repos.is_none());
        let cli = Cli::try_parse_from([
            "commitsmith-server",
            "--port",
            "9000",
            "--repos",
            "a,b",
            "--repo",
            "c",
        ])
        .unwrap();
        assert_eq!(cli.port, 9000);
        assert_eq!(cli.repos.as_deref(), Some("a,b"));
        assert_eq!(cli.repo, Some(PathBuf::from("c")));
        let cli = Cli::try_parse_from(["commitsmith-server", "--web-dir", "dist"]).unwrap();
        assert_eq!(cli.web_dir, Some(PathBuf::from("dist")));
        assert!(
            Cli::try_parse_from(["commitsmith-server"])
                .unwrap()
                .web_dir
                .is_none()
        );
        assert!(Cli::try_parse_from(["commitsmith-server", "--port", "http"]).is_err());
    }

    #[test]
    fn the_default_browse_root_is_the_home_directory() {
        let expected: Vec<PathBuf> = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .into_iter()
            .collect();
        assert_eq!(super::home_roots(), expected);
    }

    #[test]
    fn the_bind_address_defaults_to_loopback_and_lan_flags_parse() {
        let cli = Cli::try_parse_from(["commitsmith-server"]).unwrap();
        assert_eq!(cli.host, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(cli.token_file.is_none());
        assert!(cli.allowed_hosts.is_empty());
        let cli = Cli::try_parse_from([
            "commitsmith-server",
            "--host",
            "0.0.0.0",
            "--token-file",
            "tok",
            "--allowed-host",
            "nas.lan",
            "--allowed-host",
            "unraid.lan",
        ])
        .unwrap();
        assert_eq!(cli.host, IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        assert_eq!(cli.token_file.as_deref(), Some(Path::new("tok")));
        assert_eq!(cli.allowed_hosts, vec!["nas.lan", "unraid.lan"]);
        assert!(cli.browse_roots.is_empty());
        let cli = Cli::try_parse_from([
            "commitsmith-server",
            "--browse-root",
            "/srv",
            "--browse-root",
            "~/work",
        ])
        .unwrap();
        assert_eq!(
            cli.browse_roots,
            vec![PathBuf::from("/srv"), PathBuf::from("~/work")]
        );
        assert!(Cli::try_parse_from(["commitsmith-server", "--host", "nowhere"]).is_err());
    }
}

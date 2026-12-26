//! `commitsmith-server`: serve the action protocol on loopback.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use commitsmith_core::infrastructure::config::Config;
use commitsmith_server::repos::AllowList;
use commitsmith_server::session::SessionManager;
use commitsmith_server::shared;

/// The port of the first version; the binary always binds `127.0.0.1`.
pub const DEFAULT_PORT: u16 = 8787;

#[derive(Debug, Parser)]
#[command(
    name = "commitsmith-server",
    version,
    about = "Local HTTP action protocol over the commitsmith core"
)]
struct Cli {
    /// Port on 127.0.0.1
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,
    /// Repository to open at start; it is added to the allowlist
    #[arg(long)]
    repo: Option<PathBuf>,
    /// Comma-separated allowlist for this run, overriding `repos` in the config
    #[arg(long)]
    repos: Option<String>,
    /// Directory with the built PWA (default: `web` next to the binary, else `web/dist`)
    #[arg(long)]
    web_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut raw: Vec<String> = match &cli.repos {
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_string)
            .collect(),
        None => Config::load(&cwd).0.repos,
    };
    if let Some(repo) = &cli.repo {
        raw.push(repo.display().to_string());
    }
    let mut manager = SessionManager::new(AllowList::new(&raw));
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
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, cli.port));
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
                "commitsmith-server {} listening on http://{shown} (web: {})",
                env!("CARGO_PKG_VERSION"),
                dir.display()
            ),
            None => println!(
                "commitsmith-server {} listening on http://{shown} (API only, no web directory)",
                env!("CARGO_PKG_VERSION")
            ),
        }
        match axum::serve(
            listener,
            commitsmith_server::router_with_web(shared(manager), web),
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
        assert!(Cli::try_parse_from(["commitsmith-server", "--host", "0.0.0.0"]).is_err());
    }
}

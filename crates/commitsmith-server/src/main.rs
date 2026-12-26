//! `commitsmith-server`: serve the action protocol on loopback.

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;

use commitsmith_server::router;

/// The port of the first version; the binary always binds `127.0.0.1`.
pub const DEFAULT_PORT: u16 = 8787;

fn main() -> ExitCode {
    let port = match parse_port(std::env::args().skip(1)) {
        Ok(port) => port,
        Err(message) => {
            eprintln!("commitsmith-server: {message}");
            return ExitCode::from(2);
        }
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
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
        println!(
            "commitsmith-server {} listening on http://{address}",
            env!("CARGO_PKG_VERSION")
        );
        match axum::serve(listener, router()).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("commitsmith-server: {error}");
                ExitCode::FAILURE
            }
        }
    })
}

/// Reads `--port <n>`; anything else is an error so a typo never starts a
/// server on the wrong address.
fn parse_port<I: IntoIterator<Item = String>>(args: I) -> Result<u16, String> {
    let mut args = args.into_iter();
    let mut port = DEFAULT_PORT;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                let Some(value) = args.next() else {
                    return Err("--port needs a value".to_string());
                };
                port = value
                    .parse()
                    .map_err(|_| format!("`{value}` is not a port"))?;
            }
            "--help" | "-h" => {
                println!(
                    "commitsmith-server {}\n\nUsage: commitsmith-server [--port <n>]\n\nServes the action protocol on http://127.0.0.1:<n> (default {DEFAULT_PORT}).",
                    env!("CARGO_PKG_VERSION")
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_PORT, parse_port};

    #[test]
    fn the_port_defaults_to_eight_seven_eight_seven_and_can_be_set() {
        assert_eq!(parse_port(Vec::<String>::new()).unwrap(), DEFAULT_PORT);
        assert_eq!(
            parse_port(["--port".to_string(), "9000".to_string()]).unwrap(),
            9000
        );
        assert!(parse_port(["--port".to_string()]).is_err());
        assert!(parse_port(["--port".to_string(), "http".to_string()]).is_err());
        assert!(parse_port(["--host".to_string(), "0.0.0.0".to_string()]).is_err());
    }
}

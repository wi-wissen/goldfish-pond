//! Goldfish Pond: the optional server for Goldfish OS devices.
//!
//! One program, one subcommand per service; Docker Compose starts each
//! switched-on service as its own container from the same image.

mod cache;
mod config;
mod server;
mod wake;

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;

const DEFAULT_CONFIG: &str = "/etc/goldfish-pond/pond.json";

const USAGE: &str = "\
usage: pond <command> [pond.json]

commands:
  check        check the configuration and print what it switches on
  profiles     print the Docker Compose profiles of the switched-on services
  serve        run the core service (/.well-known/goldfish-pond) on port 8080
  wake         run the wake service on port 8081 (needs POND_WAKE_TOKEN)
  render-zot   print the configuration of the cache (zot) as JSON

The configuration is read from the given file, else from $POND_CONFIG,
else from /etc/goldfish-pond/pond.json.";

fn german() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .is_some_and(|s| s.starts_with("de"))
}

fn load(path: &str) -> Result<config::Config, ExitCode> {
    config::load(path).map_err(|error| {
        eprintln!("{}", error.text(german()));
        ExitCode::from(1)
    })
}

async fn listen(router: axum::Router, port: u16) -> ExitCode {
    let address = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    let listener = match tokio::net::TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("cannot listen on {address}: {error}");
            return ExitCode::from(1);
        }
    };
    eprintln!("listening on {address}");
    let shutdown = async {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    };
    match axum::serve(listener, router).with_graceful_shutdown(shutdown).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("server stopped: {error}");
            ExitCode::from(1)
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if matches!(command, "-h" | "--help" | "help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.len() > 2 || !["check", "profiles", "serve", "wake", "render-zot"].contains(&command) {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let path = args
        .get(1)
        .cloned()
        .or_else(|| std::env::var("POND_CONFIG").ok())
        .unwrap_or_else(|| DEFAULT_CONFIG.to_string());
    let config = match load(&path) {
        Ok(config) => config,
        Err(code) => return code,
    };
    match command {
        "check" => {
            let services: Vec<&str> = config.services.iter().map(String::as_str).collect();
            let list = if services.is_empty() { "-".to_string() } else { services.join(", ") };
            let tenants = config.tenants.join(", ");
            if german() {
                println!("{path}: in Ordnung. Ort: {}, Mandanten: {tenants}, Dienste: {list}", config.site.name());
            } else {
                println!("{path}: OK. Site: {}, tenants: {tenants}, services: {list}", config.site.name());
            }
            ExitCode::SUCCESS
        }
        "profiles" => {
            println!("{}", config.compose_profiles());
            ExitCode::SUCCESS
        }
        "render-zot" => {
            if !config.provides("cache") {
                eprintln!("the cache service is switched off in {path}");
                return ExitCode::from(1);
            }
            println!("{}", serde_json::to_string_pretty(&cache::zot_config(&config)).expect("JSON"));
            ExitCode::SUCCESS
        }
        "serve" => listen(server::router(Arc::new(config)), server::PORT).await,
        _ => {
            if !config.provides("wake") {
                eprintln!("the wake service is switched off in {path}");
                return ExitCode::from(1);
            }
            let token = std::env::var("POND_WAKE_TOKEN").unwrap_or_default();
            if token.len() < wake::MIN_TOKEN_LENGTH {
                eprintln!(
                    "POND_WAKE_TOKEN must be set to a random secret of at least {} characters, e.g. from `openssl rand -hex 32`",
                    wake::MIN_TOKEN_LENGTH
                );
                return ExitCode::from(1);
            }
            listen(wake::router(Arc::new(wake::WakeState { config, token })), wake::PORT).await
        }
    }
}

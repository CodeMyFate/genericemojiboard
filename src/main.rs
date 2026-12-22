pub mod cache;
mod cli;
pub mod client;
pub mod constants;
pub mod core;
pub mod database;
pub mod errors;
pub mod events;
pub mod interactions;
pub mod macros;
pub mod owner;
pub mod utils;

use std::process::ExitCode;

use tokio::main;
use tracing_subscriber::{EnvFilter, fmt};

use crate::client::{bot::StarboardBot, config::Config, runner::run};

fn init_tracing() {
    tracing::subscriber::set_global_default(
        fmt::Subscriber::builder()
            .with_env_filter(EnvFilter::from_default_env())
            .finish(),
    )
    .expect("Unable to set global tracing subscriber");
}

#[main]
async fn main() -> ExitCode {
    // Optional set avatar CLI, since the Discord Developer Portal just hates me.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some("--set-avatar".as_ref()) {
        let filename = args.next().and_then(|name| name.into_string().ok());
        let (Some(filename), None) = (filename.as_deref(), args.next()) else {
            eprintln!("Usage: starboard --set-avatar <filename.gif>");
            return ExitCode::FAILURE;
        };
        return cli::set_avatar_cli(filename).await;
    }

    init_tracing();

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };

    let bot = match StarboardBot::new(config).await {
        Ok(val) => val,
        Err(errors::StarboardError::Sqlx { source, .. }) => {
            // Configuration errors can contain credentials from the connection URL.
            match source {
                sqlx::Error::Configuration(_) => eprintln!(
                    "Invalid database configuration. Check SB_DATABASE_URL and password URL encoding."
                ),
                sqlx::Error::Database(err) => match err.code().as_deref() {
                    Some("28P01" | "28000") => eprintln!(
                        "PostgreSQL authentication failed. Check the user and password in SB_DATABASE_URL."
                    ),
                    Some("3D000") => eprintln!("Database in SB_DATABASE_URL does not exist."),
                    code => eprintln!(
                        "PostgreSQL startup failed (SQLSTATE {}).",
                        code.unwrap_or("unknown")
                    ),
                },
                sqlx::Error::Io(err) => eprintln!("PostgreSQL connection failed: {}", err.kind()),
                sqlx::Error::Tls(_) => eprintln!("PostgreSQL TLS negotiation failed."),
                sqlx::Error::PoolTimedOut => eprintln!(
                    "PostgreSQL connection timed out. Check the host and port in SB_DATABASE_URL."
                ),
                _ => eprintln!("Database startup failed."),
            }
            return ExitCode::FAILURE;
        }
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };

    tracing::info!("READY");

    run(bot).await;
    ExitCode::SUCCESS
}

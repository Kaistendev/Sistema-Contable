mod bootstrap;

use std::{env, error::Error, net::SocketAddr, time::Duration};

use accounting_api::{ApiState, router};
use accounting_infrastructure::PgStore;
use axum::serve;
use axum_server::{Handle, tls_rustls::RustlsConfig};
use clap::{Parser, Subcommand};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "accounting-api")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Migrate,
    Serve,
    BootstrapAdmin {
        #[arg(long)]
        organization_name: String,
        #[arg(long)]
        email: String,
        #[arg(long)]
        display_name: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let database_url = env::var("DATABASE_URL")?;
    let store = PgStore::connect(&database_url).await?;

    match Cli::parse().command {
        Command::Migrate => store.migrate().await?,
        Command::BootstrapAdmin {
            organization_name,
            email,
            display_name,
        } => {
            let password = rpassword::prompt_password("Initial administrator password: ")?;
            let confirmation = rpassword::prompt_password("Confirm password: ")?;
            if password != confirmation {
                return Err("The passwords do not match".into());
            }
            bootstrap::bootstrap_admin(
                store.pool(),
                &organization_name,
                &email,
                &display_name,
                &password,
            )
            .await?;
            println!("Organization and initial administrator created.");
        }
        Command::Serve => {
            let address: SocketAddr = env::var("API_BIND_ADDRESS")
                .unwrap_or_else(|_| "127.0.0.1:8080".to_owned())
                .parse()?;
            let app = router(ApiState::new(store.pool().clone()));
            let tls_files = tls_files(
                address,
                env::var("TLS_CERT_FILE").ok(),
                env::var("TLS_KEY_FILE").ok(),
            )
            .map_err(|message| std::io::Error::new(std::io::ErrorKind::InvalidInput, message))?;
            match tls_files {
                Some((certificate, private_key)) => {
                    let config = RustlsConfig::from_pem_file(certificate, private_key).await?;
                    let handle = Handle::new();
                    let shutdown_handle = handle.clone();
                    tokio::spawn(async move {
                        if let Err(error) = tokio::signal::ctrl_c().await {
                            tracing::error!(%error, "failed to listen for shutdown signal");
                        }
                        shutdown_handle.graceful_shutdown(Some(Duration::from_secs(30)));
                    });
                    tracing::info!(%address, "accounting API listening with TLS");
                    axum_server::bind_rustls(address, config)
                        .handle(handle)
                        .serve(app.into_make_service())
                        .await?;
                }
                None => {
                    let listener = TcpListener::bind(address).await?;
                    tracing::info!(%address, "accounting API listening on loopback without TLS");
                    serve(listener, app)
                        .with_graceful_shutdown(shutdown_signal())
                        .await?;
                }
            }
        }
    }

    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(%error, "failed to listen for shutdown signal");
    }
}

fn tls_files(
    address: SocketAddr,
    certificate: Option<String>,
    private_key: Option<String>,
) -> Result<Option<(String, String)>, &'static str> {
    match (certificate, private_key) {
        (Some(certificate), Some(private_key)) => Ok(Some((certificate, private_key))),
        (None, None) if address.ip().is_loopback() => Ok(None),
        (None, None) => {
            Err("TLS_CERT_FILE and TLS_KEY_FILE are required for non-loopback addresses")
        }
        _ => Err("TLS_CERT_FILE and TLS_KEY_FILE must be configured together"),
    }
}

#[cfg(test)]
mod tests {
    use super::tls_files;
    use std::net::SocketAddr;

    #[test]
    fn http_is_only_allowed_on_loopback_and_tls_files_must_be_paired() {
        let loopback: SocketAddr = "127.0.0.1:8080".parse().unwrap();
        let lan: SocketAddr = "0.0.0.0:8080".parse().unwrap();

        assert_eq!(tls_files(loopback, None, None), Ok(None));
        assert!(tls_files(lan, None, None).is_err());
        assert!(tls_files(loopback, Some("cert.pem".into()), None).is_err());
        assert_eq!(
            tls_files(lan, Some("cert.pem".into()), Some("key.pem".into())),
            Ok(Some(("cert.pem".into(), "key.pem".into())))
        );
    }
}

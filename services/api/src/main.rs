mod bootstrap;

use std::{env, error::Error, io, net::SocketAddr, time::Duration};

use accounting_api::{ApiState, router, validate_password};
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
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(dotenvy::Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err("Could not load .env. Check its permissions and ensure each non-empty line uses KEY=value syntax.".into());
        }
    }
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let command = Cli::parse().command;
    let database_url = env::var("DATABASE_URL").map_err(|_| {
        "DATABASE_URL is not set. Configure it in the repository-root .env file (see .env.example) or in the process environment."
    })?;
    let admin_database_url = env::var("DATABASE_ADMIN_URL").ok();
    PgStore::create_database_if_missing(&database_url, admin_database_url.as_deref()).await?;
    let store = PgStore::connect(&database_url).await?;
    store.migrate().await?;

    match command {
        Command::Migrate => {}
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
            seed_demo_if_enabled(store.pool()).await?;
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

async fn seed_demo_if_enabled(pool: &sqlx::PgPool) -> Result<(), Box<dyn Error>> {
    if !env::var("DEMO_SEED_DATA").is_ok_and(|value| value.eq_ignore_ascii_case("true")) {
        return Ok(());
    }
    if !env::var("APP_ENV").is_ok_and(|value| value.eq_ignore_ascii_case("development")) {
        return Err("DEMO_SEED_DATA requires APP_ENV=development".into());
    }

    let organization_name = env::var("DEMO_ORGANIZATION_NAME")
        .unwrap_or_else(|_| "Despacho de Demostración".to_owned());
    let company_name =
        env::var("DEMO_COMPANY_NAME").unwrap_or_else(|_| "Empresa de Prueba, C.A.".to_owned());
    let email = env::var("DEMO_ADMIN_EMAIL")?;
    let display_name =
        env::var("DEMO_ADMIN_NAME").unwrap_or_else(|_| "Administrador de demostración".to_owned());
    let password = env::var("DEMO_ADMIN_PASSWORD")?;
    if !validate_password(&password) {
        return Err("DEMO_ADMIN_PASSWORD must contain between 12 and 1024 characters when DEMO_SEED_DATA=true".into());
    }

    match bootstrap::seed_demo(
        pool,
        &organization_name,
        &email,
        &display_name,
        &password,
        &company_name,
    )
    .await
    {
        Ok(()) => tracing::info!("synthetic demonstration data created"),
        Err(bootstrap::BootstrapError::AlreadyInitialized) => {
            tracing::info!("demo seed skipped because the database is already initialized")
        }
        Err(error) => return Err(error.into()),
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

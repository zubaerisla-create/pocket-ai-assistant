use anyhow::Context;
use clap::{Parser, Subcommand};
use server::{app, config::Config, db, mail::Mailer, shutdown, state::AppState, telemetry};
use tokio::net::TcpListener;

#[derive(Parser)]
#[command(about = "AI assistant API server")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the HTTP server.
    Serve,
    /// Apply database migrations, then exit.
    Migrate,
    /// Print the OpenAPI document, then exit.
    Openapi,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Serve => serve().await,
        Command::Migrate => migrate().await,
        Command::Openapi => {
            println!("{}", server::openapi::document_json()?);
            Ok(())
        }
    }
}

async fn serve() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    telemetry::init(config.log_format)?;

    let pool = db::pool(&config)?;
    let mailer = Mailer::new(&config.mail, &config.app_name, &config.web.public_origin)?;
    mailer.check_in_background();
    let state = AppState::new(
        pool.clone(),
        config.web,
        mailer,
        &config.ai,
        &config.app_name,
    )?;
    let generation = state.generation.clone();
    let sweeper = tokio::spawn(generation.clone().sweep_forever());
    let router = app::router(state, config.request_timeout);
    let listener = TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("cannot listen on {}", config.bind_addr))?;

    tracing::info!(addr = %config.bind_addr, "server started");
    shutdown::serve_until_signal(listener, router, config.shutdown_grace).await?;
    sweeper.abort();
    generation.shutdown().await;
    pool.close().await;
    tracing::info!("server stopped");
    Ok(())
}

async fn migrate() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    telemetry::init(config.log_format)?;
    db::migrate(&db::pool(&config)?).await?;
    tracing::info!("migrations are up to date");
    Ok(())
}

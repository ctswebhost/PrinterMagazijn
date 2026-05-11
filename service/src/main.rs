// PrinterMagazijn — background Windows service.

mod listener;
mod printer;
mod state;
mod store;
mod rules;
mod ipc;
mod logging;
#[cfg(windows)] mod windows_service_runner;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    logging::init()?;
    tracing::info!("PrinterMagazijn service v{} starting", env!("CARGO_PKG_VERSION"));

    #[cfg(windows)]
    if std::env::args().any(|a| a == "--service") {
        return windows_service_runner::run();
    }

    run_foreground().await
}

pub async fn run_foreground() -> Result<()> {
    let shared_state = state::AppState::load().await?;

    let listener_handle = tokio::spawn(listener::run(shared_state.clone()));
    let ipc_handle      = tokio::spawn(ipc::serve(shared_state.clone()));

    tokio::select! {
        r = listener_handle => { r??; }
        r = ipc_handle      => { r??; }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("shutdown signal received");
        }
    }
    Ok(())
}

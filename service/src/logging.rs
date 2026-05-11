use anyhow::Result;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

pub fn init() -> Result<()> {
    let log_path = pm_shared::log_path();
    if let Some(dir) = log_path.parent() { std::fs::create_dir_all(dir).ok(); }

    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;

    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(fmt::layer().with_writer(std::io::stdout))
        .with(fmt::layer().with_writer(std::sync::Mutex::new(file)).with_ansi(false))
        .init();

    Ok(())
}

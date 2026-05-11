// Service-side application state. Job persistence lives in SQLite via
// `crate::store`. Live status + config live in memory and are broadcast
// to connected IPC clients via `events`.

use crate::store::{open, Store};
use anyhow::Result;
use pm_shared::{Config, IpcEvent, ServiceStatus};
use std::sync::Arc;
use tokio::sync::{RwLock, broadcast};

#[derive(Clone)]
pub struct AppState {
    pub inner:  Arc<RwLock<AppStateInner>>,
    pub events: broadcast::Sender<IpcEvent>,
    pub store:  Store,
}

pub struct AppStateInner {
    pub config: Config,
    pub status: ServiceStatus,
    pub paused: bool,
}

impl AppState {
    pub async fn load() -> Result<Self> {
        let config = load_config().unwrap_or_else(|_| seed_default_config());
        let db_path = pm_shared::log_path().with_file_name("printermagazijn.db");
        let store = open(db_path).await?;
        let (tx, _) = broadcast::channel(256);
        let inner = AppStateInner {
            config,
            status: ServiceStatus {
                connected: false,
                last_connect: None,
                last_print: None,
                printed_today: 0,
                last_error: None,
                printer_online: false,
            },
            paused: false,
        };
        Ok(Self {
            inner: Arc::new(RwLock::new(inner)),
            events: tx,
            store,
        })
    }

    pub fn emit(&self, ev: IpcEvent) {
        let _ = self.events.send(ev);
    }
}

fn load_config() -> Result<Config> {
    let path = pm_shared::config_path();
    let bytes = std::fs::read(&path)?;
    let cfg: Config = serde_json::from_slice(&bytes)?;
    Ok(cfg)
}

pub fn save_config(cfg: &Config) -> Result<()> {
    let path = pm_shared::config_path();
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let bytes = serde_json::to_vec_pretty(cfg)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

fn seed_default_config() -> Config {
    let mut cfg = Config::default();
    cfg.imap.host = "imap.strato.com".into();
    cfg.imap.port = 993;
    cfg.imap.secure = true;
    cfg.printer.paper = "A4".into();
    cfg.printer.color = "default".into();
    cfg.printer.duplex = "default".into();
    cfg.printer.scaling = "fit".into();
    cfg.app.auto_start = true;
    cfg.app.minimize_to_tray = true;
    cfg.notifications.on_error = true;
    cfg.notifications.on_connect = true;
    cfg.notifications.sound_print = true;
    cfg.notifications.sound_error = true;
    cfg.notifications.sound_name = "chime".into();
    cfg.notifications.volume = 60;
    cfg.notifications.quiet_from = "22:00".into();
    cfg.notifications.quiet_to = "07:00".into();
    cfg
}

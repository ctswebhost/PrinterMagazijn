// Shared types between the service and the tray app.
// They communicate over a local TCP socket on 127.0.0.1.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const IPC_HOST: &str = "127.0.0.1";
pub const IPC_PORT: u16 = 47823; // arbitrary unprivileged

/// On-disk configuration (also written by the tray UI Settings window)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    pub imap: ImapConfig,
    pub printer: PrinterConfig,
    pub app: AppConfig,
    pub notifications: NotificationConfig,
    pub rules: Vec<FilterRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub secure: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrinterConfig {
    pub name: String,
    pub paper: String,
    pub color: String,
    pub duplex: String,
    pub scaling: String,
    pub bin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub auto_start: bool,
    pub minimize_to_tray: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NotificationConfig {
    pub on_print: bool,
    pub on_error: bool,
    pub on_connect: bool,
    pub sound_print: bool,
    pub sound_error: bool,
    pub sound_name: String,
    pub volume: u8,
    pub quiet_hours_enabled: bool,
    pub quiet_from: String,
    pub quiet_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub conditions: Vec<RuleCondition>,
    pub action: RuleAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "field")]
pub enum RuleCondition {
    From { op: StringOp, value: String },
    Subject { op: StringOp, value: String },
    Body { op: StringOp, value: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StringOp { Equals, StartsWith, EndsWith, Contains }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleAction { Print, NotifyOnly, Ignore }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintJob {
    pub id: String,
    pub uid: u32,
    pub subject: String,
    pub from: String,
    pub received_at: DateTime<Utc>,
    pub status: JobStatus,
    pub attempts: u8,
    pub last_error: Option<String>,
    pub printed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Printing,
    Printed,
    Recovered,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub connected: bool,
    pub last_connect: Option<DateTime<Utc>>,
    pub last_print: Option<DateTime<Utc>>,
    pub printed_today: u32,
    pub last_error: Option<String>,
    pub printer_online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcRequest {
    GetStatus,
    GetConfig,
    SetConfig(Config),
    GetJobs { limit: usize, offset: usize },
    GetFailedJobs,
    RetryJob { id: String },
    RetryAllFailed,
    MarkResolved { id: String },
    Pause,
    Resume,
    TestPrint,
    OpenPrinterPrefs,
    OpenPrintQueue,
    ListPrinters,
    GetLogs { tail: usize },
    ClearLogFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    Ok,
    Status(ServiceStatus),
    Config(Config),
    Jobs(Vec<PrintJob>),
    Printers(Vec<String>),
    Logs(String),
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcEvent {
    StatusChanged(ServiceStatus),
    JobAdded(PrintJob),
    JobUpdated(PrintJob),
    LogLine(String),
}

pub fn config_path() -> std::path::PathBuf {
    directories::ProjectDirs::from("com", "CoffeeTechSolutions", "PrinterMagazijn")
        .map(|d| d.config_dir().join("config.json"))
        .unwrap_or_else(|| std::path::PathBuf::from("config.json"))
}

pub fn log_path() -> std::path::PathBuf {
    directories::ProjectDirs::from("com", "CoffeeTechSolutions", "PrinterMagazijn")
        .map(|d| d.data_dir().join("printermagazijn.log"))
        .unwrap_or_else(|| std::path::PathBuf::from("printermagazijn.log"))
}

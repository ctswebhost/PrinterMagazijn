// Tauri commands — the bridge between the frontend `invoke('x')` calls
// and the background service over IPC.

use crate::ipc_client::call;
use pm_shared::{Config, IpcRequest, IpcResponse, PrintJob, ServiceStatus};
use tauri_plugin_updater::UpdaterExt;

fn err(s: String) -> String { s }

#[tauri::command]
pub async fn get_status() -> Result<ServiceStatus, String> {
    match call(IpcRequest::GetStatus).await.map_err(|e| e.to_string())? {
        IpcResponse::Status(s) => Ok(s),
        IpcResponse::Error(m)  => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn get_config() -> Result<Config, String> {
    match call(IpcRequest::GetConfig).await.map_err(|e| e.to_string())? {
        IpcResponse::Config(c) => Ok(c),
        IpcResponse::Error(m)  => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn set_config(config: Config) -> Result<(), String> {
    match call(IpcRequest::SetConfig(config)).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok        => Ok(()),
        IpcResponse::Error(m)  => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn get_jobs(limit: usize, offset: usize) -> Result<Vec<PrintJob>, String> {
    match call(IpcRequest::GetJobs { limit, offset }).await.map_err(|e| e.to_string())? {
        IpcResponse::Jobs(j)  => Ok(j),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn get_failed_jobs() -> Result<Vec<PrintJob>, String> {
    match call(IpcRequest::GetFailedJobs).await.map_err(|e| e.to_string())? {
        IpcResponse::Jobs(j)  => Ok(j),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn retry_job(id: String) -> Result<(), String> {
    match call(IpcRequest::RetryJob { id }).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn retry_all_failed() -> Result<(), String> {
    match call(IpcRequest::RetryAllFailed).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn list_printers() -> Result<Vec<String>, String> {
    match call(IpcRequest::ListPrinters).await.map_err(|e| e.to_string())? {
        IpcResponse::Printers(p) => Ok(p),
        IpcResponse::Error(m)    => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn test_print() -> Result<(), String> {
    match call(IpcRequest::TestPrint).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn open_printer_prefs() -> Result<(), String> {
    match call(IpcRequest::OpenPrinterPrefs).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn open_print_queue() -> Result<(), String> {
    match call(IpcRequest::OpenPrintQueue).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn get_logs(tail: usize) -> Result<String, String> {
    match call(IpcRequest::GetLogs { tail }).await.map_err(|e| e.to_string())? {
        IpcResponse::Logs(s)  => Ok(s),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn clear_log_file() -> Result<(), String> {
    match call(IpcRequest::ClearLogFile).await.map_err(|e| e.to_string())? {
        IpcResponse::Ok       => Ok(()),
        IpcResponse::Error(m) => Err(err(m)),
        _ => Err("unexpected response".into()),
    }
}

#[tauri::command]
pub async fn check_for_updates(app: tauri::AppHandle) -> Result<String, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => Ok(format!("Update beschikbaar: {}", update.version)),
        Ok(None)         => Ok("Je gebruikt al de nieuwste versie.".into()),
        Err(e)           => Err(format!("Update-check mislukt: {e}")),
    }
}

// Localhost-only IPC server. The Tauri tray app connects to this socket.
// Each line is one JSON `IpcRequest` from the client, the server replies
// with one JSON `IpcResponse`. The server also pushes `IpcEvent` lines
// asynchronously on the same connection.

use crate::state::AppState;
use anyhow::Result;
use pm_shared::{IPC_HOST, IPC_PORT, IpcRequest, IpcResponse};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use std::sync::Arc;

pub async fn serve(state: AppState) -> Result<()> {
    let listener = TcpListener::bind((IPC_HOST, IPC_PORT)).await?;
    tracing::info!("IPC server listening on {}:{}", IPC_HOST, IPC_PORT);
    loop {
        let (sock, addr) = listener.accept().await?;
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(sock, state).await {
                tracing::warn!(?addr, error = %e, "ipc client disconnected");
            }
        });
    }
}

async fn handle(sock: TcpStream, state: AppState) -> Result<()> {
    let (rx, tx) = sock.into_split();
    let writer = Arc::new(Mutex::new(tx));
    let mut lines = BufReader::new(rx).lines();

    // Push service events to this client.
    let mut events = state.events.subscribe();
    let event_writer = writer.clone();
    let event_task = tokio::spawn(async move {
        while let Ok(ev) = events.recv().await {
            if let Ok(s) = serde_json::to_string(&ev) {
                let mut w = event_writer.lock().await;
                if w.write_all(s.as_bytes()).await.is_err() { break; }
                if w.write_all(b"\n").await.is_err() { break; }
            }
        }
    });

    while let Some(line) = lines.next_line().await? {
        let req: IpcRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(_) => {
                write_resp(&writer, &IpcResponse::Error("invalid JSON".into())).await?;
                continue;
            }
        };
        let resp = dispatch(req, &state).await;
        write_resp(&writer, &resp).await?;
    }
    event_task.abort();
    Ok(())
}

async fn write_resp(writer: &Arc<Mutex<tokio::net::tcp::OwnedWriteHalf>>, resp: &IpcResponse) -> Result<()> {
    let s = serde_json::to_string(resp)?;
    let mut w = writer.lock().await;
    w.write_all(s.as_bytes()).await?;
    w.write_all(b"\n").await?;
    Ok(())
}

async fn dispatch(req: IpcRequest, state: &AppState) -> IpcResponse {
    match req {
        IpcRequest::GetStatus => {
            let st = state.inner.read().await.status.clone();
            IpcResponse::Status(st)
        }
        IpcRequest::GetConfig => {
            let cfg = state.inner.read().await.config.clone();
            IpcResponse::Config(cfg)
        }
        IpcRequest::SetConfig(cfg) => {
            if let Err(e) = crate::state::save_config(&cfg) {
                return IpcResponse::Error(format!("save failed: {e}"));
            }
            state.inner.write().await.config = cfg;
            IpcResponse::Ok
        }
        IpcRequest::GetJobs { limit, offset } => {
            match crate::store::list_jobs(&state.store, limit, offset).await {
                Ok(jobs) => IpcResponse::Jobs(jobs),
                Err(e) => IpcResponse::Error(format!("query failed: {e}")),
            }
        }
        IpcRequest::GetFailedJobs => {
            match crate::store::list_failed(&state.store).await {
                Ok(jobs) => IpcResponse::Jobs(jobs),
                Err(e) => IpcResponse::Error(format!("query failed: {e}")),
            }
        }
        IpcRequest::RetryJob { id } => {
            match crate::store::mark_for_retry(&state.store, &id).await {
                Ok(()) => IpcResponse::Ok,
                Err(e) => IpcResponse::Error(format!("retry failed: {e}")),
            }
        }
        IpcRequest::RetryAllFailed => {
            match crate::store::mark_all_failed_for_retry(&state.store).await {
                Ok(()) => IpcResponse::Ok,
                Err(e) => IpcResponse::Error(format!("retry failed: {e}")),
            }
        }
        IpcRequest::MarkResolved { id } => {
            match crate::store::mark_resolved(&state.store, &id).await {
                Ok(()) => IpcResponse::Ok,
                Err(e) => IpcResponse::Error(format!("mark failed: {e}")),
            }
        }
        IpcRequest::Pause => {
            state.inner.write().await.paused = true;
            IpcResponse::Ok
        }
        IpcRequest::Resume => {
            state.inner.write().await.paused = false;
            IpcResponse::Ok
        }
        IpcRequest::TestPrint => {
            match crate::printer::run_test_print(state).await {
                Ok(()) => IpcResponse::Ok,
                Err(e) => IpcResponse::Error(format!("test print failed: {e}")),
            }
        }
        IpcRequest::OpenPrinterPrefs => {
            let printer = state.inner.read().await.config.printer.name.clone();
            let _ = open_printer_prefs(&printer);
            IpcResponse::Ok
        }
        IpcRequest::OpenPrintQueue => {
            let printer = state.inner.read().await.config.printer.name.clone();
            let _ = open_print_queue(&printer);
            IpcResponse::Ok
        }
        IpcRequest::ListPrinters => IpcResponse::Printers(list_installed_printers()),
        IpcRequest::GetLogs { tail } => match read_log_tail(tail) {
            Ok(s) => IpcResponse::Logs(s),
            Err(e) => IpcResponse::Error(format!("log read failed: {e}")),
        },
        IpcRequest::ClearLogFile => match clear_log_file() {
            Ok(()) => IpcResponse::Ok,
            Err(e) => IpcResponse::Error(format!("clear failed: {e}")),
        },
    }
}

#[cfg(windows)]
fn list_installed_printers() -> Vec<String> {
    use std::process::Command;
    Command::new("powershell")
        .args(["-NoProfile", "-Command", "Get-Printer | Select-Object -ExpandProperty Name"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}
#[cfg(not(windows))]
fn list_installed_printers() -> Vec<String> { vec![] }

#[cfg(windows)]
fn open_printer_prefs(name: &str) -> Result<()> {
    use std::process::Command;
    Command::new("rundll32.exe")
        .args(["printui.dll,PrintUIEntry", "/e", "/n", name])
        .spawn()?;
    Ok(())
}
#[cfg(not(windows))]
fn open_printer_prefs(_: &str) -> Result<()> { Ok(()) }

#[cfg(windows)]
fn open_print_queue(name: &str) -> Result<()> {
    use std::process::Command;
    Command::new("rundll32.exe")
        .args(["printui.dll,PrintUIEntry", "/o", "/n", name])
        .spawn()?;
    Ok(())
}
#[cfg(not(windows))]
fn open_print_queue(_: &str) -> Result<()> { Ok(()) }

fn read_log_tail(tail: usize) -> Result<String> {
    let path = pm_shared::log_path();
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();
    let n = lines.len();
    let start = n.saturating_sub(tail);
    Ok(lines[start..].join("\n"))
}

fn clear_log_file() -> Result<()> {
    let path = pm_shared::log_path();
    std::fs::write(path, "")?;
    Ok(())
}

// Client to the background service. Each call opens a fresh TCP connection,
// writes a single JSON request, reads one JSON response, closes.
// A separate long-lived connection streams events back to the frontend.

use anyhow::Result;
use pm_shared::{IPC_HOST, IPC_PORT, IpcRequest, IpcResponse, IpcEvent};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::{sleep, Duration};

pub async fn call(req: IpcRequest) -> Result<IpcResponse> {
    let mut sock = TcpStream::connect((IPC_HOST, IPC_PORT)).await?;
    let payload = serde_json::to_string(&req)?;
    sock.write_all(payload.as_bytes()).await?;
    sock.write_all(b"\n").await?;
    let (rx, _tx) = sock.into_split();
    let mut lines = BufReader::new(rx).lines();
    let line = lines.next_line().await?.unwrap_or_default();
    let resp: IpcResponse = serde_json::from_str(&line)?;
    Ok(resp)
}

pub async fn run_event_bridge(app: AppHandle) {
    loop {
        match TcpStream::connect((IPC_HOST, IPC_PORT)).await {
            Ok(sock) => {
                let (rx, _tx) = sock.into_split();
                let mut lines = BufReader::new(rx).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Ok(ev) = serde_json::from_str::<IpcEvent>(&line) {
                        let _ = app.emit("service-event", &ev);
                    }
                }
            }
            Err(_) => {}
        }
        sleep(Duration::from_secs(3)).await;
    }
}

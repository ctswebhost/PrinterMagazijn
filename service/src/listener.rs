// IMAP IDLE listener. Connects with TLS, logs in, opens INBOX, processes
// any unseen messages, then enters IDLE waiting for new arrivals. On any
// disconnect/error, sleeps 30s and reconnects.

use crate::printer;
use crate::rules;
use crate::state::AppState;
use crate::store;
use anyhow::{Context, Result};
use async_imap::extensions::idle::IdleResponse;
use async_native_tls::TlsConnector;
use chrono::Utc;
use futures::StreamExt;
use pm_shared::{IpcEvent, JobStatus, PrintJob, RuleAction};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::sleep;

const MAX_ATTEMPTS: u8 = 3;

pub async fn run(state: AppState) -> Result<()> {
    loop {
        match run_once(&state).await {
            Ok(_)  => tracing::info!("IMAP loop exited cleanly, reconnecting in 30s"),
            Err(e) => {
                tracing::error!(error = %e, "IMAP loop error, reconnecting in 30s");
                state.inner.write().await.status.last_error = Some(e.to_string());
                emit_status(&state).await;
            }
        }
        state.inner.write().await.status.connected = false;
        emit_status(&state).await;
        sleep(Duration::from_secs(30)).await;
    }
}

async fn run_once(state: &AppState) -> Result<()> {
    let (host, port, user, pass) = {
        let s = state.inner.read().await;
        if s.config.imap.user.is_empty() || s.config.imap.password.is_empty() {
            anyhow::bail!("IMAP credentials not configured");
        }
        (
            s.config.imap.host.clone(),
            s.config.imap.port,
            s.config.imap.user.clone(),
            s.config.imap.password.clone(),
        )
    };

    tracing::info!(host = %host, port, user = %user, "connecting to IMAP");

    let tcp = TcpStream::connect((host.as_str(), port)).await.context("TCP connect")?;
    let tls = TlsConnector::new();
    let stream = tls.connect(host.as_str(), tcp).await.context("TLS handshake")?;

    let client = async_imap::Client::new(stream);
    let mut session = client.login(&user, &pass).await
        .map_err(|(e, _)| anyhow::anyhow!("IMAP LOGIN failed: {e}"))?;

    {
        let mut s = state.inner.write().await;
        s.status.connected = true;
        s.status.last_connect = Some(Utc::now());
        s.status.last_error = None;
    }
    emit_status(state).await;
    tracing::info!("✓ IMAP connected");

    session.select("INBOX").await.context("SELECT INBOX")?;
    tracing::info!("✓ INBOX selected");

    // Initial sweep — process anything UNSEEN that arrived while we were down.
    process_unseen(state, &mut session).await?;

    // IDLE loop with periodic ping (servers usually disconnect after ~29 min).
    loop {
        if state.inner.read().await.paused {
            tracing::info!("listener paused, sleeping 10s");
            sleep(Duration::from_secs(10)).await;
            continue;
        }

        let mut handle = session.idle();
        handle.init().await.context("IDLE init")?;
        let (idle_wait, interrupt) = handle.wait_with_timeout(Duration::from_secs(28 * 60));

        let result = idle_wait.await;
        // Always release IDLE before we re-use the session
        drop(interrupt);
        let mut session2 = handle.done().await.context("IDLE done")?;

        match result {
            Ok(IdleResponse::NewData(_)) => {
                tracing::info!("IDLE → new data, fetching unseen");
                process_unseen(state, &mut session2).await?;
            }
            Ok(IdleResponse::Timeout)      => tracing::debug!("IDLE timeout, refreshing"),
            Ok(IdleResponse::ManualInterrupt) => tracing::debug!("IDLE manual interrupt"),
            Err(e) => {
                tracing::warn!(error = %e, "IDLE error, reconnecting");
                return Ok(());
            }
        }

        session = session2;
    }
}

async fn process_unseen<S>(state: &AppState, session: &mut async_imap::Session<S>) -> Result<()>
where
    S: futures::AsyncRead + futures::AsyncWrite + Unpin + std::fmt::Debug,
{
    let uids = session.uid_search("UNSEEN").await.context("SEARCH UNSEEN")?;
    if uids.is_empty() { return Ok(()); }
    tracing::info!(count = uids.len(), "processing unseen messages");

    for uid in uids {
        if let Err(e) = process_one(state, session, uid).await {
            tracing::error!(uid, error = %e, "process_one failed");
        }
    }
    Ok(())
}

async fn process_one<S>(state: &AppState, session: &mut async_imap::Session<S>, uid: u32) -> Result<()>
where
    S: futures::AsyncRead + futures::AsyncWrite + Unpin + std::fmt::Debug,
{
    // Fetch the full raw RFC822 message
    let mut messages = session.uid_fetch(uid.to_string(), "RFC822").await.context("FETCH RFC822")?;
    let msg = messages.next().await.ok_or_else(|| anyhow::anyhow!("empty fetch result"))?.context("fetch row")?;
    drop(messages);

    let body = msg.body().ok_or_else(|| anyhow::anyhow!("message has no body"))?;
    let raw = body.to_vec();

    // Parse with mail-parser
    let parsed = mail_parser::MessageParser::default()
        .parse(&raw)
        .ok_or_else(|| anyhow::anyhow!("could not parse message"))?;

    let subject = parsed.subject().unwrap_or("(geen onderwerp)").to_string();
    let from = parsed.from()
        .and_then(|addrs| addrs.first())
        .and_then(|a| a.address())
        .unwrap_or("(unknown)").to_string();
    let received_at = Utc::now();

    // Evaluate filter rules
    let cfg = state.inner.read().await.config.clone();
    let action = rules::evaluate(&cfg.rules, &from, &subject, parsed.body_text(0).as_deref().unwrap_or(""));

    let id = uuid::Uuid::new_v4().to_string();
    let job = PrintJob {
        id: id.clone(),
        uid,
        subject: subject.clone(),
        from: from.clone(),
        received_at,
        status: JobStatus::Queued,
        attempts: 0,
        last_error: None,
        printed_at: None,
    };
    store::insert_job(&state.store, &job, &raw).await?;
    state.emit(IpcEvent::JobAdded(job.clone()));

    match action {
        RuleAction::Ignore => {
            tracing::info!(subject = %subject, "rule action: ignore");
            store::update_status(&state.store, &id, JobStatus::Recovered, 0, Some("Ignored by rule".into()), None).await?;
            mark_seen(session, uid).await?;
            return Ok(());
        }
        RuleAction::NotifyOnly => {
            tracing::info!(subject = %subject, "rule action: notify only");
            state.emit(IpcEvent::JobUpdated(PrintJob { status: JobStatus::Recovered, last_error: Some("Notify-only".into()), ..job.clone() }));
            mark_seen(session, uid).await?;
            return Ok(());
        }
        RuleAction::Print => {}
    }

    // Print with retry
    let mut last_err: Option<String> = None;
    let mut updated = job.clone();
    for attempt in 1..=MAX_ATTEMPTS {
        updated.attempts = attempt;
        updated.status = JobStatus::Printing;
        store::update_status(&state.store, &id, JobStatus::Printing, attempt, None, None).await?;
        state.emit(IpcEvent::JobUpdated(updated.clone()));

        match printer::process_message(state, &parsed).await {
            Ok(()) => {
                let now = Utc::now();
                let status = if attempt > 1 { JobStatus::Recovered } else { JobStatus::Printed };
                store::update_status(&state.store, &id, status.clone(), attempt, None, Some(now)).await?;
                updated.status = status;
                updated.printed_at = Some(now);
                state.emit(IpcEvent::JobUpdated(updated));

                let printed_today = store::count_printed_today(&state.store).await.unwrap_or(0);
                {
                    let mut s = state.inner.write().await;
                    s.status.last_print = Some(now);
                    s.status.printed_today = printed_today;
                }
                emit_status(state).await;
                mark_seen(session, uid).await?;
                tracing::info!(subject = %subject, attempt, "✓ printed");
                return Ok(());
            }
            Err(e) => {
                tracing::warn!(attempt, error = %e, "print attempt failed");
                last_err = Some(e.to_string());
                sleep(Duration::from_secs(15)).await;
            }
        }
    }

    // All retries failed
    store::update_status(&state.store, &id, JobStatus::Failed, MAX_ATTEMPTS, last_err.clone(), None).await?;
    updated.status = JobStatus::Failed;
    updated.last_error = last_err;
    state.emit(IpcEvent::JobUpdated(updated));
    // Still mark as seen so we don't retry forever on next reconnect.
    mark_seen(session, uid).await?;
    Ok(())
}

async fn mark_seen<S>(session: &mut async_imap::Session<S>, uid: u32) -> Result<()>
where
    S: futures::AsyncRead + futures::AsyncWrite + Unpin + std::fmt::Debug,
{
    let mut updates = session.uid_store(uid.to_string(), "+FLAGS (\\Seen)").await.context("STORE Seen")?;
    while updates.next().await.is_some() {}
    Ok(())
}

async fn emit_status(state: &AppState) {
    let st = state.inner.read().await.status.clone();
    state.emit(IpcEvent::StatusChanged(st));
}

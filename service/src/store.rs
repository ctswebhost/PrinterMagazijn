// SQLite-backed job + archive store, accessed via tokio-rusqlite for async use.

use anyhow::Result;
use chrono::{DateTime, Utc};
use pm_shared::{JobStatus, PrintJob};
use std::path::PathBuf;
use tokio_rusqlite::{params, Connection};

#[derive(Clone)]
pub struct Store(pub Connection);

pub async fn open(path: PathBuf) -> Result<Store> {
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir).ok(); }
    let conn = Connection::open(path).await?;
    conn.call(|c| {
        c.execute_batch(r#"
            CREATE TABLE IF NOT EXISTS jobs (
                id          TEXT PRIMARY KEY,
                uid         INTEGER NOT NULL,
                subject     TEXT NOT NULL,
                from_addr   TEXT NOT NULL,
                received_at TEXT NOT NULL,
                status      TEXT NOT NULL,
                attempts    INTEGER NOT NULL DEFAULT 0,
                last_error  TEXT,
                printed_at  TEXT,
                raw_eml     BLOB
            );
            CREATE INDEX IF NOT EXISTS idx_jobs_received   ON jobs(received_at DESC);
            CREATE INDEX IF NOT EXISTS idx_jobs_status     ON jobs(status);
            CREATE TABLE IF NOT EXISTS counters (
                day INTEGER NOT NULL,
                printed INTEGER NOT NULL,
                PRIMARY KEY (day)
            );
        "#)?;
        Ok(())
    }).await?;
    Ok(Store(conn))
}

fn status_str(s: &JobStatus) -> &'static str {
    match s {
        JobStatus::Queued    => "queued",
        JobStatus::Printing  => "printing",
        JobStatus::Printed   => "printed",
        JobStatus::Recovered => "recovered",
        JobStatus::Failed    => "failed",
    }
}

fn parse_status(s: &str) -> JobStatus {
    match s {
        "queued"    => JobStatus::Queued,
        "printing"  => JobStatus::Printing,
        "printed"   => JobStatus::Printed,
        "recovered" => JobStatus::Recovered,
        "failed"    => JobStatus::Failed,
        _           => JobStatus::Queued,
    }
}

pub async fn insert_job(store: &Store, job: &PrintJob, raw: &[u8]) -> Result<()> {
    let job = job.clone();
    let raw = raw.to_vec();
    store.0.call(move |c| {
        c.execute(
            "INSERT OR REPLACE INTO jobs (id, uid, subject, from_addr, received_at, status, attempts, last_error, printed_at, raw_eml)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                job.id,
                job.uid,
                job.subject,
                job.from,
                job.received_at.to_rfc3339(),
                status_str(&job.status),
                job.attempts,
                job.last_error,
                job.printed_at.map(|d| d.to_rfc3339()),
                raw,
            ],
        )?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn update_status(store: &Store, id: &str, status: JobStatus, attempts: u8, last_error: Option<String>, printed_at: Option<DateTime<Utc>>) -> Result<()> {
    let id = id.to_string();
    store.0.call(move |c| {
        c.execute(
            "UPDATE jobs SET status = ?2, attempts = ?3, last_error = ?4, printed_at = ?5 WHERE id = ?1",
            params![
                id,
                status_str(&status),
                attempts,
                last_error,
                printed_at.map(|d| d.to_rfc3339()),
            ],
        )?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn list_jobs(store: &Store, limit: usize, offset: usize) -> Result<Vec<PrintJob>> {
    store.0.call(move |c| {
        let mut stmt = c.prepare(
            "SELECT id, uid, subject, from_addr, received_at, status, attempts, last_error, printed_at
             FROM jobs ORDER BY received_at DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![limit as i64, offset as i64], row_to_job)?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(out)
    }).await.map_err(Into::into)
}

pub async fn list_failed(store: &Store) -> Result<Vec<PrintJob>> {
    store.0.call(|c| {
        let mut stmt = c.prepare(
            "SELECT id, uid, subject, from_addr, received_at, status, attempts, last_error, printed_at
             FROM jobs WHERE status = 'failed' ORDER BY received_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(out)
    }).await.map_err(Into::into)
}

pub async fn mark_for_retry(store: &Store, id: &str) -> Result<()> {
    let id = id.to_string();
    store.0.call(move |c| {
        c.execute("UPDATE jobs SET status='queued', last_error=NULL WHERE id = ?1", params![id])?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn mark_all_failed_for_retry(store: &Store) -> Result<()> {
    store.0.call(|c| {
        c.execute("UPDATE jobs SET status='queued', last_error=NULL, attempts=0 WHERE status='failed'", [])?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn mark_resolved(store: &Store, id: &str) -> Result<()> {
    let id = id.to_string();
    store.0.call(move |c| {
        c.execute("UPDATE jobs SET status='recovered' WHERE id = ?1", params![id])?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn fetch_raw(store: &Store, id: &str) -> Result<Vec<u8>> {
    let id = id.to_string();
    store.0.call(move |c| {
        let bytes: Vec<u8> = c.query_row("SELECT raw_eml FROM jobs WHERE id = ?1", params![id], |r| r.get(0))?;
        Ok(bytes)
    }).await.map_err(Into::into)
}

pub async fn count_printed_today(store: &Store) -> Result<u32> {
    let day = chrono::Utc::now().date_naive().and_hms_opt(0,0,0).unwrap().and_utc().timestamp();
    store.0.call(move |c| {
        let n: i64 = c.query_row(
            "SELECT COUNT(*) FROM jobs WHERE status IN ('printed','recovered') AND received_at >= datetime(?1, 'unixepoch')",
            params![day], |r| r.get(0))?;
        Ok(n as u32)
    }).await.map_err(Into::into)
}

fn row_to_job(r: &rusqlite::Row) -> rusqlite::Result<PrintJob> {
    let received_at: String = r.get(4)?;
    let printed_at:  Option<String> = r.get(8)?;
    Ok(PrintJob {
        id:          r.get(0)?,
        uid:         r.get::<_, i64>(1)? as u32,
        subject:     r.get(2)?,
        from:        r.get(3)?,
        received_at: DateTime::parse_from_rfc3339(&received_at).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now()),
        status:      parse_status(&r.get::<_, String>(5)?),
        attempts:    r.get::<_, i64>(6)? as u8,
        last_error:  r.get(7)?,
        printed_at:  printed_at.and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc))),
    })
}

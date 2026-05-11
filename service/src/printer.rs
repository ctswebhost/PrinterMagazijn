// HTML → PDF (via Edge headless) → Print (via SumatraPDF).
// Also: test-print helper and the header-injection logic.

use crate::state::AppState;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub struct PrintOptions {
    pub printer_name: String,
    pub paper: String,
    pub color: String,
    pub duplex: String,
    pub scaling: String,
    pub bin: String,
}

pub fn build_settings_string(opts: &PrintOptions) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !opts.paper.is_empty() { parts.push(format!("paper={}", opts.paper)); }
    match opts.color.as_str() {
        "color"      => parts.push("color".into()),
        "monochrome" => parts.push("monochrome".into()),
        _ => {}
    }
    if !opts.duplex.is_empty() && opts.duplex != "default" {
        parts.push(opts.duplex.clone());
    }
    parts.push(if opts.scaling.is_empty() || opts.scaling == "default" { "fit".into() } else { opts.scaling.clone() });
    if !opts.bin.is_empty() { parts.push(format!("bin={}", opts.bin)); }
    parts.join(",")
}

#[cfg(windows)]
pub fn find_edge() -> Option<PathBuf> {
    for p in [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ] {
        if Path::new(p).exists() { return Some(PathBuf::from(p)); }
    }
    None
}
#[cfg(not(windows))]
pub fn find_edge() -> Option<PathBuf> { None }

pub fn find_sumatra() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for cand in [
        dir.join("SumatraPDF.exe"),
        dir.join("resources").join("SumatraPDF.exe"),
        dir.parent().map(|p| p.join("resources").join("SumatraPDF.exe")).unwrap_or_default(),
    ] {
        if !cand.as_os_str().is_empty() && cand.exists() { return Some(cand); }
    }
    None
}

fn temp_dir() -> PathBuf {
    let mut d = std::env::temp_dir();
    d.push("PrinterMagazijn");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn inject_email_header(html: &str, subject: &str, from: &str, date: &str) -> String {
    use html_escape::encode_text;
    let banner = format!(r#"<div style="font-family:Arial,sans-serif;font-size:11px;color:#444;border-bottom:1px solid #ccc;padding:6px 14px;margin:0 0 8px;background:#f5f5f5;">
        <div><strong>Van:</strong> {}</div>
        <div><strong>Onderwerp:</strong> {}</div>
        <div><strong>Ontvangen:</strong> {}</div>
    </div>"#, encode_text(from), encode_text(subject), encode_text(date));

    // Insert just inside <body>
    let lower = html.to_lowercase();
    if let Some(idx) = lower.find("<body") {
        // find end of opening tag
        if let Some(rel_end) = html[idx..].find('>') {
            let insert_at = idx + rel_end + 1;
            let mut out = String::with_capacity(html.len() + banner.len());
            out.push_str(&html[..insert_at]);
            out.push_str(&banner);
            out.push_str(&html[insert_at..]);
            return out;
        }
    }
    format!("{banner}{html}")
}

async fn html_to_pdf(html_path: &Path, pdf_path: &Path) -> Result<()> {
    let edge = find_edge().context("Microsoft Edge not found")?;
    let url = format!("file:///{}", html_path.to_string_lossy().replace('\\', "/"));
    let _status = Command::new(&edge)
        .args([
            "--headless",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--no-pdf-header-footer",
            &format!("--print-to-pdf={}", pdf_path.display()),
            &url,
        ])
        .status()
        .await?;
    for _ in 0..30 {
        if pdf_path.exists() { return Ok(()); }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    anyhow::bail!("Edge did not produce PDF")
}

async fn print_pdf(pdf_path: &Path, opts: &PrintOptions) -> Result<()> {
    let sumatra = find_sumatra().context("SumatraPDF.exe not found")?;
    let settings = build_settings_string(opts);
    let status = Command::new(&sumatra)
        .args([
            "-print-to", &opts.printer_name,
            "-print-settings", &settings,
            "-silent",
            &pdf_path.to_string_lossy(),
        ])
        .status()
        .await?;
    if !status.success() { anyhow::bail!("SumatraPDF exit {}", status); }
    Ok(())
}

pub async fn process_message(state: &AppState, parsed: &mail_parser::Message<'_>) -> Result<()> {
    let cfg = state.inner.read().await.config.clone();
    if cfg.printer.name.is_empty() {
        anyhow::bail!("No printer configured");
    }

    let subject = parsed.subject().unwrap_or("(geen onderwerp)").to_string();
    let from = parsed.from()
        .and_then(|addrs| addrs.first())
        .and_then(|a| a.address())
        .unwrap_or("").to_string();
    let date = parsed.date()
        .map(|d| d.to_rfc3339())
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());

    let raw_html = parsed.body_html(0)
        .map(|h| h.to_string())
        .unwrap_or_else(|| {
            let plain = parsed.body_text(0).unwrap_or_default();
            format!("<pre style=\"font:14px Arial\">{}</pre>", html_escape::encode_text(&plain))
        });

    let html = inject_email_header(&raw_html, &subject, &from, &date);

    let ts = chrono::Utc::now().timestamp_millis();
    let html_path = temp_dir().join(format!("wo-{ts}.html"));
    let pdf_path  = temp_dir().join(format!("wo-{ts}.pdf"));
    std::fs::write(&html_path, html)?;

    html_to_pdf(&html_path, &pdf_path).await?;

    let opts = PrintOptions {
        printer_name: cfg.printer.name.clone(),
        paper:        cfg.printer.paper.clone(),
        color:        cfg.printer.color.clone(),
        duplex:       cfg.printer.duplex.clone(),
        scaling:      cfg.printer.scaling.clone(),
        bin:          cfg.printer.bin.clone(),
    };
    print_pdf(&pdf_path, &opts).await?;

    let _ = std::fs::remove_file(&html_path);
    let _ = std::fs::remove_file(&pdf_path);
    Ok(())
}

pub async fn run_test_print(state: &AppState) -> Result<()> {
    let html = r#"<!DOCTYPE html><html><body style="font-family:Arial,sans-serif;padding:40px">
        <h1 style="color:#7d5e3c">PrinterMagazijn — Testpagina</h1>
        <p>Als je dit ziet, werkt de print-keten correct.</p>
        <p style="font-family:monospace;font-size:11px;color:#666">Gegenereerd op: __TS__</p>
        </body></html>"#;
    let html = html.replace("__TS__", &chrono::Utc::now().to_rfc3339());

    let cfg = state.inner.read().await.config.clone();
    let ts = chrono::Utc::now().timestamp_millis();
    let html_path = temp_dir().join(format!("test-{ts}.html"));
    let pdf_path  = temp_dir().join(format!("test-{ts}.pdf"));
    std::fs::write(&html_path, html)?;
    html_to_pdf(&html_path, &pdf_path).await?;

    let opts = PrintOptions {
        printer_name: cfg.printer.name.clone(),
        paper:        cfg.printer.paper.clone(),
        color:        cfg.printer.color.clone(),
        duplex:       cfg.printer.duplex.clone(),
        scaling:      cfg.printer.scaling.clone(),
        bin:          cfg.printer.bin.clone(),
    };
    print_pdf(&pdf_path, &opts).await?;
    let _ = std::fs::remove_file(&html_path);
    let _ = std::fs::remove_file(&pdf_path);
    Ok(())
}

//! Adapters for the engines that read a page with a one-shot command.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::Config;
use crate::engines::{AttemptOutput, PageContent};
use crate::error::Error;
use crate::extract;
use crate::runner::{self, CommandSpec, RunOutcome};

/// Number of diagnostic lines kept for the report.
const STDERR_TAIL_LINES: usize = 20;
/// Chrome's window, the same 1280x720 CSS viewport Obscura uses by default, so
/// both engines lay the page out at the same size.
const CHROME_WINDOW: &str = "1280,720";

/// `lightpanda fetch <url> --dump html`
pub fn read_lightpanda(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    let spec = CommandSpec::new(&cfg.lightpanda_bin)
        .args(["fetch", url, "--dump", "html"])
        .env("LIGHTPANDA_DISABLE_TELEMETRY", "true");
    let outcome = runner::run(&spec, budget_bytes, cfg.timeout)?;
    Ok(attempt_from(outcome))
}

/// `obscura fetch <url> --dump html`
pub fn read_obscura(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    let mut spec = CommandSpec::new(&cfg.obscura_bin);
    if cfg.allow_private_network {
        spec = spec.arg("--allow-private-network");
    }
    spec = spec
        .arg("--v8-flags")
        .arg(format!("--max-old-space-size={}", v8_heap_mb(budget_bytes)))
        .arg("fetch")
        .arg(url)
        .arg("--dump")
        .arg("html")
        .arg("--timeout")
        .arg(cfg.timeout.as_secs().to_string());
    let outcome = runner::run(&spec, budget_bytes, cfg.timeout)?;
    Ok(attempt_from(outcome))
}

/// `chrome-headless-shell --headless --dump-dom <url>`
pub fn read_chrome(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    let profile = unique_dir(&cfg.tmp_dir, "webdex-chrome")?;
    let mut spec = CommandSpec::new(&cfg.chrome_bin)
        .arg("--headless")
        .arg("--disable-gpu")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--window-size={CHROME_WINDOW}"))
        .arg(format!(
            "--virtual-time-budget={}",
            cfg.chrome_virtual_time_ms
        ))
        .arg("--dump-dom")
        .arg(url);
    for extra in &cfg.chrome_args {
        spec = spec.arg(extra);
    }
    let outcome = runner::run(&spec, budget_bytes, cfg.timeout);
    let _ = fs::remove_dir_all(&profile);
    Ok(attempt_from(outcome?))
}

/// Half of the budget, clamped, as the V8 old-space cap in megabytes. V8 only
/// accounts for part of the process memory, so the cap stays well under it.
fn v8_heap_mb(budget_bytes: u64) -> u64 {
    let megabytes = budget_bytes / (1024 * 1024) / 2;
    megabytes.clamp(64, 4096)
}

/// Turns a finished run into an attempt. A run that was killed, timed out or
/// exited with an error carries no document.
fn attempt_from(outcome: RunOutcome) -> AttemptOutput {
    let usable = !outcome.budget_exceeded && !outcome.timed_out && outcome.exit_code == Some(0);
    let html = if usable {
        outcome.stdout
    } else {
        String::new()
    };
    let title = extract::title(&html);
    AttemptOutput {
        content: PageContent {
            html,
            title,
            final_url: None,
        },
        peak_rss_bytes: outcome.peak_rss_bytes,
        duration: outcome.duration,
        budget_exceeded: outcome.budget_exceeded,
        timed_out: outcome.timed_out,
        exit_code: outcome.exit_code,
        stderr_tail: tail(&outcome.stderr, STDERR_TAIL_LINES),
        error: None,
    }
}

/// Creates a unique directory under `base`.
pub(crate) fn unique_dir(base: &Path, prefix: &str) -> Result<PathBuf, Error> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_nanos();
    let path = base.join(format!("{prefix}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// Last `lines` lines of a diagnostic stream.
pub(crate) fn tail(text: &str, lines: usize) -> String {
    let collected: Vec<&str> = text.lines().collect();
    let start = collected.len().saturating_sub(lines);
    collected[start..].join("\n")
}

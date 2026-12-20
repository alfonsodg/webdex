//! Adapter for tinybrowser, which has no one-shot command and is driven over CDP.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::cdp::CdpClient;
use crate::config::Config;
use crate::engines::cli::{tail, unique_dir};
use crate::engines::{AttemptOutput, PageContent};
use crate::error::Error;
use crate::extract;
use crate::runner::{CommandSpec, Monitored};

/// How often the daemon readiness and the page load are polled.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Number of diagnostic lines kept for the report.
const STDERR_TAIL_LINES: usize = 20;
/// Renderer processes allowed to the daemon. Its default scales with the
/// machine's memory; two keep a one-page read small.
const RENDERER_PROCESS_LIMIT: &str = "2";
/// The page a new target starts with, before its navigation commits.
const BLANK_PAGE: &str = "about:blank";

/// Starts `tinybrowser daemon serve`, opens the URL in a new page target and
/// reads the rendered document through the page's DevTools WebSocket.
pub fn read_tinybrowser(
    url: &str,
    cfg: &Config,
    budget_bytes: u64,
) -> Result<AttemptOutput, Error> {
    let started = Instant::now();
    let workdir = unique_dir(&cfg.tmp_dir, "webdex-tinybrowser")?;
    let profile = format!("webdex-{}", std::process::id());
    let spec = CommandSpec::new(&cfg.tinybrowser_bin)
        .args([
            "daemon",
            "serve",
            "--profile",
            profile.as_str(),
            "--port",
            "0",
            "--log-level",
            "warn",
        ])
        .env("XDG_DATA_HOME", workdir.join("data").to_string_lossy())
        .env("XDG_RUNTIME_DIR", workdir.join("run").to_string_lossy())
        .env("TINYBROWSER_RENDERER_PROCESS_LIMIT", RENDERER_PROCESS_LIMIT);

    let mut monitored = Monitored::spawn(&spec, budget_bytes)?;
    let content = drive(url, cfg, &mut monitored);
    monitored.kill_group();
    let outcome = monitored.finish(cfg.timeout);
    let _ = fs::remove_dir_all(&workdir);
    let outcome = outcome?;

    let mut output = AttemptOutput {
        peak_rss_bytes: outcome.peak_rss_bytes,
        duration: started.elapsed(),
        budget_exceeded: outcome.budget_exceeded,
        timed_out: outcome.timed_out,
        exit_code: outcome.exit_code,
        stderr_tail: tail(&outcome.stderr, STDERR_TAIL_LINES),
        ..AttemptOutput::default()
    };

    match content {
        Ok(Some(page)) if !outcome.budget_exceeded => output.content = page,
        Ok(_) => {}
        Err(error) if !outcome.budget_exceeded => output.error = Some(error.to_string()),
        Err(_) => {}
    }
    Ok(output)
}

/// Drives the daemon. `Ok(None)` means the daemon was stopped by the budget.
fn drive(url: &str, cfg: &Config, monitored: &mut Monitored) -> Result<Option<PageContent>, Error> {
    let Some(line) = monitored.stdout_line(cfg.timeout) else {
        return stopped_or(monitored, "the daemon did not report its endpoint");
    };
    let ready: Value = serde_json::from_str(line.trim()).map_err(|error| Error::Engine {
        engine: "tinybrowser".to_string(),
        message: format!("unreadable daemon endpoint: {error}"),
    })?;
    let base = ready
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Engine {
            engine: "tinybrowser".to_string(),
            message: "the daemon endpoint has no url".to_string(),
        })?
        .to_string();
    if monitored.budget_exceeded() {
        return Ok(None);
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(cfg.timeout))
        .build()
        .into();
    wait_ready(&agent, &base, cfg.timeout)?;
    if monitored.budget_exceeded() {
        return Ok(None);
    }

    let target = open_target(&agent, &base, url)?;
    let ws_url = target
        .get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Engine {
            engine: "tinybrowser".to_string(),
            message: "the page target has no WebSocket url".to_string(),
        })?
        .to_string();

    let mut client = CdpClient::connect(&ws_url, cfg.timeout)?;
    read_document(&mut client, monitored, cfg.timeout).map(Some)
}

/// Turns a failure into "stopped by the budget" when that is what happened.
fn stopped_or(monitored: &Monitored, message: &str) -> Result<Option<PageContent>, Error> {
    if monitored.budget_exceeded() {
        Ok(None)
    } else {
        Err(Error::Engine {
            engine: "tinybrowser".to_string(),
            message: message.to_string(),
        })
    }
}

/// Waits until the daemon answers its readiness probe.
fn wait_ready(agent: &ureq::Agent, base: &str, timeout: Duration) -> Result<(), Error> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(mut response) = agent.get(&format!("{base}/status")).call()
            && let Ok(body) = response
                .body_mut()
                .with_config()
                .limit(4096)
                .read_to_string()
            && body.contains("\"ready\":true")
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Engine {
                engine: "tinybrowser".to_string(),
                message: "the daemon never became ready".to_string(),
            });
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Opens a new page target at `url` and returns its descriptor.
fn open_target(agent: &ureq::Agent, base: &str, url: &str) -> Result<Value, Error> {
    let endpoint = format!("{base}/json/new?{url}");
    let mut response = agent
        .put(&endpoint)
        .send("")
        .map_err(|error| Error::Engine {
            engine: "tinybrowser".to_string(),
            message: format!("cannot open a page target: {error}"),
        })?;
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|error| Error::Engine {
            engine: "tinybrowser".to_string(),
            message: format!("cannot read the page target: {error}"),
        })?;
    serde_json::from_str(&body).map_err(|error| Error::Engine {
        engine: "tinybrowser".to_string(),
        message: format!("unreadable page target: {error}"),
    })
}

/// Reads the rendered document, retrying while the page is still navigating.
/// A navigation destroys the execution context, so an evaluation can fail or
/// answer from the blank page the target starts with.
fn read_document(
    client: &mut CdpClient,
    monitored: &Monitored,
    timeout: Duration,
) -> Result<PageContent, Error> {
    let deadline = Instant::now() + timeout;
    let mut last_problem = String::new();
    loop {
        if monitored.budget_exceeded() {
            return Err(Error::Engine {
                engine: "tinybrowser".to_string(),
                message: "stopped by the memory budget".to_string(),
            });
        }
        match try_read(client) {
            Ok(Some(content)) => return Ok(content),
            Ok(None) => {}
            Err(error) => last_problem = error.to_string(),
        }
        if Instant::now() >= deadline {
            let detail = if last_problem.is_empty() {
                "the page never produced a document".to_string()
            } else {
                format!("the page never produced a document: {last_problem}")
            };
            return Err(Error::Engine {
                engine: "tinybrowser".to_string(),
                message: detail,
            });
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// One attempt at reading the document. `Ok(None)` means the page is not ready.
fn try_read(client: &mut CdpClient) -> Result<Option<PageContent>, Error> {
    if client.evaluate_string("document.readyState")? != "complete" {
        return Ok(None);
    }
    let href = client.evaluate_string("location.href")?;
    if href == BLANK_PAGE {
        return Ok(None);
    }
    let html = client.evaluate_string("document.documentElement.outerHTML")?;
    if html.trim().is_empty() {
        return Ok(None);
    }
    let title = client
        .evaluate_string("document.title")
        .ok()
        .filter(|value| !value.is_empty());
    Ok(Some(PageContent {
        title: title.or_else(|| extract::title(&html)),
        html,
        final_url: Some(href),
    }))
}

//! The router: probe, choose, attempt, escalate once, report.

use std::fmt;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::classify::{self, Decision, Engine, Reason};
use crate::config::Config;
use crate::engines::{self, AttemptOutput};
use crate::error::Error;
use crate::extract;
use crate::judge::{failure_message, judge, render, validate_url};
use crate::probe::{self, Signals};

/// The chosen engine plus one retry on the next heavier engine.
const MAX_ATTEMPTS: usize = 2;

/// Shape of the content the caller wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Text,
    Markdown,
    Json,
}

impl OutputFormat {
    /// Parses a format name.
    pub fn parse(name: &str) -> Option<OutputFormat> {
        match name.trim().to_ascii_lowercase().as_str() {
            "text" => Some(OutputFormat::Text),
            "markdown" => Some(OutputFormat::Markdown),
            "json" => Some(OutputFormat::Json),
            _ => None,
        }
    }
}

/// One page to read.
#[derive(Debug, Clone, Default)]
pub struct ReadRequest {
    pub url: String,
    /// Forces one engine and disables escalation.
    pub engine: Option<Engine>,
    pub format: OutputFormat,
    /// Overrides the configured memory budget.
    pub max_memory_bytes: Option<u64>,
}

/// How an attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptStatus {
    Ok,
    BudgetExceeded,
    TimedOut,
    Failed,
    Unusable,
}

/// One attempt with one engine.
#[derive(Debug, Clone, Serialize)]
pub struct Attempt {
    pub engine: Engine,
    pub reason: Reason,
    pub status: AttemptStatus,
    pub detail: Option<String>,
    pub peak_rss_bytes: u64,
    pub duration_ms: u64,
}

/// What the probe saw, for the report.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ProbeSummary {
    pub ok: bool,
    pub status: Option<u16>,
    pub error: Option<String>,
    pub signals: Signals,
}

/// A page that was read.
#[derive(Debug, Clone, Serialize)]
pub struct ReadResult {
    pub url: String,
    pub final_url: Option<String>,
    pub title: Option<String>,
    pub content: String,
    pub engine: Engine,
    pub attempts: Vec<Attempt>,
    pub peak_rss_bytes: u64,
    pub duration_ms: u64,
    pub budget_bytes: u64,
    pub probe: ProbeSummary,
}

/// A page that could not be read, with everything that was tried.
#[derive(Debug, Clone, Serialize)]
pub struct ReadFailure {
    pub message: String,
    pub attempts: Vec<Attempt>,
    pub budget_bytes: u64,
    pub probe: ProbeSummary,
}

impl fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ReadFailure {}

/// Something that can read a page with a given engine. The binary uses
/// [`RealReader`]; tests substitute their own.
pub trait PageReader: Send + Sync {
    fn read_page(
        &self,
        engine: Engine,
        url: &str,
        cfg: &Config,
        budget_bytes: u64,
    ) -> Result<AttemptOutput, Error>;
}

/// Reads pages with the real engines.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealReader;

impl PageReader for RealReader {
    fn read_page(
        &self,
        engine: Engine,
        url: &str,
        cfg: &Config,
        budget_bytes: u64,
    ) -> Result<AttemptOutput, Error> {
        engines::read_page(engine, url, cfg, budget_bytes)
    }
}

/// Reads a page with the real engines.
pub fn read(req: &ReadRequest, cfg: &Config) -> Result<ReadResult, ReadFailure> {
    read_with(req, cfg, &RealReader)
}

/// Reads a page, trying at most two engines: the chosen one and the next heavier.
pub fn read_with(
    req: &ReadRequest,
    cfg: &Config,
    reader: &dyn PageReader,
) -> Result<ReadResult, ReadFailure> {
    let started = Instant::now();
    let budget_bytes = req.max_memory_bytes.unwrap_or(cfg.max_memory_bytes);

    if let Err(message) = validate_url(&req.url) {
        return Err(ReadFailure {
            message,
            attempts: Vec::new(),
            budget_bytes,
            probe: ProbeSummary::default(),
        });
    }

    let (summary, decision) = decide(req, cfg);
    let probe_text_len = summary.signals.text_len;
    let mut attempts = Vec::new();
    let mut engine = decision.engine;
    let mut reason = decision.reason;

    for _ in 0..MAX_ATTEMPTS {
        let attempt_started = Instant::now();
        let outcome = reader.read_page(engine, &req.url, cfg, budget_bytes);
        let duration_ms = attempt_started.elapsed().as_millis() as u64;

        let (status, detail, output) = match outcome {
            Ok(output) => match &output.error {
                Some(message) => (AttemptStatus::Failed, Some(message.clone()), Some(output)),
                None => {
                    let (status, detail) = judge(&output, probe_text_len, budget_bytes);
                    (status, detail, Some(output))
                }
            },
            Err(error) => (AttemptStatus::Failed, Some(error.to_string()), None),
        };
        attempts.push(Attempt {
            engine,
            reason,
            status,
            detail,
            peak_rss_bytes: output.as_ref().map_or(0, |output| output.peak_rss_bytes),
            duration_ms,
        });

        if status == AttemptStatus::Ok {
            let output = output.expect("an accepted attempt always has output");
            return Ok(ReadResult {
                url: req.url.clone(),
                final_url: output.content.final_url,
                title: output
                    .content
                    .title
                    .or_else(|| extract::title(&output.content.html)),
                content: render(&output.content.html, req.format),
                engine,
                attempts,
                peak_rss_bytes: output.peak_rss_bytes,
                duration_ms: started.elapsed().as_millis() as u64,
                budget_bytes,
                probe: summary,
            });
        }

        if req.engine.is_some() {
            break;
        }
        match engine.heavier() {
            Some(next) => {
                engine = next;
                reason = Reason::Escalated;
            }
            None => break,
        }
    }

    Err(ReadFailure {
        message: failure_message(&attempts, budget_bytes),
        attempts,
        budget_bytes,
        probe: summary,
    })
}

/// Everything about a read except the content, as pretty JSON.
pub fn metadata_json(result: &ReadResult) -> String {
    let mut value = serde_json::to_value(result).unwrap_or(serde_json::Value::Null);
    if let Some(object) = value.as_object_mut() {
        object.remove("content");
    }
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// The whole read, content included, as pretty JSON.
pub fn full_json(result: &ReadResult) -> String {
    serde_json::to_string_pretty(result).unwrap_or_default()
}

/// A failed read, with every attempt, as pretty JSON.
pub fn failure_json(failure: &ReadFailure) -> String {
    serde_json::to_string_pretty(failure).unwrap_or_default()
}

/// Probes the page and picks the first engine, unless the caller forced one.
fn decide(req: &ReadRequest, cfg: &Config) -> (ProbeSummary, Decision) {
    if let Some(engine) = req.engine {
        let summary = ProbeSummary {
            ok: false,
            status: None,
            error: Some("probe skipped: the engine was forced".to_string()),
            signals: Signals::default(),
        };
        return (
            summary,
            Decision {
                engine,
                reason: Reason::Forced,
            },
        );
    }
    let probe = probe::probe(&req.url, cfg);
    let summary = ProbeSummary {
        ok: probe.ok,
        status: probe.status,
        error: probe.error,
        signals: probe.signals.clone(),
    };
    let decision = classify::choose(&probe.signals, probe.ok);
    (summary, decision)
}

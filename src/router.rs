//! The router: probe, choose, attempt, escalate once, report.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::classify::{Engine, Reason};
use crate::config::Config;
use crate::engines::{self, AttemptOutput};
use crate::error::Error;
use crate::probe::{self, Probe, Signals};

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
    let _ = (
        req,
        cfg,
        reader,
        probe::analyze,
        Duration::from_secs(0),
        Probe::default(),
    );
    unimplemented!("TODO: probe, choose, attempt, escalate once, validate, report")
}

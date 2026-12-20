//! Actions probe: which engines can act on a page, not only read it.
//!
//! The probe serves its own fixture page from loopback, starts one engine in
//! CDP mode and runs a list of steps against the page: evaluate JavaScript,
//! type into a field, click an element, wait for an element, and read text or
//! an attribute. Every step is reported on its own, so an engine that cannot
//! carry one out shows exactly which step failed and why.

pub mod drive;
pub mod fixture;
pub mod launch;
pub mod steps;

use std::time::Instant;

use serde::Serialize;

use crate::classify::Engine;
use crate::config::Config;
use crate::engines::cli::tail;
use crate::error::Error;

pub use fixture::Fixture;
pub use launch::EngineProcess;
pub use steps::{Step, StepResult};

/// Default memory budget for one engine of an actions probe, in megabytes.
/// Chrome needs more than the router's default to stay alive.
pub const DEFAULT_BUDGET_MB: u64 = 1024;
/// Number of diagnostic lines kept from an engine that could not be driven.
const STDERR_TAIL_LINES: usize = 20;
/// How much of a value or an error the matrix prints.
const DETAIL_CHARS: usize = 90;

/// The plan the probe runs against the fixture: type, click, read what the
/// page did, and submit the form.
pub const PLAN: &[&str] = &[
    "evaluate document.title",
    "type #name | webdex",
    "read #name@data-typed",
    "click #agree",
    "click #choice",
    "click #go",
    "waitFor #done",
    "read #done",
    "click #send",
    "waitFor #sent",
    "read #sent",
];

/// The plan, parsed.
pub fn plan() -> Vec<Step> {
    PLAN.iter()
        .map(|line| Step::parse(line).expect("the built-in plan parses"))
        .collect()
}

/// What an engine proved it can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Every step ran: the engine can act on a page.
    Acts,
    /// Some steps ran and some failed.
    Partial,
    /// No step ran.
    Unsupported,
}

impl Verdict {
    /// The word the matrix prints.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Acts => "acts",
            Verdict::Partial => "partial",
            Verdict::Unsupported => "unsupported",
        }
    }
}

/// What one engine did with the plan.
#[derive(Debug, Clone, Serialize)]
pub struct EngineReport {
    pub engine: Engine,
    pub verdict: Verdict,
    pub steps: Vec<StepResult>,
    /// Why the engine could not be driven at all.
    pub error: Option<String>,
    /// Last lines of the engine's diagnostics.
    pub stderr_tail: String,
    pub peak_rss_bytes: u64,
    pub duration_ms: u64,
}

/// Serves the fixture and runs the plan with one engine.
pub fn probe(engine: Engine, cfg: &Config, budget_bytes: u64) -> Result<EngineReport, Error> {
    let fixture = Fixture::start()?;
    Ok(probe_url(
        engine,
        &fixture.url(),
        &plan(),
        cfg,
        budget_bytes,
    ))
}

/// Serves the fixture once and runs the plan with every engine.
pub fn probe_all(cfg: &Config, budget_bytes: u64) -> Result<Vec<EngineReport>, Error> {
    let fixture = Fixture::start()?;
    let url = fixture.url();
    let steps = plan();
    Ok(Engine::ALL
        .iter()
        .map(|engine| probe_url(*engine, &url, &steps, cfg, budget_bytes))
        .collect())
}

/// Runs `steps` against `url` with one engine. A step that fails is reported
/// and never stops the probe.
pub fn probe_url(
    engine: Engine,
    url: &str,
    steps: &[Step],
    cfg: &Config,
    budget_bytes: u64,
) -> EngineReport {
    let started = Instant::now();
    let mut report = EngineReport {
        engine,
        verdict: Verdict::Unsupported,
        steps: Vec::new(),
        error: None,
        stderr_tail: String::new(),
        peak_rss_bytes: 0,
        duration_ms: 0,
    };

    let process = match EngineProcess::start(engine, cfg, budget_bytes) {
        Ok(process) => process,
        Err(error) => {
            report.error = Some(error.to_string());
            report.duration_ms = started.elapsed().as_millis() as u64;
            return report;
        }
    };
    let outcome = drive_page(&process, url, steps, cfg);
    let budget_exceeded = process.budget_exceeded();
    let run = process.stop(cfg.timeout);
    report.peak_rss_bytes = run.peak_rss_bytes;
    report.stderr_tail = tail(&run.stderr, STDERR_TAIL_LINES);
    report.duration_ms = started.elapsed().as_millis() as u64;
    match outcome {
        Ok(results) => report.steps = results,
        Err(error) => report.error = Some(error.to_string()),
    }
    if budget_exceeded {
        report.error = Some("the engine went over the memory budget".to_string());
    }
    report.verdict = verdict(&report.steps);
    report
}

/// Opens a page on the engine and runs the steps on it.
fn drive_page(
    process: &EngineProcess,
    url: &str,
    steps: &[Step],
    cfg: &Config,
) -> Result<Vec<StepResult>, Error> {
    let mut client = process.open_page(cfg.timeout)?;
    drive::open_url(&mut client, url, cfg.timeout)?;
    Ok(drive::run_steps(&mut client, steps, cfg.timeout))
}

/// What the steps prove. An engine that could not be driven has no steps.
fn verdict(steps: &[StepResult]) -> Verdict {
    if steps.is_empty() {
        return Verdict::Unsupported;
    }
    let passed = steps.iter().filter(|step| step.ok).count();
    if passed == steps.len() {
        Verdict::Acts
    } else if passed == 0 {
        Verdict::Unsupported
    } else {
        Verdict::Partial
    }
}

/// The per-step matrix and the verdict of every engine.
pub fn matrix(reports: &[EngineReport]) -> String {
    let labels: Vec<String> = reports
        .iter()
        .map(|report| {
            report
                .steps
                .iter()
                .map(|step| step.step.clone())
                .collect::<Vec<_>>()
        })
        .max_by_key(Vec::len)
        .unwrap_or_default();
    let width = labels.iter().map(String::len).max().unwrap_or(4).max(4) + 2;
    let column = reports
        .iter()
        .map(|report| report.engine.name().len())
        .max()
        .unwrap_or(4)
        .max(4)
        + 2;

    let mut out = String::new();
    out.push_str(&format!("{:<width$}", "step"));
    for report in reports {
        out.push_str(&format!("{:<column$}", report.engine.name()));
    }
    out.push('\n');
    for (index, label) in labels.iter().enumerate() {
        out.push_str(&format!("{label:<width$}"));
        for report in reports {
            let cell = match report.steps.get(index) {
                Some(step) if step.ok => "ok",
                Some(_) => "FAIL",
                None => "-",
            };
            out.push_str(&format!("{cell:<column$}"));
        }
        out.push('\n');
    }

    for report in reports {
        let passed = report.steps.iter().filter(|step| step.ok).count();
        out.push_str(&format!(
            "\n{}: {} ({}/{} steps, peak {} MiB, {:.1} s)\n",
            report.engine.name(),
            report.verdict.word(),
            passed,
            report.steps.len(),
            report.peak_rss_bytes / (1024 * 1024),
            report.duration_ms as f64 / 1000.0,
        ));
        if let Some(error) = &report.error {
            out.push_str(&format!("  engine: {}\n", one_line(error)));
            if !report.stderr_tail.trim().is_empty() {
                out.push_str(&format!("  stderr: {}\n", one_line(&report.stderr_tail)));
            }
        }
        for step in &report.steps {
            let state = if step.ok { "ok  " } else { "FAIL" };
            let detail = step
                .error
                .as_deref()
                .or(step.value.as_deref())
                .unwrap_or_default();
            out.push_str(&format!(
                "  {state}  {:<28} {}\n",
                step.step,
                one_line(detail)
            ));
        }
    }
    out
}

/// One bounded line, so a value or an error never breaks the matrix.
fn one_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= DETAIL_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(DETAIL_CHARS).collect();
    format!("{cut}...")
}

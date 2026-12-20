//! Corpus runs: compare an engine with a reference engine on a list of pages.

use std::collections::HashMap;

use serde::Serialize;

use crate::classify::Engine;
use crate::config::Config;
use crate::engines::AttemptOutput;
use crate::error::Error;
use crate::extract;
use crate::judge::is_challenge;
use crate::router::PageReader;

/// Default similarity a page must reach to count as a pass.
pub const DEFAULT_THRESHOLD: f64 = 0.95;
/// Time zone a corpus run pins when the environment has none.
pub const CORPUS_TIMEZONE: &str = "UTC";
/// How much of an engine's diagnostics the report keeps.
const DIAGNOSTIC_CHARS: usize = 300;
/// Default memory budget for one page of a corpus run.
pub const DEFAULT_BUDGET_MB: u64 = 1024;

/// How a page ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    /// The engine's text is close enough to the reference's.
    Pass,
    /// The engine read the page, but its text differs too much.
    Fail,
    /// The engine could not read the page.
    EngineError,
    /// The reference could not read the page, so there is nothing to compare.
    ReferenceError,
}

/// One page of a corpus run.
#[derive(Debug, Clone, Serialize)]
pub struct PageReport {
    pub url: String,
    pub status: PageStatus,
    pub similarity: f64,
    pub engine_peak_rss_bytes: u64,
    pub engine_ms: u64,
    pub reference_peak_rss_bytes: u64,
    pub reference_ms: u64,
    pub reason: Option<String>,
}

/// What to compare and how.
#[derive(Debug, Clone)]
pub struct CorpusOptions {
    pub engine: Engine,
    pub reference: Engine,
    pub threshold: f64,
    pub budget_bytes: u64,
}

impl Default for CorpusOptions {
    fn default() -> Self {
        Self {
            engine: Engine::Obscura,
            reference: Engine::Chrome,
            threshold: DEFAULT_THRESHOLD,
            budget_bytes: DEFAULT_BUDGET_MB * 1024 * 1024,
        }
    }
}

/// The outcome of a whole corpus run.
#[derive(Debug, Clone, Serialize)]
pub struct CorpusReport {
    pub engine: Engine,
    pub reference: Engine,
    pub threshold: f64,
    pub pages: usize,
    pub compared: usize,
    pub passed: usize,
    pub failed: usize,
    pub excluded: usize,
    pub pass_rate: f64,
    pub median_engine_ms: u64,
    pub median_engine_peak_rss_bytes: u64,
    pub median_reference_ms: u64,
    pub median_reference_peak_rss_bytes: u64,
    pub results: Vec<PageReport>,
}

/// One side of a comparison: the normalized text and what it cost.
struct Side {
    text: String,
    peak_rss_bytes: u64,
    ms: u64,
}

/// Runs every URL through both engines and compares the visible text.
pub fn run(
    urls: &[String],
    options: &CorpusOptions,
    cfg: &Config,
    reader: &dyn PageReader,
) -> CorpusReport {
    let results: Vec<PageReport> = urls
        .iter()
        .map(|url| compare_page(url, options, cfg, reader))
        .collect();
    summarize(options, results)
}

/// Reads one page with both engines and compares them.
fn compare_page(
    url: &str,
    options: &CorpusOptions,
    cfg: &Config,
    reader: &dyn PageReader,
) -> PageReport {
    let reference = read_side(options.reference, url, cfg, options.budget_bytes, reader);
    let engine = read_side(options.engine, url, cfg, options.budget_bytes, reader);

    let empty = PageReport {
        url: url.to_string(),
        status: PageStatus::ReferenceError,
        similarity: 0.0,
        engine_peak_rss_bytes: 0,
        engine_ms: 0,
        reference_peak_rss_bytes: 0,
        reference_ms: 0,
        reason: None,
    };

    let reference = match reference {
        Ok(side) => side,
        Err(reason) => {
            return PageReport {
                reason: Some(format!("reference: {reason}")),
                ..empty
            };
        }
    };
    let engine = match engine {
        Ok(side) => side,
        Err(reason) => {
            return PageReport {
                status: PageStatus::EngineError,
                reference_peak_rss_bytes: reference.peak_rss_bytes,
                reference_ms: reference.ms,
                reason: Some(reason),
                ..empty
            };
        }
    };

    let similarity = text_similarity(&engine.text, &reference.text);
    let passed = similarity >= options.threshold;
    PageReport {
        url: url.to_string(),
        status: if passed {
            PageStatus::Pass
        } else {
            PageStatus::Fail
        },
        similarity,
        engine_peak_rss_bytes: engine.peak_rss_bytes,
        engine_ms: engine.ms,
        reference_peak_rss_bytes: reference.peak_rss_bytes,
        reference_ms: reference.ms,
        reason: (!passed).then(|| {
            format!(
                "similarity {similarity:.3} is below the threshold {:.3}",
                options.threshold
            )
        }),
    }
}

/// Reads a page with one engine and returns its normalized visible text.
fn read_side(
    engine: Engine,
    url: &str,
    cfg: &Config,
    budget_bytes: u64,
    reader: &dyn PageReader,
) -> Result<Side, String> {
    let output: AttemptOutput = reader
        .read_page(engine, url, cfg, budget_bytes)
        .map_err(|error: Error| error.to_string())?;
    if output.budget_exceeded {
        return Err(format!(
            "the engine went over the memory budget{}",
            diagnostics(&output)
        ));
    }
    if output.timed_out {
        return Err(format!(
            "the engine hit the time limit{}",
            diagnostics(&output)
        ));
    }
    if let Some(message) = output.error.clone() {
        return Err(format!("{message}{}", diagnostics(&output)));
    }
    if let Some(code) = output.exit_code
        && code != 0
    {
        return Err(format!(
            "the engine exited with code {code}{}",
            diagnostics(&output)
        ));
    }
    if is_challenge(&output.content.html) {
        return Err(format!(
            "the engine returned a bot challenge page{}",
            diagnostics(&output)
        ));
    }
    let text = extract::to_comparable_text(&output.content.html);
    if text.trim().is_empty() {
        return Err(format!(
            "the engine returned no visible text{}",
            diagnostics(&output)
        ));
    }
    Ok(Side {
        text: normalize(&text),
        peak_rss_bytes: output.peak_rss_bytes,
        ms: output.duration.as_millis() as u64,
    })
}

/// What the engine printed while it failed, on one bounded line, so a page that
/// does not load carries its error into the report.
fn diagnostics(output: &AttemptOutput) -> String {
    let tail = output.stderr_tail.trim();
    if tail.is_empty() {
        return String::new();
    }
    let flat = tail.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = flat.chars().take(DIAGNOSTIC_CHARS).collect();
    format!(": {cut}")
}

/// Lowercases the text and collapses every run of whitespace into one space.
pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Similarity of two texts as the multiset Jaccard index of their words: the
/// words they share divided by the words they have between them. It is 1.0 for
/// identical texts and 0.0 when they share nothing.
pub fn text_similarity(left: &str, right: &str) -> f64 {
    let mut counts: HashMap<&str, (u64, u64)> = HashMap::new();
    for word in left.split_whitespace() {
        counts.entry(word).or_default().0 += 1;
    }
    for word in right.split_whitespace() {
        counts.entry(word).or_default().1 += 1;
    }
    let mut shared = 0u64;
    let mut total = 0u64;
    for (left_count, right_count) in counts.values() {
        shared += left_count.min(right_count);
        total += left_count.max(right_count);
    }
    if total == 0 {
        return 1.0;
    }
    shared as f64 / total as f64
}

/// Adds up the results and fills in the summary figures.
fn summarize(options: &CorpusOptions, results: Vec<PageReport>) -> CorpusReport {
    let pages = results.len();
    let passed = results
        .iter()
        .filter(|page| page.status == PageStatus::Pass)
        .count();
    let failed = results
        .iter()
        .filter(|page| matches!(page.status, PageStatus::Fail | PageStatus::EngineError))
        .count();
    let excluded = pages - passed - failed;
    let compared = passed + failed;

    let engine_ms: Vec<u64> = results.iter().map(|page| page.engine_ms).collect();
    let engine_peaks: Vec<u64> = results
        .iter()
        .map(|page| page.engine_peak_rss_bytes)
        .collect();
    let reference_ms: Vec<u64> = results.iter().map(|page| page.reference_ms).collect();
    let reference_peaks: Vec<u64> = results
        .iter()
        .map(|page| page.reference_peak_rss_bytes)
        .collect();

    CorpusReport {
        engine: options.engine,
        reference: options.reference,
        threshold: options.threshold,
        pages,
        compared,
        passed,
        failed,
        excluded,
        pass_rate: if compared == 0 {
            0.0
        } else {
            passed as f64 / compared as f64
        },
        median_engine_ms: median(engine_ms),
        median_engine_peak_rss_bytes: median(engine_peaks),
        median_reference_ms: median(reference_ms),
        median_reference_peak_rss_bytes: median(reference_peaks),
        results,
    }
}

/// Lower median of a list of numbers; 0 for an empty list.
fn median(mut values: Vec<u64>) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    values[(values.len() - 1) / 2]
}

/// The time zone a corpus run has to pin, or `None` when the environment
/// already sets one. Obscura chooses a zone of its own when the environment
/// has none and Chrome uses the host's, so a date rendered from the local
/// time would differ between the two engines for no engine reason.
pub fn timezone_to_pin(current: Option<&std::ffi::OsStr>) -> Option<&'static str> {
    current.is_none().then_some(CORPUS_TIMEZONE)
}

/// Reads the URLs of a corpus file: one per line, `#` starts a comment.
pub fn read_urls(content: &str) -> Vec<String> {
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

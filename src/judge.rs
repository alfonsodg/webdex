//! Deciding whether an attempt produced a usable page, and how to render it.

use crate::engines::AttemptOutput;
use crate::extract;
use crate::router::{Attempt, AttemptStatus, OutputFormat};

/// A rendered page with less than a tenth of the probe's text looks broken.
const COLLAPSE_RATIO: usize = 10;
/// The probe must have seen at least this much text for the collapse check.
const COLLAPSE_MIN_PROBE_TEXT: usize = 200;
/// Markers that only a challenge page carries.
const CHALLENGE_MARKERS: [&str; 4] = [
    "cf-chl-bypass",
    "challenge-platform",
    "datadome",
    "enable javascript and cookies to continue",
];
/// Captcha widgets that ordinary pages embed as well, so they only count on a
/// short page. A news site with a reCAPTCHA badge is not a challenge page.
const WIDGET_MARKERS: [&str; 2] = ["g-recaptcha", "hcaptcha"];
/// A document with less visible text than this is short enough to be an
/// interstitial rather than an article that happens to mention one.
const BLOCK_PAGE_MAX_TEXT: usize = 2_000;
/// Words an interstitial uses to say the request was refused.
const BLOCK_MARKERS: [&str; 21] = [
    "403 forbidden",
    "access denied",
    "oh noes",
    "attention required",
    "are you a robot",
    "verify you are human",
    "unusual traffic",
    "unusual activity from your computer network",
    "request blocked",
    "you have been blocked",
    "bot detection",
    "you don't have permission to access",
    "request rate threshold exceeded",
    "automated access to our sites",
    "client challenge",
    "javascript is disabled in your browser",
    "drag the slider to verify",
    "verify to ensure normal access",
    "the requested url was rejected",
    "pardon our interruption",
    "sorry, you have been blocked",
];

/// Whether a rendered document is a bot challenge page.
pub fn is_challenge(html: &str) -> bool {
    has_challenge_marker(html) || is_block_page(html, &extract::to_text(html))
}

/// Whether the document carries one of the markers only a challenge page has.
fn has_challenge_marker(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    CHALLENGE_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

/// Whether a short document says the request was refused. The words are looked
/// for in the visible text and in the title, and only count on a short page, so
/// an article about HTTP 403 stays a page.
fn is_block_page(html: &str, text: &str) -> bool {
    if text.len() >= BLOCK_PAGE_MAX_TEXT {
        return false;
    }
    let lower_html = html.to_ascii_lowercase();
    if WIDGET_MARKERS
        .iter()
        .any(|marker| lower_html.contains(marker))
    {
        return true;
    }
    let mut haystack = text.to_ascii_lowercase();
    if let Some(title) = extract::title(html) {
        haystack.push(' ');
        haystack.push_str(&title.to_ascii_lowercase());
    }
    BLOCK_MARKERS.iter().any(|marker| haystack.contains(marker))
}

/// Decides whether an attempt produced a usable page.
pub fn judge(
    output: &AttemptOutput,
    probe_text_len: usize,
    budget_bytes: u64,
) -> (AttemptStatus, Option<String>) {
    if output.budget_exceeded {
        let detail = format!(
            "exceeded the memory budget: peak {} of {}",
            mib(output.peak_rss_bytes),
            mib(budget_bytes)
        );
        return (AttemptStatus::BudgetExceeded, Some(detail));
    }
    if output.timed_out {
        return (
            AttemptStatus::TimedOut,
            Some("the engine hit the time limit".to_string()),
        );
    }
    if let Some(code) = output.exit_code
        && code != 0
    {
        let detail = if output.stderr_tail.is_empty() {
            format!("the engine exited with code {code}")
        } else {
            format!("the engine exited with code {code}: {}", output.stderr_tail)
        };
        return (AttemptStatus::Failed, Some(detail));
    }
    let html = &output.content.html;
    if html.trim().is_empty() {
        let detail = if output.stderr_tail.is_empty() {
            "the engine returned no document".to_string()
        } else {
            format!("the engine returned no document: {}", output.stderr_tail)
        };
        return (AttemptStatus::Unusable, Some(detail));
    }
    let text = extract::to_text(html);
    if has_challenge_marker(html) || is_block_page(html, &text) {
        return (
            AttemptStatus::Unusable,
            Some("the engine returned a bot challenge page".to_string()),
        );
    }
    if text.trim().is_empty() {
        return (
            AttemptStatus::Unusable,
            Some("the document has no visible text".to_string()),
        );
    }
    if probe_text_len >= COLLAPSE_MIN_PROBE_TEXT && text.len() < probe_text_len / COLLAPSE_RATIO {
        let detail = format!(
            "the rendered text collapsed to {} characters of the {} the probe saw",
            text.len(),
            probe_text_len
        );
        return (AttemptStatus::Unusable, Some(detail));
    }
    (AttemptStatus::Ok, None)
}

/// Renders the document in the shape the caller asked for. JSON is assembled
/// by the caller from the whole result, so it carries the text here.
pub fn render(html: &str, format: OutputFormat) -> String {
    match format {
        OutputFormat::Markdown => extract::to_markdown(html),
        OutputFormat::Text | OutputFormat::Json => extract::to_text(html),
    }
}

/// Only http and https pages can be read.
pub fn validate_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|error| format!("invalid URL: {error}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(()),
        other => Err(format!("unsupported URL scheme: {other}")),
    }
}

/// One line per attempt, so the reason for the failure is visible.
pub fn failure_message(attempts: &[Attempt], budget_bytes: u64) -> String {
    if attempts.is_empty() {
        return "the page could not be read".to_string();
    }
    let parts: Vec<String> = attempts
        .iter()
        .map(|attempt| {
            format!(
                "{} {}",
                attempt.engine.name(),
                attempt.detail.as_deref().unwrap_or("failed")
            )
        })
        .collect();
    format!(
        "no engine could read the page (budget {}): {}",
        mib(budget_bytes),
        parts.join("; ")
    )
}

/// Bytes as whole mebibytes.
fn mib(bytes: u64) -> String {
    format!("{} MiB", bytes / (1024 * 1024))
}

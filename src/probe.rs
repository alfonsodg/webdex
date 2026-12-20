//! HTTP probe: reads the page without a browser and extracts the signals the
//! classifier needs.

use serde::Serialize;

use crate::config::Config;

/// What the probe learned about a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Signals {
    /// Length of the visible text, in characters.
    pub text_len: usize,
    /// Total size of inline scripts, in bytes.
    pub script_bytes: usize,
    /// Number of external scripts.
    pub external_scripts: usize,
    /// The page needs JavaScript to show its content.
    pub needs_javascript: bool,
    /// The page uses APIs the light engines do not implement.
    pub exotic_apis: bool,
    /// The page looks bot-protected.
    pub bot_protection: bool,
}

/// Result of the plain HTTP request.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// The request succeeded and returned an HTML document.
    pub ok: bool,
    /// HTTP status code, when there was a response.
    pub status: Option<u16>,
    /// Content-Type header, when there was a response.
    pub content_type: Option<String>,
    /// Response body, truncated to a bounded size.
    pub body: String,
    /// Signals extracted from the body.
    pub signals: Signals,
    /// Why the probe did not succeed, when it did not.
    pub error: Option<String>,
}

/// Extracts the classification signals from an HTML document.
pub fn analyze(html: &str) -> Signals {
    unimplemented!("TODO: compute text length, script weight and markers")
}

/// Fetches the URL with a plain HTTP client and analyzes the body.
pub fn probe(url: &str, cfg: &Config) -> Probe {
    unimplemented!("TODO: HTTP GET and analyze")
}

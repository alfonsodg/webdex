//! Engine adapters: each one turns "read this URL" into a child process.

pub mod cli;
pub mod tinybrowser;

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::classify::Engine;
use crate::config::Config;
use crate::error::Error;

/// What an engine returned for a page.
#[derive(Debug, Clone, Default)]
pub struct PageContent {
    /// Rendered HTML, after the engine ran the page's JavaScript.
    pub html: String,
    /// Document title, when the engine reports one.
    pub title: Option<String>,
    /// URL after redirects, when the engine reports one.
    pub final_url: Option<String>,
}

/// Result of one attempt with one engine.
#[derive(Debug, Clone, Default)]
pub struct AttemptOutput {
    pub content: PageContent,
    /// Highest sampled resident memory of the engine's process tree, in bytes.
    pub peak_rss_bytes: u64,
    pub duration: Duration,
    /// The engine went over the memory budget and was killed.
    pub budget_exceeded: bool,
    /// The engine hit the time limit and was killed.
    pub timed_out: bool,
    /// Exit code, when the engine ran as a one-shot command.
    pub exit_code: Option<i32>,
    /// Last lines of the engine's diagnostics, for the report.
    pub stderr_tail: String,
    /// Why the attempt failed after the engine had already started. The peak
    /// memory and the duration are still reported.
    pub error: Option<String>,
}

/// Reads a page with the given engine.
pub fn read_page(
    engine: Engine,
    url: &str,
    cfg: &Config,
    budget_bytes: u64,
) -> Result<AttemptOutput, Error> {
    match engine {
        Engine::Tinybrowser => tinybrowser::read_tinybrowser(url, cfg, budget_bytes),
        Engine::Lightpanda => cli::read_lightpanda(url, cfg, budget_bytes),
        Engine::Obscura => cli::read_obscura(url, cfg, budget_bytes),
        Engine::Chrome => cli::read_chrome(url, cfg, budget_bytes),
    }
}

/// Resolves the program configured for an engine: an explicit path is used as
/// is, a bare name is looked up in `PATH`.
pub fn resolve_binary(cfg: &Config, engine: Engine) -> Option<PathBuf> {
    let program = cfg.binary_for(engine);
    let path = Path::new(program);
    if path.is_absolute() || program.contains('/') {
        return path.is_file().then(|| path.to_path_buf());
    }
    let search_path = std::env::var_os("PATH")?;
    std::env::split_paths(&search_path)
        .map(|directory| directory.join(program))
        .find(|candidate| candidate.is_file())
}

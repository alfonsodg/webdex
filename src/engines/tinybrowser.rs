//! Adapter for tinybrowser, which has no one-shot command and is driven over CDP.

use crate::config::Config;
use crate::engines::AttemptOutput;
use crate::error::Error;

/// Starts `tinybrowser daemon serve`, opens the URL in a new page target and
/// reads the rendered document through the page's DevTools WebSocket.
pub fn read_tinybrowser(
    url: &str,
    cfg: &Config,
    budget_bytes: u64,
) -> Result<AttemptOutput, Error> {
    unimplemented!("TODO: daemon, /json/new, CDP evaluate, cleanup")
}

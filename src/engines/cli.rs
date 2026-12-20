//! Adapters for the engines that read a page with a one-shot command.

use crate::config::Config;
use crate::engines::AttemptOutput;
use crate::error::Error;

/// `lightpanda fetch <url> --dump html`
pub fn read_lightpanda(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    unimplemented!("TODO: build the command, run it monitored, parse stdout")
}

/// `obscura fetch <url> --dump html`
pub fn read_obscura(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    unimplemented!("TODO: build the command, run it monitored, parse stdout")
}

/// `chrome-headless-shell --headless --dump-dom <url>`
pub fn read_chrome(url: &str, cfg: &Config, budget_bytes: u64) -> Result<AttemptOutput, Error> {
    unimplemented!("TODO: build the command with a throwaway profile, run it monitored")
}

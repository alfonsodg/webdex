//! Configuration: every value has a documented default and an environment override.

use std::path::PathBuf;
use std::time::Duration;

use crate::classify::Engine;

/// Runtime configuration. Build it with [`Config::from_env`] in the binary or
/// with [`Config::default`] plus field overrides in tests.
#[derive(Debug, Clone)]
pub struct Config {
    /// Program used for the tinybrowser engine.
    pub tinybrowser_bin: String,
    /// Program used for the Lightpanda engine.
    pub lightpanda_bin: String,
    /// Program used for the Obscura engine.
    pub obscura_bin: String,
    /// Program used for the Chrome headless shell engine.
    pub chrome_bin: String,
    /// Memory budget for one attempt, in bytes.
    pub max_memory_bytes: u64,
    /// Wall-clock limit for one attempt.
    pub timeout: Duration,
    /// Wall-clock limit for the HTTP probe.
    pub probe_timeout: Duration,
    /// User-Agent sent by the probe.
    pub user_agent: String,
    /// Whether engines may reach loopback and private networks.
    pub allow_private_network: bool,
    /// Extra arguments appended to the Chrome command line.
    pub chrome_args: Vec<String>,
    /// Directory for throwaway engine state (profiles, user data).
    pub tmp_dir: PathBuf,
}

impl Config {
    /// Reads every `WEBDEX_*` environment variable, falling back to the defaults.
    pub fn from_env() -> Config {
        unimplemented!("TODO: read WEBDEX_* environment variables")
    }

    /// Program configured for an engine.
    pub fn binary_for(&self, engine: Engine) -> &str {
        unimplemented!("TODO: return the binary of the engine")
    }
}

impl Default for Config {
    fn default() -> Self {
        unimplemented!("TODO: documented defaults")
    }
}

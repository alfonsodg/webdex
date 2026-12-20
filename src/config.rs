//! Configuration: every value has a documented default and an environment override.

use std::path::PathBuf;
use std::time::Duration;

use crate::classify::Engine;

/// Default memory budget for one attempt, in megabytes.
pub const DEFAULT_MAX_MEMORY_MB: u64 = 256;
/// Default wall-clock limit for one attempt, in seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;
/// Default wall-clock limit for the HTTP probe, in seconds.
pub const DEFAULT_PROBE_TIMEOUT_SECS: u64 = 10;
/// Default virtual time Chrome advances before dumping the DOM, in milliseconds.
pub const DEFAULT_CHROME_VIRTUAL_TIME_MS: u64 = 5_000;
/// Default User-Agent of the probe. Override it with `WEBDEX_USER_AGENT`.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";

/// Runtime configuration. Build it with [`Config::from_env`] in the binary or
/// with [`Config::default`] plus field overrides in tests.
#[derive(Debug, Clone)]
pub struct Config {
    /// Program used for the tinybrowser engine (`WEBDEX_TINYBROWSER_BIN`).
    pub tinybrowser_bin: String,
    /// Program used for the Lightpanda engine (`WEBDEX_LIGHTPANDA_BIN`).
    pub lightpanda_bin: String,
    /// Program used for the Obscura engine (`WEBDEX_OBSCURA_BIN`).
    pub obscura_bin: String,
    /// Program used for the Chrome headless shell engine (`WEBDEX_CHROME_BIN`).
    pub chrome_bin: String,
    /// Memory budget for one attempt, in bytes (`WEBDEX_MAX_MEMORY_MB`).
    pub max_memory_bytes: u64,
    /// Wall-clock limit for one attempt (`WEBDEX_TIMEOUT_SECS`).
    pub timeout: Duration,
    /// Wall-clock limit for the HTTP probe (`WEBDEX_PROBE_TIMEOUT_SECS`).
    pub probe_timeout: Duration,
    /// User-Agent sent by the probe (`WEBDEX_USER_AGENT`).
    pub user_agent: String,
    /// Whether engines may reach loopback and private networks
    /// (`WEBDEX_ALLOW_PRIVATE_NETWORK`).
    pub allow_private_network: bool,
    /// Extra arguments appended to the Chrome command line (`WEBDEX_CHROME_ARGS`).
    pub chrome_args: Vec<String>,
    /// Virtual time Chrome advances before dumping the DOM, in milliseconds
    /// (`WEBDEX_CHROME_VIRTUAL_TIME_MS`). A longer budget lets the page finish
    /// hydrating before the DOM is dumped.
    pub chrome_virtual_time_ms: u64,
    /// Directory for throwaway engine state (`WEBDEX_TMPDIR`).
    pub tmp_dir: PathBuf,
}

impl Config {
    /// Reads every `WEBDEX_*` environment variable, falling back to the defaults.
    /// Values that cannot be parsed are ignored, so a typo never breaks a run.
    pub fn from_env() -> Config {
        let mut cfg = Config::default();
        if let Some(value) = env_string("WEBDEX_TINYBROWSER_BIN") {
            cfg.tinybrowser_bin = value;
        }
        if let Some(value) = env_string("WEBDEX_LIGHTPANDA_BIN") {
            cfg.lightpanda_bin = value;
        }
        if let Some(value) = env_string("WEBDEX_OBSCURA_BIN") {
            cfg.obscura_bin = value;
        }
        if let Some(value) = env_string("WEBDEX_CHROME_BIN") {
            cfg.chrome_bin = value;
        }
        if let Some(megabytes) = env_u64("WEBDEX_MAX_MEMORY_MB") {
            cfg.max_memory_bytes = megabytes.saturating_mul(1024 * 1024);
        }
        if let Some(seconds) = env_u64("WEBDEX_TIMEOUT_SECS") {
            cfg.timeout = Duration::from_secs(seconds);
        }
        if let Some(seconds) = env_u64("WEBDEX_PROBE_TIMEOUT_SECS") {
            cfg.probe_timeout = Duration::from_secs(seconds);
        }
        if let Some(value) = env_string("WEBDEX_USER_AGENT") {
            cfg.user_agent = value;
        }
        cfg.allow_private_network = env_flag("WEBDEX_ALLOW_PRIVATE_NETWORK");
        if let Some(value) = env_string("WEBDEX_CHROME_ARGS") {
            cfg.chrome_args
                .extend(value.split_whitespace().map(str::to_string));
        }
        if let Some(milliseconds) = env_u64("WEBDEX_CHROME_VIRTUAL_TIME_MS") {
            cfg.chrome_virtual_time_ms = milliseconds;
        }
        if let Some(value) = env_string("WEBDEX_TMPDIR") {
            cfg.tmp_dir = PathBuf::from(value);
        }
        cfg
    }

    /// Program configured for an engine.
    pub fn binary_for(&self, engine: Engine) -> &str {
        match engine {
            Engine::Tinybrowser => &self.tinybrowser_bin,
            Engine::Lightpanda => &self.lightpanda_bin,
            Engine::Obscura => &self.obscura_bin,
            Engine::Chrome => &self.chrome_bin,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tinybrowser_bin: "tinybrowser".to_string(),
            lightpanda_bin: "lightpanda".to_string(),
            obscura_bin: "obscura".to_string(),
            chrome_bin: "chrome-headless-shell".to_string(),
            max_memory_bytes: DEFAULT_MAX_MEMORY_MB * 1024 * 1024,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            probe_timeout: Duration::from_secs(DEFAULT_PROBE_TIMEOUT_SECS),
            user_agent: DEFAULT_USER_AGENT.to_string(),
            allow_private_network: false,
            chrome_args: Vec::new(),
            chrome_virtual_time_ms: DEFAULT_CHROME_VIRTUAL_TIME_MS,
            tmp_dir: std::env::temp_dir(),
        }
    }
}

fn env_string(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn env_u64(name: &str) -> Option<u64> {
    env_string(name)?.trim().parse().ok()
}

fn env_flag(name: &str) -> bool {
    matches!(
        env_string(name)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

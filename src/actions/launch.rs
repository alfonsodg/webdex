//! Starting one engine in CDP mode and opening a page session on it.

use std::fs;
use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cdp::CdpClient;
use crate::classify::Engine;
use crate::config::Config;
use crate::engines::cli::unique_dir;
use crate::error::Error;
use crate::runner::{CommandSpec, Monitored, RunOutcome};

/// How often the endpoint of a starting engine is polled.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Chrome's window, the same 1280x720 CSS viewport the read adapter uses.
const CHROME_WINDOW: &str = "1280,720";
/// Renderer processes allowed to the tinybrowser daemon.
const RENDERER_PROCESS_LIMIT: &str = "2";
/// How much of an HTTP answer is read.
const MAX_ANSWER_BYTES: u64 = 64 * 1024;

/// An engine running in CDP mode, with the base URL of its HTTP endpoint.
pub struct EngineProcess {
    engine: Engine,
    monitored: Monitored,
    base: String,
    workdir: Option<PathBuf>,
}

impl EngineProcess {
    /// Starts the engine on a free port and waits until its endpoint answers.
    pub fn start(engine: Engine, cfg: &Config, budget_bytes: u64) -> Result<EngineProcess, Error> {
        if engine == Engine::Tinybrowser {
            return start_tinybrowser(cfg, budget_bytes);
        }
        let port = free_port()?;
        let (spec, workdir) = served_command(engine, cfg, port)?;
        let monitored = Monitored::spawn(&spec, budget_bytes)?;
        Ok(EngineProcess {
            engine,
            monitored,
            base: format!("http://{}:{port}", Ipv4Addr::LOCALHOST),
            workdir,
        })
    }

    /// Opens a page target on the engine and returns a client attached to it.
    pub fn open_page(&self, timeout: Duration) -> Result<CdpClient, Error> {
        let version = self.wait_for_version(timeout)?;
        let url = version
            .get("webSocketDebuggerUrl")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Cdp(format!("the endpoint answered {version}")))?;
        let mut client = CdpClient::connect(url, timeout)?;
        let created = client.call("Target.createTarget", json!({ "url": "about:blank" }))?;
        let target = created
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Cdp(format!("Target.createTarget answered {created}")))?;
        let attached = client.call(
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
        )?;
        let session = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Cdp(format!("Target.attachToTarget answered {attached}")))?;
        Ok(client.with_session(session))
    }

    /// Whether the memory watch stopped the engine.
    pub fn budget_exceeded(&self) -> bool {
        self.monitored.budget_exceeded()
    }

    /// Stops the engine, removes its throwaway state and returns what the run
    /// cost.
    pub fn stop(mut self, timeout: Duration) -> RunOutcome {
        self.monitored.kill_group();
        let outcome = self.monitored.finish(timeout).unwrap_or_default();
        if let Some(workdir) = &self.workdir {
            let _ = fs::remove_dir_all(workdir);
        }
        outcome
    }

    /// Waits until the engine answers its version endpoint.
    fn wait_for_version(&self, timeout: Duration) -> Result<Value, Error> {
        let agent = agent(timeout);
        let url = format!("{}/json/version", self.base);
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(body) = fetch(&agent, &url)
                && let Ok(value) = serde_json::from_str::<Value>(&body)
            {
                return Ok(value);
            }
            if Instant::now() >= deadline {
                return Err(Error::Engine {
                    engine: self.engine.name().to_string(),
                    message: format!("{url} never answered"),
                });
            }
            thread::sleep(POLL_INTERVAL);
        }
    }
}

/// Command line of an engine that serves CDP on a fixed port, and the
/// throwaway directory it leaves behind.
fn served_command(
    engine: Engine,
    cfg: &Config,
    port: u16,
) -> Result<(CommandSpec, Option<PathBuf>), Error> {
    let port = port.to_string();
    let host = Ipv4Addr::LOCALHOST.to_string();
    Ok(match engine {
        Engine::Lightpanda => (
            CommandSpec::new(&cfg.lightpanda_bin).args([
                "serve",
                "--host",
                host.as_str(),
                "--port",
                port.as_str(),
            ]),
            None,
        ),
        Engine::Obscura => (
            CommandSpec::new(&cfg.obscura_bin)
                .args(["serve", "--port", port.as_str()])
                // The probe only ever points the engine at its own fixture.
                .arg("--allow-private-network"),
            None,
        ),
        Engine::Chrome => {
            let profile = unique_dir(&cfg.tmp_dir, "webdex-actions-chrome")?;
            let mut spec = CommandSpec::new(&cfg.chrome_bin)
                .arg("--headless")
                .arg("--disable-gpu")
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg(format!("--remote-debugging-port={port}"))
                .arg(format!("--window-size={CHROME_WINDOW}"))
                .arg("about:blank");
            for extra in &cfg.chrome_args {
                spec = spec.arg(extra);
            }
            (spec, Some(profile))
        }
        Engine::Tinybrowser => {
            return Err(Error::Config(
                "tinybrowser is started as a daemon".to_string(),
            ));
        }
    })
}

/// Starts the tinybrowser daemon and waits until it reports itself ready.
fn start_tinybrowser(cfg: &Config, budget_bytes: u64) -> Result<EngineProcess, Error> {
    let workdir = unique_dir(&cfg.tmp_dir, "webdex-actions-tinybrowser")?;
    let profile = format!("webdex-actions-{}", std::process::id());
    let spec = CommandSpec::new(&cfg.tinybrowser_bin)
        .args([
            "daemon",
            "serve",
            "--profile",
            profile.as_str(),
            "--port",
            "0",
            "--log-level",
            "warn",
        ])
        .env("XDG_DATA_HOME", workdir.join("data").to_string_lossy())
        .env("XDG_RUNTIME_DIR", workdir.join("run").to_string_lossy())
        .env("TINYBROWSER_RENDERER_PROCESS_LIMIT", RENDERER_PROCESS_LIMIT);
    let mut monitored = Monitored::spawn(&spec, budget_bytes)?;
    match tinybrowser_endpoint(&mut monitored, cfg) {
        Ok(base) => Ok(EngineProcess {
            engine: Engine::Tinybrowser,
            monitored,
            base,
            workdir: Some(workdir),
        }),
        Err(error) => {
            monitored.kill_group();
            let _ = monitored.finish(cfg.timeout);
            let _ = fs::remove_dir_all(&workdir);
            Err(error)
        }
    }
}

/// Reads the endpoint the daemon prints and waits until it is ready.
fn tinybrowser_endpoint(monitored: &mut Monitored, cfg: &Config) -> Result<String, Error> {
    let Some(line) = monitored.stdout_line(cfg.timeout) else {
        return Err(daemon_error("the daemon did not report its endpoint"));
    };
    let ready: Value = serde_json::from_str(line.trim())
        .map_err(|error| daemon_error(format!("unreadable daemon endpoint: {error}")))?;
    let base = ready
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| daemon_error("the daemon endpoint has no url"))?
        .to_string();
    wait_ready(&agent(cfg.timeout), &base, cfg.timeout)?;
    Ok(base)
}

/// Waits until the daemon answers its readiness probe.
fn wait_ready(agent: &ureq::Agent, base: &str, timeout: Duration) -> Result<(), Error> {
    let url = format!("{base}/status");
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(body) = fetch(agent, &url)
            && body.contains("\"ready\":true")
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(daemon_error("the daemon never became ready"));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// A failure of the tinybrowser daemon.
fn daemon_error(message: impl Into<String>) -> Error {
    Error::Engine {
        engine: Engine::Tinybrowser.name().to_string(),
        message: message.into(),
    }
}

/// Reads a small HTTP answer, or `None` when the endpoint does not answer.
fn fetch(agent: &ureq::Agent, url: &str) -> Option<String> {
    let mut response = agent.get(url).call().ok()?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER_BYTES)
        .read_to_string()
        .ok()
}

/// An HTTP agent that gives up after `timeout`.
fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// A port nothing listens on yet. The engine binds it right after, so another
/// process could still take it in between; on a test host that is unlikely.
fn free_port() -> Result<u16, Error> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

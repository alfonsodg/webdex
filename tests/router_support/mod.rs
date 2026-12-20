#![allow(dead_code)]
//! A page reader the router tests can script, plus the attempt results it
//! hands back.

use std::sync::Mutex;
use std::time::Duration;

use webdex::classify::Engine;
use webdex::config::Config;
use webdex::engines::{AttemptOutput, PageContent};
use webdex::error::Error;
use webdex::router::{OutputFormat, PageReader, ReadRequest};

/// Records every call and answers with a scripted result per engine.
pub struct FakeReader {
    calls: Mutex<Vec<(Engine, u64)>>,
    behaviour: Box<dyn Fn(Engine) -> Result<AttemptOutput, Error> + Send + Sync>,
}

impl FakeReader {
    /// Builds a reader whose answer for each engine comes from `behaviour`.
    pub fn new(
        behaviour: impl Fn(Engine) -> Result<AttemptOutput, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            behaviour: Box::new(behaviour),
        }
    }

    /// Every `(engine, budget)` pair the router asked for, in order.
    pub fn calls(&self) -> Vec<(Engine, u64)> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl PageReader for FakeReader {
    fn read_page(
        &self,
        engine: Engine,
        _url: &str,
        _cfg: &Config,
        budget_bytes: u64,
    ) -> Result<AttemptOutput, Error> {
        self.calls
            .lock()
            .expect("calls lock")
            .push((engine, budget_bytes));
        (self.behaviour)(engine)
    }
}

/// A successful attempt that returned `html`.
pub fn ok_output(html: &str) -> AttemptOutput {
    AttemptOutput {
        content: PageContent {
            html: html.to_string(),
            title: None,
            final_url: None,
        },
        peak_rss_bytes: 12 * 1024 * 1024,
        duration: Duration::from_millis(5),
        ..AttemptOutput::default()
    }
}

/// An attempt that went over the memory budget.
pub fn breached_output() -> AttemptOutput {
    AttemptOutput {
        budget_exceeded: true,
        peak_rss_bytes: 300 * 1024 * 1024,
        duration: Duration::from_millis(50),
        ..AttemptOutput::default()
    }
}

/// An attempt that failed after the engine had started, with its peak recorded.
pub fn failed_output(message: &str) -> AttemptOutput {
    AttemptOutput {
        peak_rss_bytes: 40 * 1024 * 1024,
        duration: Duration::from_millis(120),
        error: Some(message.to_string()),
        ..AttemptOutput::default()
    }
}

/// A plain request for `url` in text format.
pub fn request(url: &str) -> ReadRequest {
    ReadRequest {
        url: url.to_string(),
        engine: None,
        format: OutputFormat::Text,
        max_memory_bytes: None,
    }
}

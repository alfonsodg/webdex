//! webdex — a router that picks the lightest headless browser engine for each page.
//!
//! The router probes a URL with a plain HTTP request, classifies the page, and
//! launches the lightest engine that can read it. Every attempt is measured:
//! the resident memory of the whole process tree is sampled while the engine
//! runs, and an attempt that goes over the budget is stopped and retried once
//! on the next heavier engine.

pub mod actions;
pub mod cdp;
pub mod classify;
pub mod config;
pub mod corpus;
pub mod engines;
pub mod error;
pub mod extract;
pub mod judge;
pub mod mcp;
pub mod memory;
pub mod probe;
pub mod router;
pub mod runner;

pub use classify::{Decision, Engine, Reason};
pub use config::Config;
pub use error::Error;
pub use probe::{Probe, Signals};
pub use router::{
    Attempt, AttemptStatus, OutputFormat, PageReader, ReadFailure, ReadRequest, ReadResult,
    RealReader, read, read_with,
};

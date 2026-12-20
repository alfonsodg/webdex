//! Launching an engine as a child process while watching its memory.

use std::path::PathBuf;
use std::time::Duration;

use crate::error::Error;

/// A command to run as a child process.
#[derive(Debug, Clone, Default)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub current_dir: Option<PathBuf>,
}

impl CommandSpec {
    /// Starts a specification for `program`.
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            ..Self::default()
        }
    }

    /// Appends one argument.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Appends several arguments.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets one environment variable for the child.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

/// What a monitored run produced.
#[derive(Debug, Clone, Default)]
pub struct RunOutcome {
    /// Exit code, or `None` when the process was killed or never reported one.
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    /// Highest sampled resident memory of the process tree, in bytes.
    pub peak_rss_bytes: u64,
    /// The tree went over the budget and was killed.
    pub budget_exceeded: bool,
    /// The run hit the wall-clock limit and was killed.
    pub timed_out: bool,
    pub duration: Duration,
}

/// A spawned child with a memory watch attached.
pub struct Monitored {
    _private: (),
}

impl Monitored {
    /// Spawns the command in its own process group and starts watching it.
    pub fn spawn(spec: &CommandSpec, budget_bytes: u64) -> Result<Monitored, Error> {
        unimplemented!("TODO: spawn with process_group(0) and start the watch")
    }

    /// Process id of the child.
    pub fn pid(&self) -> u32 {
        unimplemented!("TODO")
    }

    /// Highest sampled memory so far, in bytes.
    pub fn peak_rss_bytes(&self) -> u64 {
        unimplemented!("TODO")
    }

    /// Whether the budget was exceeded.
    pub fn budget_exceeded(&self) -> bool {
        unimplemented!("TODO")
    }

    /// Next line the child wrote to stdout, or `None` if none arrives in time.
    pub fn stdout_line(&self, timeout: Duration) -> Option<String> {
        unimplemented!("TODO")
    }

    /// Kills the whole process group.
    pub fn kill_group(&mut self) {
        unimplemented!("TODO")
    }

    /// Waits for the child, collects its output and stops the watch.
    pub fn finish(self, timeout: Duration) -> Result<RunOutcome, Error> {
        unimplemented!("TODO")
    }
}

/// Runs a command to completion under a memory budget and a time limit.
pub fn run(spec: &CommandSpec, budget_bytes: u64, timeout: Duration) -> Result<RunOutcome, Error> {
    unimplemented!("TODO: spawn and finish")
}

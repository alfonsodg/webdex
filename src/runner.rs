//! Launching an engine as a child process while watching its memory.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::error::Error;
use crate::memory::Watch;

/// How often the memory watch samples the process tree.
const WATCH_INTERVAL: Duration = Duration::from_millis(5);
/// Upper bound on the output kept per stream, in bytes.
const MAX_CAPTURE_BYTES: usize = 32 * 1024 * 1024;
/// How long to wait for the output readers once the process group is gone.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
/// How many times to retry a program that answers "text file busy".
const SPAWN_RETRIES: usize = 25;
/// Pause between those retries.
const SPAWN_RETRY_DELAY: Duration = Duration::from_millis(20);
/// How often the wait loop looks at the child and its peak memory.
const WAIT_INTERVAL: Duration = Duration::from_millis(5);

/// A command to run as a child process.
#[derive(Debug, Clone, Default)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub current_dir: Option<std::path::PathBuf>,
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
    child: Child,
    pgid: i32,
    watch: Watch,
    stdout_lines: Receiver<String>,
    stdout_pump: Option<JoinHandle<String>>,
    stderr_pump: Option<JoinHandle<String>>,
    started: Instant,
}

impl Monitored {
    /// Spawns the command in its own process group and starts watching it.
    pub fn spawn(spec: &CommandSpec, budget_bytes: u64) -> Result<Monitored, Error> {
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        if let Some(directory) = &spec.current_dir {
            command.current_dir(directory);
        }
        command.process_group(0);

        let mut child = spawn_with_retries(&mut command, &spec.program)?;
        let pid = child.id();

        let (stdout_sender, stdout_lines) = channel();
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        let stdout_pump = pump(stdout, Some(stdout_sender));
        let stderr_pump = pump(stderr, None);
        let watch = Watch::start(pid, pid as i32, budget_bytes, WATCH_INTERVAL);
        watch.record(crate::memory::tree_peak_bytes(pid));

        Ok(Monitored {
            child,
            pgid: pid as i32,
            watch,
            stdout_lines,
            stdout_pump: Some(stdout_pump),
            stderr_pump: Some(stderr_pump),
            started: Instant::now(),
        })
    }

    /// Process id of the child.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Highest sampled memory so far, in bytes.
    pub fn peak_rss_bytes(&self) -> u64 {
        self.watch.peak_bytes()
    }

    /// Whether the budget was exceeded.
    pub fn budget_exceeded(&self) -> bool {
        self.watch.budget_exceeded()
    }

    /// Next line the child wrote to stdout, or `None` if none arrives in time.
    pub fn stdout_line(&self, timeout: Duration) -> Option<String> {
        self.stdout_lines.recv_timeout(timeout).ok()
    }

    /// Kills the whole process group.
    pub fn kill_group(&mut self) {
        // SAFETY: killing a process group has no memory-safety preconditions;
        // a group that is already gone is ignored.
        unsafe {
            libc::killpg(self.pgid, libc::SIGKILL);
        }
    }

    /// Waits for the child, collects its output and stops the watch.
    pub fn finish(mut self, timeout: Duration) -> Result<RunOutcome, Error> {
        let deadline = self.started + timeout;
        let mut timed_out = false;
        let mut exit_code = None;

        loop {
            // Sample before reaping: a process that just exited is still
            // readable as a zombie, and its high-water mark is the real peak.
            self.watch
                .record(crate::memory::tree_peak_bytes(self.child.id()));
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    exit_code = status.code();
                    break;
                }
                Ok(None) => {}
                Err(error) => return Err(Error::Io(error)),
            }
            if Instant::now() >= deadline {
                timed_out = true;
                self.kill_group();
                let _ = self.child.wait();
                break;
            }
            thread::sleep(WAIT_INTERVAL);
        }

        // Stragglers in the group would keep the pipes open.
        self.kill_group();
        self.watch
            .record(crate::memory::tree_peak_bytes(self.child.id()));
        let budget_exceeded = self.watch.budget_exceeded();
        let peak_rss_bytes = self.watch.stop();
        let stdout = join_with_timeout(self.stdout_pump.take(), DRAIN_TIMEOUT);
        let stderr = join_with_timeout(self.stderr_pump.take(), DRAIN_TIMEOUT);

        Ok(RunOutcome {
            exit_code,
            stdout,
            stderr,
            peak_rss_bytes,
            budget_exceeded,
            timed_out,
            duration: self.started.elapsed(),
        })
    }
}

/// Runs a command to completion under a memory budget and a time limit.
pub fn run(spec: &CommandSpec, budget_bytes: u64, timeout: Duration) -> Result<RunOutcome, Error> {
    Monitored::spawn(spec, budget_bytes)?.finish(timeout)
}

/// Starts the program, retrying while the operating system answers "text file
/// busy". That happens when something still holds the file open for writing,
/// for example a process that is replacing the binary.
fn spawn_with_retries(command: &mut Command, program: &str) -> Result<Child, Error> {
    let mut retries = 0;
    loop {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error)
                if error.raw_os_error() == Some(libc::ETXTBSY) && retries < SPAWN_RETRIES =>
            {
                retries += 1;
                thread::sleep(SPAWN_RETRY_DELAY);
            }
            Err(error) => {
                return Err(Error::Engine {
                    engine: program.to_string(),
                    message: format!("cannot start the program: {error}"),
                });
            }
        }
    }
}

/// Reads one stream to its end, keeping at most [`MAX_CAPTURE_BYTES`] and
/// forwarding every line when a sender is given.
fn pump<R: Read + Send + 'static>(reader: R, lines: Option<Sender<String>>) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut collected = String::new();
        let mut buffered = BufReader::new(reader);
        loop {
            let mut line = String::new();
            match buffered.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Some(sender) = &lines {
                        let _ = sender.send(line.clone());
                    }
                    if collected.len() < MAX_CAPTURE_BYTES {
                        collected.push_str(&line);
                    }
                }
            }
        }
        collected
    })
}

/// Waits for a reader thread, giving up after `timeout` so a stray grandchild
/// holding the pipe cannot hang the router.
fn join_with_timeout(handle: Option<JoinHandle<String>>, timeout: Duration) -> String {
    let Some(handle) = handle else {
        return String::new();
    };
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let _ = sender.send(handle.join().unwrap_or_default());
    });
    receiver.recv_timeout(timeout).unwrap_or_default()
}

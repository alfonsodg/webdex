//! Resident memory of a process tree, sampled from `/proc`.

use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Size of a memory page in bytes.
fn page_size() -> u64 {
    // SAFETY: sysconf only reads a system constant and has no preconditions.
    let value = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if value > 0 {
        value as u64
    } else {
        4096
    }
}

/// Resident set size of one process, in bytes. Returns 0 when the process is gone.
pub fn process_rss_bytes(pid: u32) -> u64 {
    let Ok(content) = fs::read_to_string(format!("/proc/{pid}/statm")) else {
        return 0;
    };
    content
        .split_whitespace()
        .nth(1)
        .and_then(|pages| pages.parse::<u64>().ok())
        .map_or(0, |pages| pages * page_size())
}

/// Direct children of a process, read from `/proc/<pid>/task/<tid>/children`.
/// Falls back to scanning `/proc` when the kernel does not expose that file.
fn children_of(pid: u32) -> Vec<u32> {
    let task_dir = format!("/proc/{pid}/task");
    let Ok(entries) = fs::read_dir(&task_dir) else {
        return Vec::new();
    };
    let mut children = Vec::new();
    let mut exposed = false;
    for entry in entries.flatten() {
        let tid = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{task_dir}/{tid}/children");
        if let Ok(content) = fs::read_to_string(&path) {
            exposed = true;
            children.extend(
                content
                    .split_whitespace()
                    .filter_map(|value| value.parse::<u32>().ok()),
            );
        }
    }
    if exposed {
        children
    } else {
        children_by_scan(pid)
    }
}

/// Children of a process found by reading the parent id of every process.
fn children_by_scan(pid: u32) -> Vec<u32> {
    let mut children = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return children;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(candidate) = name.parse::<u32>() else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{candidate}/stat")) else {
            continue;
        };
        let Some((_, rest)) = stat.rsplit_once(')') else {
            continue;
        };
        let parent = rest
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u32>().ok());
        if parent == Some(pid) {
            children.push(candidate);
        }
    }
    children
}

/// Resident set size of a process and all its descendants, in bytes.
pub fn tree_rss_bytes(root: u32) -> u64 {
    let mut total = 0;
    let mut seen = HashSet::new();
    let mut pending = vec![root];
    while let Some(pid) = pending.pop() {
        if !seen.insert(pid) {
            continue;
        }
        total += process_rss_bytes(pid);
        pending.extend(children_of(pid));
    }
    total
}

/// Background sampler that tracks the peak memory of a process tree and kills
/// the process group when the budget is exceeded.
pub struct Watch {
    stop: Arc<AtomicBool>,
    peak: Arc<AtomicU64>,
    exceeded: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Watch {
    /// Starts sampling `root_pid` every `interval`. When the sum of the tree
    /// goes above `budget_bytes`, the process group `pgid` is killed with
    /// `SIGKILL` and [`Watch::budget_exceeded`] becomes true.
    pub fn start(root_pid: u32, pgid: i32, budget_bytes: u64, interval: Duration) -> Watch {
        let stop = Arc::new(AtomicBool::new(false));
        let peak = Arc::new(AtomicU64::new(0));
        let exceeded = Arc::new(AtomicBool::new(false));
        let (stop_flag, peak_value, exceeded_flag) =
            (Arc::clone(&stop), Arc::clone(&peak), Arc::clone(&exceeded));

        let handle = thread::spawn(move || {
            let mut killed = false;
            while !stop_flag.load(Ordering::Relaxed) {
                let rss = tree_rss_bytes(root_pid);
                peak_value.fetch_max(rss, Ordering::Relaxed);
                if !killed && rss > budget_bytes {
                    exceeded_flag.store(true, Ordering::Relaxed);
                    killed = true;
                    // SAFETY: killing a process group has no memory-safety
                    // preconditions; a group that is already gone is ignored.
                    unsafe {
                        libc::killpg(pgid, libc::SIGKILL);
                    }
                }
                thread::sleep(interval);
            }
        });

        Watch {
            stop,
            peak,
            exceeded,
            handle: Some(handle),
        }
    }

    /// Highest sampled memory of the tree so far, in bytes.
    pub fn peak_bytes(&self) -> u64 {
        self.peak.load(Ordering::Relaxed)
    }

    /// Records a sample taken outside the sampler thread, so a process that
    /// starts and exits between two ticks is still measured.
    pub fn record(&self, rss: u64) {
        self.peak.fetch_max(rss, Ordering::Relaxed);
    }

    /// Whether the tree went over the budget.
    pub fn budget_exceeded(&self) -> bool {
        self.exceeded.load(Ordering::Relaxed)
    }

    /// Stops sampling and returns the peak.
    pub fn stop(mut self) -> u64 {
        self.shutdown();
        self.peak.load(Ordering::Relaxed)
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shutdown();
    }
}

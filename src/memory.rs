//! Resident memory of a process tree, sampled from `/proc`.

use std::time::Duration;

/// Resident set size of one process, in bytes. Returns 0 when the process is gone.
pub fn process_rss_bytes(pid: u32) -> u64 {
    unimplemented!("TODO: read /proc/<pid>/statm")
}

/// Resident set size of a process and all its descendants, in bytes.
pub fn tree_rss_bytes(root: u32) -> u64 {
    unimplemented!("TODO: walk /proc/<pid>/task/*/children")
}

/// Background sampler that tracks the peak memory of a process tree and kills
/// the process group when the budget is exceeded.
pub struct Watch {
    _private: (),
}

impl Watch {
    /// Starts sampling `root_pid` every `interval`. When the sum of the tree
    /// goes above `budget_bytes`, the process group `pgid` is killed with
    /// `SIGKILL` and [`Watch::budget_exceeded`] becomes true.
    pub fn start(root_pid: u32, pgid: i32, budget_bytes: u64, interval: Duration) -> Watch {
        unimplemented!("TODO: spawn the sampler thread")
    }

    /// Highest sampled memory of the tree so far, in bytes.
    pub fn peak_bytes(&self) -> u64 {
        unimplemented!("TODO")
    }

    /// Whether the tree went over the budget.
    pub fn budget_exceeded(&self) -> bool {
        unimplemented!("TODO")
    }

    /// Stops sampling and returns the peak.
    pub fn stop(self) -> u64 {
        unimplemented!("TODO")
    }
}

//! Memory sampling and the budget kill.

use std::os::unix::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use webdex::memory::{
    Watch, process_peak_bytes, process_rss_bytes, tree_peak_bytes, tree_rss_bytes,
};

#[test]
fn own_process_has_resident_memory() {
    let pid = std::process::id();
    let own = process_rss_bytes(pid);
    assert!(own > 0, "own RSS was {own}");
    assert!(tree_rss_bytes(pid) >= own);
}

#[test]
fn peak_tracks_the_current_rss() {
    let pid = std::process::id();
    let peak = process_peak_bytes(pid);
    let rss = process_rss_bytes(pid);
    assert!(peak > 0, "peak was {peak}");
    // The kernel updates its high-water mark in batches, so it can trail the
    // current value by a few pages; a large gap would be a real defect.
    assert!(
        peak + 256 * 1024 >= rss,
        "peak {peak} is far below the current RSS {rss}"
    );
    assert!(tree_peak_bytes(pid) >= peak);
}

#[test]
fn unknown_process_reports_zero() {
    assert_eq!(process_rss_bytes(u32::MAX), 0);
    assert_eq!(tree_rss_bytes(u32::MAX), 0);
}

#[test]
fn tree_includes_descendants() {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("sleep 2 & sleep 2")
        .process_group(0)
        .spawn()
        .expect("spawn shell with a background child");
    let pid = child.id();
    thread::sleep(Duration::from_millis(300));

    let own = process_rss_bytes(pid);
    let tree = tree_rss_bytes(pid);

    assert!(own > 0, "the shell should be alive");
    assert!(tree > own, "tree {tree} should exceed the parent {own}");
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn tiny_budget_kills_the_process_group() {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("sleep 30")
        .process_group(0)
        .spawn()
        .expect("spawn sleep");
    let pid = child.id();
    let watch = Watch::start(pid, pid as i32, 1024, Duration::from_millis(10));

    let deadline = Instant::now() + Duration::from_secs(10);
    while !watch.budget_exceeded() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }

    assert!(
        watch.budget_exceeded(),
        "budget was never reported as exceeded"
    );
    let status = child.wait().expect("wait for the killed child");
    assert!(!status.success(), "the child should have been killed");
    let peak = watch.stop();
    assert!(peak > 0, "peak was {peak}");
}

#[test]
fn generous_budget_leaves_the_process_alone() {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("sleep 1")
        .process_group(0)
        .spawn()
        .expect("spawn sleep");
    let pid = child.id();
    let watch = Watch::start(
        pid,
        pid as i32,
        512 * 1024 * 1024,
        Duration::from_millis(10),
    );

    let status = child.wait().expect("wait for the child");
    assert!(status.success());
    assert!(!watch.budget_exceeded());
    assert!(watch.peak_bytes() > 0, "peak was 0");
    watch.stop();
}

#[test]
fn recorded_sample_counts_towards_the_peak() {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("sleep 5")
        .process_group(0)
        .spawn()
        .expect("spawn sleep");
    let pid = child.id();
    let watch = Watch::start(pid, pid as i32, 512 * 1024 * 1024, Duration::from_secs(10));

    watch.record(7);

    assert!(watch.peak_bytes() >= 7, "peak was {}", watch.peak_bytes());
    let _ = child.kill();
    let _ = child.wait();
    watch.stop();
}

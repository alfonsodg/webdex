//! Running a child process under a memory budget and a time limit.

mod common;

use std::time::{Duration, Instant};

use common::{TempDir, program_exists, write_script};
use webdex::runner::{CommandSpec, run};

const GENEROUS: u64 = 256 * 1024 * 1024;

#[test]
fn captures_stdout_stderr_and_exit_code() {
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(
        tmp.path(),
        "ok.sh",
        "sleep 0.06\necho '<html><body>hi</body></html>'\necho 'diagnostic line' >&2",
    );
    let spec = CommandSpec::new(script.to_string_lossy().into_owned()).arg("--flag");

    let outcome = run(&spec, GENEROUS, Duration::from_secs(20)).expect("run");

    assert_eq!(outcome.exit_code, Some(0));
    assert!(outcome.stdout.contains("<body>hi</body>"));
    assert!(outcome.stderr.contains("diagnostic line"));
    assert!(!outcome.budget_exceeded);
    assert!(!outcome.timed_out);
    assert!(outcome.peak_rss_bytes > 0, "peak was 0");
}

#[test]
fn missing_program_is_an_error() {
    let spec = CommandSpec::new("webdex-no-such-program");
    assert!(run(&spec, GENEROUS, Duration::from_secs(5)).is_err());
}

#[test]
fn retries_while_the_program_is_busy() {
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(tmp.path(), "busy.sh", "echo ready");
    let holder = std::fs::OpenOptions::new()
        .write(true)
        .open(&script)
        .expect("open the script for writing");
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(holder);
    });
    let spec = CommandSpec::new(script.to_string_lossy().into_owned());

    let outcome = run(&spec, GENEROUS, Duration::from_secs(20)).expect("run once it is free");

    assert_eq!(outcome.exit_code, Some(0));
    assert!(outcome.stdout.contains("ready"));
    releaser.join().expect("releaser");
}

#[test]
fn non_zero_exit_is_reported() {
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(tmp.path(), "fail.sh", "echo partial\necho boom >&2\nexit 3");
    let spec = CommandSpec::new(script.to_string_lossy().into_owned());

    let outcome = run(&spec, GENEROUS, Duration::from_secs(20)).expect("run");

    assert_eq!(outcome.exit_code, Some(3));
    assert!(outcome.stdout.contains("partial"));
    assert!(outcome.stderr.contains("boom"));
}

#[test]
fn timeout_kills_the_process() {
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(tmp.path(), "slow.sh", "sleep 30");
    let spec = CommandSpec::new(script.to_string_lossy().into_owned());
    let started = Instant::now();

    let outcome = run(&spec, GENEROUS, Duration::from_millis(300)).expect("run");

    assert!(outcome.timed_out);
    assert!(!outcome.budget_exceeded);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn memory_hog_is_killed_and_reported() {
    if !program_exists("python3") {
        eprintln!("skipped: python3 is not available");
        return;
    }
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(
        tmp.path(),
        "hog.sh",
        "python3 -c 'import time; x = bytearray(80 * 1024 * 1024); time.sleep(20)'",
    );
    let spec = CommandSpec::new(script.to_string_lossy().into_owned());
    let budget = 32 * 1024 * 1024;
    let started = Instant::now();

    let outcome = run(&spec, budget, Duration::from_secs(30)).expect("run");

    assert!(outcome.budget_exceeded, "the hog was not stopped");
    assert!(
        outcome.peak_rss_bytes >= budget,
        "peak was {}",
        outcome.peak_rss_bytes
    );
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the hog ran too long"
    );
}

#[test]
fn peak_of_a_fast_process_is_not_missed() {
    if !program_exists("python3") {
        eprintln!("skipped: python3 is not available");
        return;
    }
    let tmp = TempDir::new("webdex-runner");
    let script = write_script(
        tmp.path(),
        "quick.sh",
        "python3 -c 'x = bytearray(60 * 1024 * 1024)'",
    );
    let spec = CommandSpec::new(script.to_string_lossy().into_owned());

    let outcome = run(&spec, GENEROUS, Duration::from_secs(30)).expect("run");

    assert_eq!(outcome.exit_code, Some(0));
    assert!(
        outcome.peak_rss_bytes >= 60 * 1024 * 1024,
        "peak was {} bytes, the process allocated 60 MiB and exited at once",
        outcome.peak_rss_bytes
    );
}

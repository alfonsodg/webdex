//! The one-shot adapters: Lightpanda, Obscura and Chrome.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{TempDir, program_exists, write_script};
use webdex::classify::Engine;
use webdex::config::Config;
use webdex::engines::read_page;

const PAGE: &str = "<html><head><title>Engine title</title></head><body><p>Hello from the engine</p></body></html>";
const GENEROUS: u64 = 256 * 1024 * 1024;

fn config_with(engine: Engine, script: &Path) -> Config {
    let mut cfg = Config::default();
    let program = script.to_string_lossy().into_owned();
    match engine {
        Engine::Tinybrowser => cfg.tinybrowser_bin = program,
        Engine::Lightpanda => cfg.lightpanda_bin = program,
        Engine::Obscura => cfg.obscura_bin = program,
        Engine::Chrome => cfg.chrome_bin = program,
    }
    cfg
}

fn echoing_script(dir: &Path, name: &str) -> std::path::PathBuf {
    write_script(
        dir,
        name,
        &format!("sleep 0.06\necho \"$@\" >&2\nprintf '%s' '{PAGE}'"),
    )
}

#[test]
fn lightpanda_adapter_reads_the_dumped_html() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "lightpanda.sh");
    let cfg = config_with(Engine::Lightpanda, &script);

    let out = read_page(Engine::Lightpanda, "http://localhost/page", &cfg, GENEROUS)
        .expect("lightpanda attempt");

    assert!(out.content.html.contains("Hello from the engine"));
    assert_eq!(out.content.title.as_deref(), Some("Engine title"));
    assert_eq!(out.exit_code, Some(0));
    assert!(out.error.is_none(), "error was {:?}", out.error);
    assert!(
        out.stderr_tail.contains("fetch"),
        "stderr was {:?}",
        out.stderr_tail
    );
    assert!(!out.budget_exceeded);
    assert!(!out.timed_out);
    assert!(out.peak_rss_bytes > 0);
}

#[test]
fn obscura_adapter_omits_the_private_network_flag_by_default() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "obscura.sh");
    let cfg = config_with(Engine::Obscura, &script);

    let out = read_page(Engine::Obscura, "http://localhost/page", &cfg, GENEROUS)
        .expect("obscura attempt");

    assert!(out.content.html.contains("Hello from the engine"));
    assert!(!out.stderr_tail.contains("--allow-private-network"));
}

#[test]
fn obscura_adapter_passes_the_private_network_flag_when_allowed() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "obscura.sh");
    let mut cfg = config_with(Engine::Obscura, &script);
    cfg.allow_private_network = true;

    let out = read_page(Engine::Obscura, "http://localhost/page", &cfg, GENEROUS)
        .expect("obscura attempt");

    assert!(out.stderr_tail.contains("--allow-private-network"));
}

#[test]
fn chrome_adapter_reads_the_dumped_dom() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "chrome.sh");
    let cfg = config_with(Engine::Chrome, &script);

    let out =
        read_page(Engine::Chrome, "http://localhost/page", &cfg, GENEROUS).expect("chrome attempt");

    assert!(out.content.html.contains("Hello from the engine"));
    assert!(
        out.stderr_tail.contains("--dump-dom"),
        "stderr was {:?}",
        out.stderr_tail
    );
}

#[test]
fn chrome_adapter_matches_obscura_viewport_and_the_configured_settle() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "chrome.sh");
    let mut cfg = config_with(Engine::Chrome, &script);
    cfg.chrome_virtual_time_ms = 12_000;

    let out =
        read_page(Engine::Chrome, "http://localhost/page", &cfg, GENEROUS).expect("chrome attempt");

    assert!(
        out.stderr_tail.contains("--window-size=1280,720"),
        "stderr was {:?}",
        out.stderr_tail
    );
    assert!(
        out.stderr_tail.contains("--virtual-time-budget=12000"),
        "stderr was {:?}",
        out.stderr_tail
    );
}

#[test]
fn chrome_adapter_uses_the_default_settle_when_none_is_configured() {
    let tmp = TempDir::new("webdex-engines");
    let script = echoing_script(tmp.path(), "chrome.sh");
    let cfg = config_with(Engine::Chrome, &script);

    let out =
        read_page(Engine::Chrome, "http://localhost/page", &cfg, GENEROUS).expect("chrome attempt");

    assert!(
        out.stderr_tail.contains("--virtual-time-budget=5000"),
        "stderr was {:?}",
        out.stderr_tail
    );
}

#[test]
fn adapter_reports_a_failing_engine() {
    let tmp = TempDir::new("webdex-engines");
    let script = write_script(
        tmp.path(),
        "broken.sh",
        "echo 'engine exploded' >&2\nexit 9",
    );
    let cfg = config_with(Engine::Lightpanda, &script);

    let out = read_page(Engine::Lightpanda, "http://localhost/page", &cfg, GENEROUS)
        .expect("attempt result");

    assert_eq!(out.exit_code, Some(9));
    assert!(out.content.html.is_empty());
    assert!(
        out.error.is_none(),
        "a non-zero exit is judged by the router"
    );
    assert!(out.stderr_tail.contains("engine exploded"));
}

#[test]
fn adapter_reports_a_budget_breach() {
    if !program_exists("python3") {
        eprintln!("skipped: python3 is not available");
        return;
    }
    let tmp = TempDir::new("webdex-engines");
    let script = write_script(
        tmp.path(),
        "hog.sh",
        "python3 -c 'import time; x = bytearray(80 * 1024 * 1024); time.sleep(20)'",
    );
    let cfg = config_with(Engine::Lightpanda, &script);
    let budget = 16 * 1024 * 1024;

    let out = read_page(Engine::Lightpanda, "http://localhost/page", &cfg, budget)
        .expect("attempt result");

    assert!(out.budget_exceeded, "the hog was not stopped");
    assert!(out.peak_rss_bytes >= budget);
    assert!(out.duration < Duration::from_secs(15));
}

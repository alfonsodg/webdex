//! End-to-end suite: the real `webdex` binary against the real engines.
//!
//! Every test returns early unless `WEBDEX_E2E=1`, so the default `cargo test`
//! job stays fast and needs no engine installed. With the variable set, the
//! engines come from the `WEBDEX_*` variables of `src/config.rs`, and a test
//! whose engine is not installed skips itself with a message instead of failing.
//! Nothing here leaves the machine: the pages are served from loopback.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Output, Stdio};
use std::sync::Arc;

use common::{FixtureServer, Route, TempDir};
use serde_json::{Value, json};
use webdex::actions::PLAN;
use webdex::classify::Engine;
use webdex::config::Config;
use webdex::engines::resolve_binary;

/// The binary under test.
const BINARY: &str = env!("CARGO_BIN_EXE_webdex");
/// Memory budget of a read, in megabytes: Chrome alone needs more than the
/// router's 256 MiB default.
const READ_BUDGET_MB: &str = "1024";
/// Similarity the corpus run asks a page to reach.
const THRESHOLD: &str = "0.9";
const HTML: &str = "text/html; charset=utf-8";

/// A title, a heading, a paragraph, a link and a form.
const FIRST_PAGE: &str = concat!(
    "<!doctype html><html><head><title>webdex e2e first page</title></head><body>",
    "<h1>First page heading</h1>",
    "<p>This paragraph carries the visible words an engine has to bring back.</p>",
    "<p><a href=\"/second\">Second page link</a></p>",
    "<form id=\"form\" action=\"/second\" method=\"get\">",
    "<input id=\"name\" name=\"name\" type=\"text\" value=\"\">",
    "<button id=\"send\" type=\"submit\">Send</button>",
    "</form></body></html>"
);

/// The second page, so the server has to answer more than one path.
const SECOND_PAGE: &str = concat!(
    "<!doctype html><html><head><title>webdex e2e second page</title></head><body>",
    "<h1>Second page heading</h1>",
    "<p>The second page proves the server answers another path.</p>",
    "</body></html>"
);

/// Words every rendering of the first page has to carry.
const HEADING: &str = "First page heading";
const PARAGRAPH: &str = "visible words an engine has to bring back";
const LINK: &str = "Second page link";
const TITLE: &str = "webdex e2e first page";

/// Serves the second page on `/second` and the first page everywhere else.
fn pages() -> Route {
    Arc::new(|_method: &str, path: &str| {
        if path.starts_with("/second") {
            (200, HTML, SECOND_PAGE.to_string())
        } else {
            (200, HTML, FIRST_PAGE.to_string())
        }
    })
}

/// Runs the binary with `args` and keeps everything it printed.
fn webdex(args: &[&str]) -> Output {
    Command::new(BINARY)
        .args(args)
        .output()
        .expect("run the webdex binary")
}

/// The text with every run of whitespace collapsed, so a phrase the renderer
/// wrapped across lines still matches.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a run printed, for a failure message.
fn shown(out: &Output) -> String {
    format!(
        "status {}\nstdout: {}\nstderr: {}",
        out.status,
        flat(&String::from_utf8_lossy(&out.stdout)),
        flat(&String::from_utf8_lossy(&out.stderr))
    )
}

/// Whether the suite is enabled.
fn enabled() -> bool {
    std::env::var("WEBDEX_E2E").is_ok_and(|value| value.trim() == "1")
}

/// The engines whose program is installed, in ladder order.
fn installed() -> Vec<Engine> {
    let cfg = Config::from_env();
    Engine::ALL
        .into_iter()
        .filter(|engine| resolve_binary(&cfg, *engine).is_some())
        .collect()
}

/// Skips the test unless the suite is enabled and `engine` is installed.
fn ready(engine: Engine) -> bool {
    if !enabled() {
        eprintln!("skipped: WEBDEX_E2E is not 1");
        return false;
    }
    if !installed().contains(&engine) {
        eprintln!("skipped: the {} program is not installed", engine.name());
        return false;
    }
    true
}

/// The engine the actions probe drives: the one most likely to carry every step
/// out, among those installed.
fn acting_engine() -> Option<Engine> {
    let installed = installed();
    [
        Engine::Chrome,
        Engine::Obscura,
        Engine::Lightpanda,
        Engine::Tinybrowser,
    ]
    .into_iter()
    .find(|engine| installed.contains(engine))
}

/// Reads the first page with one engine as text, markdown and JSON.
fn read_every_format(engine: Engine) {
    if !ready(engine) {
        return;
    }
    let server = FixtureServer::with_routes(pages());
    let url = server.url("/first");

    for format in ["text", "markdown"] {
        let out = webdex(&[
            "read",
            &url,
            "--engine",
            engine.name(),
            "--format",
            format,
            "--max-memory-mb",
            READ_BUDGET_MB,
        ]);
        assert!(
            out.status.success(),
            "{format} read failed: {}",
            shown(&out)
        );
        let body = flat(&String::from_utf8_lossy(&out.stdout));
        for word in [HEADING, PARAGRAPH, LINK] {
            assert!(
                body.contains(word),
                "{format} lost '{word}': {}",
                shown(&out)
            );
        }
        let metadata: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stderr))
            .unwrap_or_else(|error| panic!("{format} metadata is not JSON: {error}"));
        assert_eq!(metadata["engine"], engine.name(), "{}", shown(&out));
        assert_eq!(metadata["attempts"][0]["status"], "ok", "{}", shown(&out));
    }

    let out = webdex(&[
        "read",
        &url,
        "--engine",
        engine.name(),
        "--format",
        "json",
        "--max-memory-mb",
        READ_BUDGET_MB,
    ]);
    assert!(out.status.success(), "json read failed: {}", shown(&out));
    let value: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout))
        .unwrap_or_else(|error| panic!("json read is not JSON: {error}"));
    assert_eq!(value["url"], url.as_str(), "{}", shown(&out));
    assert_eq!(value["engine"], engine.name(), "{}", shown(&out));
    assert!(
        value["title"].as_str().unwrap_or_default().contains(TITLE),
        "{}",
        shown(&out)
    );
    let content = flat(value["content"].as_str().unwrap_or_default());
    for word in [HEADING, PARAGRAPH, LINK] {
        assert!(
            content.contains(word),
            "json lost '{word}': {}",
            shown(&out)
        );
    }
    assert_eq!(value["attempts"][0]["engine"], engine.name());
    assert_eq!(value["attempts"][0]["reason"], "forced");
    assert_eq!(value["attempts"][0]["status"], "ok");
    assert!(value["peak_rss_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(value["budget_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(value["duration_ms"].is_u64());
    assert!(value["probe"].is_object());
}

#[test]
fn tinybrowser_reads_the_page_in_every_format() {
    read_every_format(Engine::Tinybrowser);
}

#[test]
fn lightpanda_reads_the_page_in_every_format() {
    read_every_format(Engine::Lightpanda);
}

#[test]
fn obscura_reads_the_page_in_every_format() {
    read_every_format(Engine::Obscura);
}

#[test]
fn chrome_reads_the_page_in_every_format() {
    read_every_format(Engine::Chrome);
}

#[test]
fn engines_lists_every_engine_as_json() {
    if !enabled() {
        eprintln!("skipped: WEBDEX_E2E is not 1");
        return;
    }
    let out = webdex(&["engines", "--json"]);
    assert!(out.status.success(), "engines failed: {}", shown(&out));
    let value: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout))
        .unwrap_or_else(|error| panic!("engines --json is not JSON: {error}"));
    let entries = value.as_array().expect("engines --json prints an array");
    assert_eq!(entries.len(), Engine::ALL.len(), "{}", shown(&out));

    let cfg = Config::from_env();
    for (entry, engine) in entries.iter().zip(Engine::ALL) {
        assert_eq!(entry["engine"], engine.name());
        assert_eq!(entry["program"], cfg.binary_for(engine));
        assert_eq!(
            entry["installed"],
            json!(resolve_binary(&cfg, engine).is_some()),
            "{}",
            shown(&out)
        );
        assert_eq!(entry["installed"], entry["path"].is_string());
    }
}

#[test]
fn corpus_compares_two_engines_on_three_local_pages() {
    if !enabled() {
        eprintln!("skipped: WEBDEX_E2E is not 1");
        return;
    }
    let installed = installed();
    if installed.len() < 2 {
        eprintln!("skipped: fewer than two engines are installed");
        return;
    }
    let (engine, reference) = (installed[0], installed[1]);
    let server = FixtureServer::with_routes(pages());
    let urls = [
        server.url("/first"),
        server.url("/second"),
        server.url("/first?again"),
    ];
    let tmp = TempDir::new("webdex-e2e-corpus");
    let list = tmp.path().join("urls.txt");
    std::fs::write(&list, format!("# local pages\n{}\n", urls.join("\n")))
        .expect("write the URL list");

    let out = webdex(&[
        "corpus",
        "--file",
        &list.to_string_lossy(),
        "--engine",
        engine.name(),
        "--reference",
        reference.name(),
        "--threshold",
        THRESHOLD,
    ]);
    assert!(out.status.success(), "corpus failed: {}", shown(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("3 pages"),
        "the summary line is missing: {}",
        shown(&out)
    );
    let report: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout))
        .unwrap_or_else(|error| panic!("the corpus report is not JSON: {error}"));
    assert_eq!(report["engine"], engine.name());
    assert_eq!(report["reference"], reference.name());
    assert_eq!(report["pages"], 3, "{}", shown(&out));

    let pages = report["pages"].as_u64().unwrap_or(0);
    let compared = report["compared"].as_u64().unwrap_or(0);
    let passed = report["passed"].as_u64().unwrap_or(0);
    let failed = report["failed"].as_u64().unwrap_or(0);
    let excluded = report["excluded"].as_u64().unwrap_or(0);
    assert_eq!(compared + excluded, pages);
    assert_eq!(passed + failed, compared);
    assert!(compared >= 1, "no page was compared: {}", shown(&out));

    let results = report["results"].as_array().expect("per-page results");
    assert_eq!(results.len(), 3);
    for (result, url) in results.iter().zip(&urls) {
        assert_eq!(result["url"], url.as_str());
        let status = result["status"].as_str().unwrap_or_default();
        assert!(
            ["pass", "fail", "engine_error", "reference_error"].contains(&status),
            "unknown status: {result}"
        );
        let similarity = result["similarity"].as_f64().expect("a similarity");
        assert!((0.0..=1.0).contains(&similarity), "{}", shown(&out));
        if status == "pass" {
            assert!(similarity >= THRESHOLD.parse::<f64>().expect("threshold"));
        }
    }
}

#[test]
fn actions_probes_one_engine_and_runs_every_step() {
    if !enabled() {
        eprintln!("skipped: WEBDEX_E2E is not 1");
        return;
    }
    let Some(engine) = acting_engine() else {
        eprintln!("skipped: no engine is installed");
        return;
    };
    let out = webdex(&["actions", "--engine", engine.name(), "--json"]);
    assert!(out.status.success(), "actions failed: {}", shown(&out));
    let reports: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout))
        .unwrap_or_else(|error| panic!("the actions report is not JSON: {error}"));
    let report = &reports[0];
    assert_eq!(report["engine"], engine.name(), "{}", shown(&out));
    assert!(
        report["error"].is_null(),
        "the engine could not be driven: {}",
        shown(&out)
    );
    let steps = report["steps"].as_array().expect("the per-step results");
    assert_eq!(
        steps.len(),
        PLAN.len(),
        "not every step ran: {}",
        shown(&out)
    );
    for step in steps {
        assert_eq!(step["ok"], json!(true), "step failed: {step}");
    }
    assert_eq!(report["verdict"], "acts", "{}", shown(&out));
}

fn send(stdin: &mut impl Write, message: Value) {
    writeln!(stdin, "{message}").expect("write to the server");
    stdin.flush().expect("flush");
}

fn reply_with_id(reader: &mut impl BufRead, id: u64) -> Value {
    for _ in 0..50 {
        let mut line = String::new();
        let read = reader.read_line(&mut line).expect("read from the server");
        assert!(read > 0, "the server closed its output before reply {id}");
        let message: Value = serde_json::from_str(&line).expect("a JSON-RPC line");
        if message.get("id").and_then(Value::as_u64) == Some(id) {
            return message;
        }
    }
    panic!("no reply with id {id}");
}

#[test]
fn mcp_initializes_lists_tools_and_reads_a_page() {
    if !enabled() {
        eprintln!("skipped: WEBDEX_E2E is not 1");
        return;
    }
    let Some(engine) = installed().first().copied() else {
        eprintln!("skipped: no engine is installed");
        return;
    };
    let server = FixtureServer::with_routes(pages());
    let mut child = Command::new(BINARY)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn webdex mcp");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "webdex-e2e", "version": "0.1.0" }
            }
        }),
    );
    let initialize = reply_with_id(&mut stdout, 1);
    assert_eq!(initialize["result"]["serverInfo"]["name"], "webdex");
    assert_eq!(
        initialize["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(initialize["result"]["capabilities"]["tools"].is_object());

    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    );

    send(
        &mut stdin,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    );
    let tools = reply_with_id(&mut stdout, 2);
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&"read_page"), "tools were {names:?}");

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "read_page",
                "arguments": {
                    "url": server.url("/first"),
                    "engine": engine.name(),
                    "format": "text",
                    "max_memory_mb": 1024
                }
            }
        }),
    );
    let call = reply_with_id(&mut stdout, 3);
    assert_ne!(
        call["result"]["isError"],
        json!(true),
        "call failed: {call}"
    );
    let content = flat(
        call["result"]["content"][0]["text"]
            .as_str()
            .expect("text content"),
    );
    for word in [HEADING, PARAGRAPH, LINK] {
        assert!(content.contains(word), "the tool lost '{word}': {call}");
    }
    let metadata: Value = serde_json::from_str(
        call["result"]["content"][1]["text"]
            .as_str()
            .expect("metadata content"),
    )
    .expect("metadata JSON");
    assert_eq!(metadata["engine"], engine.name(), "{call}");

    drop(stdin);
    let status = child.wait().expect("the server exits when stdin closes");
    assert!(status.success(), "the server exited with {status}");
}

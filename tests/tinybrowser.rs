//! The tinybrowser adapter, driven against a fake daemon and a fake CDP server.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{CdpHandler, FakeCdpServer, FixtureServer, Route, TempDir, write_script};
use serde_json::{Value, json};
use webdex::config::Config;
use webdex::engines::tinybrowser::read_tinybrowser;

const RENDERED: &str = "<html><head><title>Fixture title</title></head><body><p>Rendered by the engine</p></body></html>";

/// Answers the expressions the adapter evaluates on a finished page.
fn ready_answer(expression: &str) -> Value {
    let value = match expression {
        "document.readyState" => "complete",
        "document.title" => "Fixture title",
        "location.href" => "http://example.test/final",
        _ => RENDERED,
    };
    json!({ "result": { "type": "string", "value": value } })
}

fn cdp_handler() -> CdpHandler {
    Arc::new(|method: &str, params: &Value| {
        if method != "Runtime.evaluate" {
            return json!({});
        }
        let expression = params
            .get("expression")
            .and_then(Value::as_str)
            .unwrap_or_default();
        ready_answer(expression)
    })
}

fn routes(ws_url: String) -> Route {
    Arc::new(move |method: &str, path: &str| {
        if path.starts_with("/status") {
            (
                200,
                "application/json",
                r#"{"value":{"ready":true,"message":"ready"}}"#.to_string(),
            )
        } else if method == "PUT" && path.starts_with("/json/new") {
            let descriptor = json!({
                "id": "2",
                "type": "page",
                "url": "http://example.test/page",
                "webSocketDebuggerUrl": ws_url,
            });
            (200, "application/json", descriptor.to_string())
        } else {
            (404, "text/plain", "not found".to_string())
        }
    })
}

fn daemon_script(dir: &std::path::Path, port: u16) -> std::path::PathBuf {
    let body = format!(
        "echo \"$@\" >&2\nprintf '{{\"profile\":\"p\",\"pid\":%s,\"host\":\"localhost\",\"port\":{port},\"url\":\"http://localhost:{port}\"}}\\n' \"$$\"\nsleep 30"
    );
    write_script(dir, "tinybrowser.sh", &body)
}

fn config_for(script: &std::path::Path) -> Config {
    Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        ..Config::default()
    }
}

#[test]
fn tinybrowser_adapter_reads_the_rendered_document() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let cdp = FakeCdpServer::start(cdp_handler());
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("2")));
    let script = daemon_script(tmp.path(), server.port());

    let out = read_tinybrowser(
        "http://example.test/page",
        &config_for(&script),
        256 * 1024 * 1024,
    )
    .expect("tinybrowser attempt");

    assert!(out.content.html.contains("Rendered by the engine"));
    assert_eq!(out.content.title.as_deref(), Some("Fixture title"));
    assert_eq!(
        out.content.final_url.as_deref(),
        Some("http://example.test/final")
    );
    assert!(
        out.stderr_tail.contains("daemon"),
        "stderr was {:?}",
        out.stderr_tail
    );
    assert!(out.error.is_none(), "error was {:?}", out.error);
    assert!(!out.budget_exceeded);
    assert!(out.peak_rss_bytes > 0);
}

#[test]
fn tinybrowser_adapter_retries_while_the_page_navigates() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let polls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&polls);
    let handler: CdpHandler = Arc::new(move |method: &str, params: &Value| {
        if method != "Runtime.evaluate" {
            return json!({});
        }
        let expression = params
            .get("expression")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match expression {
            "document.readyState" => {
                let seen = counter.fetch_add(1, Ordering::SeqCst) + 1;
                if seen <= 2 {
                    json!({ "__error": "execution context was destroyed" })
                } else {
                    json!({ "result": { "type": "string", "value": "complete" } })
                }
            }
            "location.href" if counter.load(Ordering::SeqCst) == 3 => {
                json!({ "result": { "type": "string", "value": "about:blank" } })
            }
            other => ready_answer(other),
        }
    });
    let cdp = FakeCdpServer::start(handler);
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("2")));
    let script = daemon_script(tmp.path(), server.port());

    let out = read_tinybrowser(
        "http://example.test/page",
        &config_for(&script),
        256 * 1024 * 1024,
    )
    .expect("tinybrowser attempt");

    assert!(out.content.html.contains("Rendered by the engine"));
    assert_eq!(
        out.content.final_url.as_deref(),
        Some("http://example.test/final")
    );
    assert!(
        polls.load(Ordering::SeqCst) >= 4,
        "the adapter gave up early"
    );
}

#[test]
fn tinybrowser_adapter_reports_a_budget_breach() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let cdp = FakeCdpServer::start(cdp_handler());
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("2")));
    let script = daemon_script(tmp.path(), server.port());

    let out = read_tinybrowser("http://example.test/page", &config_for(&script), 1024)
        .expect("attempt result");

    assert!(out.budget_exceeded, "the daemon was not stopped");
    assert!(out.content.html.is_empty());
}

#[test]
fn tinybrowser_adapter_reports_a_daemon_that_never_starts() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let script = write_script(tmp.path(), "silent.sh", "sleep 30");
    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        timeout: Duration::from_millis(500),
        ..Config::default()
    };

    let out = read_tinybrowser("http://example.test/page", &cfg, 256 * 1024 * 1024)
        .expect("attempt result");

    assert!(out.content.html.is_empty());
    assert!(
        out.error
            .as_deref()
            .unwrap_or_default()
            .contains("did not report its endpoint"),
        "error was {:?}",
        out.error
    );
}

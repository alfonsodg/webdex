//! The tinybrowser adapter, driven against a fake daemon and a fake CDP server.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{CdpHandler, FakeCdpServer, FixtureServer, Route, TempDir, write_script};
use serde_json::{Value, json};
use webdex::config::Config;
use webdex::engines::tinybrowser::read_tinybrowser;

const RENDERED: &str = "<html><head><title>Fixture title</title></head><body><p>Rendered by the engine</p></body></html>";

fn cdp_handler() -> CdpHandler {
    Arc::new(|method: &str, params: &Value| {
        if method != "Runtime.evaluate" {
            return json!({});
        }
        let expression = params
            .get("expression")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let value = match expression {
            "document.readyState" => "complete",
            "document.title" => "Fixture title",
            "location.href" => "http://example.test/final",
            _ => RENDERED,
        };
        json!({ "result": { "type": "string", "value": value } })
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

#[test]
fn tinybrowser_adapter_reads_the_rendered_document() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let cdp = FakeCdpServer::start(cdp_handler());
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("2")));
    let script = daemon_script(tmp.path(), server.port());

    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        ..Config::default()
    };

    let out = read_tinybrowser("http://example.test/page", &cfg, 256 * 1024 * 1024)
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
    assert!(!out.budget_exceeded);
    assert!(out.peak_rss_bytes > 0);
}

#[test]
fn tinybrowser_adapter_reports_a_budget_breach() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let cdp = FakeCdpServer::start(cdp_handler());
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("2")));
    let script = daemon_script(tmp.path(), server.port());

    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        ..Config::default()
    };

    let out = read_tinybrowser("http://example.test/page", &cfg, 1024).expect("attempt result");

    assert!(out.budget_exceeded, "the daemon was not stopped");
    assert!(out.content.html.is_empty());
}

#[test]
fn tinybrowser_adapter_fails_when_the_daemon_never_becomes_ready() {
    let tmp = TempDir::new("webdex-tinybrowser");
    let script = write_script(tmp.path(), "silent.sh", "sleep 30");

    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        timeout: Duration::from_millis(500),
        ..Config::default()
    };

    let result = read_tinybrowser("http://example.test/page", &cfg, 256 * 1024 * 1024);

    assert!(result.is_err(), "a silent daemon should be an error");
}

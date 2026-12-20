//! The MCP server over stdio, driven as a child process.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use common::{FixtureServer, SPA_PAGE, TempDir, write_script};
use serde_json::{Value, json};

const PAGE: &str = "<html><head><title>MCP fixture</title></head><body><h1>Rendered heading</h1><p>Body text for the agent.</p></body></html>";

fn send(stdin: &mut impl Write, message: Value) {
    writeln!(stdin, "{message}").expect("write to the server");
    stdin.flush().expect("flush");
}

fn reply_with_id(reader: &mut impl BufRead, id: u64) -> Value {
    for _ in 0..50 {
        let mut line = String::new();
        let read = reader.read_line(&mut line).expect("read from the server");
        assert!(
            read > 0,
            "the server closed its output while waiting for reply {id}"
        );
        let message: Value = serde_json::from_str(&line).expect("a JSON-RPC line");
        if message.get("id").and_then(Value::as_u64) == Some(id) {
            return message;
        }
    }
    panic!("no reply with id {id}");
}

#[test]
fn server_lists_and_calls_read_page() {
    let tmp = TempDir::new("webdex-mcp");
    let script = write_script(tmp.path(), "engine.sh", &format!("printf '%s' '{PAGE}'"));
    let server = FixtureServer::start(SPA_PAGE);

    let mut child = Command::new(env!("CARGO_BIN_EXE_webdex"))
        .arg("mcp")
        .env("WEBDEX_TINYBROWSER_BIN", &script)
        .env("WEBDEX_LIGHTPANDA_BIN", &script)
        .env("WEBDEX_OBSCURA_BIN", &script)
        .env("WEBDEX_CHROME_BIN", &script)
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
                "clientInfo": { "name": "webdex-test", "version": "0.1.0" }
            }
        }),
    );
    let initialize = reply_with_id(&mut stdout, 1);
    assert_eq!(initialize["result"]["serverInfo"]["name"], "webdex");
    assert_eq!(
        initialize["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(
        initialize["result"]["capabilities"]["tools"].is_object(),
        "the server must advertise tools: {initialize}"
    );
    assert!(
        initialize["result"]["instructions"]
            .as_str()
            .unwrap_or_default()
            .contains("read_page"),
        "instructions were {:?}",
        initialize["result"]["instructions"]
    );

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
                "arguments": { "url": server.url("/page"), "format": "text" }
            }
        }),
    );
    let call = reply_with_id(&mut stdout, 3);
    assert_ne!(
        call["result"]["isError"],
        json!(true),
        "call failed: {call}"
    );
    let content = call["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    assert!(
        content.contains("Rendered heading"),
        "content was {content}"
    );
    let metadata: Value = serde_json::from_str(
        call["result"]["content"][1]["text"]
            .as_str()
            .expect("metadata content"),
    )
    .expect("metadata JSON");
    assert_eq!(metadata["engine"], "lightpanda");

    send(
        &mut stdin,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "read_page",
                "arguments": { "url": "ftp://example.test/file" }
            }
        }),
    );
    let rejected = reply_with_id(&mut stdout, 4);
    let is_error = rejected["result"]["isError"] == json!(true) || rejected.get("error").is_some();
    assert!(
        is_error,
        "an unsupported scheme must be rejected: {rejected}"
    );

    drop(stdin);
    let status = child.wait().expect("the server exits when stdin closes");
    assert!(status.success(), "the server exited with {status}");
}

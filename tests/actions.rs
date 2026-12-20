//! The actions probe: step parsing, per-step results and the failure path,
//! all against a fake CDP server and a fake engine. Nothing here starts a real
//! engine or leaves the machine.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::{CdpHandler, FakeCdpServer, FixtureServer, Route, TempDir, write_script};
use serde_json::{Value, json};
use webdex::actions::{self, EngineReport, Step, StepResult, Verdict, drive, plan, probe_url};
use webdex::cdp::CdpClient;
use webdex::classify::Engine;
use webdex::config::Config;

const GENEROUS: u64 = 256 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

/// An object answer of `Runtime.evaluate`, the way a page would give it.
fn object(value: Value) -> Value {
    json!({ "result": { "type": "object", "value": value } })
}

/// Answers the probe's scripts the way a page that received the actions does:
/// the field took the text, the button appended its result, the form sent the
/// query and the submit page echoed it.
fn page_answer(expression: &str) -> Value {
    if expression == "document.readyState" {
        return json!({ "result": { "type": "string", "value": "complete" } });
    }
    if expression == "document.title" {
        return json!({ "result": { "type": "string", "value": "webdex actions fixture" } });
    }
    if expression.contains("!==null") {
        return json!({ "result": { "type": "boolean", "value": true } });
    }
    if expression.contains("getAttribute(") {
        return object(json!({ "found": true, "value": "webdex" }));
    }
    if expression.contains("getBoundingClientRect") {
        return object(
            json!({ "found": true, "x": 10.0, "y": 20.0, "width": 30.0, "height": 40.0 }),
        );
    }
    if expression.contains("el.focus()") {
        return object(json!({ "found": true }));
    }
    if expression.contains("el.value===undefined") {
        return object(json!({ "found": true, "value": "webdex" }));
    }
    if expression.contains("el.innerText===undefined") {
        return object(json!({
            "found": true,
            "value": "clicked:webdex agree:true choice:a"
        }));
    }
    json!({ "__error": format!("unexpected expression {expression}") })
}

/// A CDP server that carries out every step of the plan.
fn answer(method: &str, params: &Value) -> Value {
    match method {
        "Target.createTarget" => json!({ "targetId": "1" }),
        "Target.attachToTarget" => json!({ "sessionId": "s1" }),
        "Page.navigate" => json!({ "frameId": "1" }),
        "Input.insertText" | "Input.dispatchMouseEvent" => json!({}),
        "Runtime.evaluate" => page_answer(
            params
                .get("expression")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ),
        other => json!({ "__error": format!("{other} is not implemented") }),
    }
}

fn working_handler() -> CdpHandler {
    Arc::new(answer)
}

/// The same server without a mouse: the engine answers that it cannot click.
fn mouse_less_handler() -> CdpHandler {
    Arc::new(|method: &str, params: &Value| {
        if method == "Input.dispatchMouseEvent" {
            return json!({ "__error": "Input.dispatchMouseEvent is not implemented" });
        }
        answer(method, params)
    })
}

/// Runs the plan against a fake page and returns what each step produced.
fn run_plan(handler: CdpHandler) -> Vec<StepResult> {
    let cdp = FakeCdpServer::start(handler);
    let mut client = CdpClient::connect(&cdp.page_ws_url("1"), TIMEOUT).expect("connect");
    drive::open_url(&mut client, "http://fixture.test/", TIMEOUT).expect("open the page");
    drive::run_steps(&mut client, &plan(), TIMEOUT)
}

/// The HTTP endpoints a fake tinybrowser daemon answers.
fn routes(ws_url: String) -> Route {
    Arc::new(move |_method: &str, path: &str| {
        if path.starts_with("/status") {
            (
                200,
                "application/json",
                r#"{"value":{"ready":true,"message":"ready"}}"#.to_string(),
            )
        } else if path.starts_with("/json/version") {
            (
                200,
                "application/json",
                json!({ "webSocketDebuggerUrl": ws_url }).to_string(),
            )
        } else {
            (404, "text/plain", "not found".to_string())
        }
    })
}

/// A script that behaves like `tinybrowser daemon serve`: it prints its
/// endpoint and stays up.
fn daemon_script(dir: &Path, port: u16) -> PathBuf {
    let body = format!(
        "echo \"$@\" >&2\nprintf '{{\"profile\":\"p\",\"pid\":%s,\"host\":\"localhost\",\"port\":{port},\"url\":\"http://localhost:{port}\"}}\\n' \"$$\"\nsleep 30"
    );
    write_script(dir, "tinybrowser.sh", &body)
}

#[test]
fn step_parsing_reads_every_kind() {
    assert_eq!(
        Step::parse("evaluate document.title").expect("evaluate"),
        Step::Evaluate {
            expression: "document.title".to_string()
        }
    );
    assert_eq!(
        Step::parse("type #name | webdex").expect("type"),
        Step::Type {
            selector: "#name".to_string(),
            text: "webdex".to_string()
        }
    );
    assert_eq!(
        Step::parse("click #go").expect("click"),
        Step::Click {
            selector: "#go".to_string()
        }
    );
    assert_eq!(
        Step::parse("waitFor #done").expect("waitFor"),
        Step::WaitFor {
            selector: "#done".to_string()
        }
    );
    assert_eq!(
        Step::parse("read #done").expect("read"),
        Step::Read {
            selector: "#done".to_string(),
            attribute: None
        }
    );
    assert_eq!(
        Step::parse("read #name@data-typed").expect("read attribute"),
        Step::Read {
            selector: "#name".to_string(),
            attribute: Some("data-typed".to_string())
        }
    );
}

#[test]
fn step_parsing_trims_and_ignores_the_case_of_the_keyword() {
    assert_eq!(
        Step::parse("  WAITFOR   #done  ").expect("waitFor"),
        Step::WaitFor {
            selector: "#done".to_string()
        }
    );
    assert_eq!(
        Step::parse("type   #name   |   webdex  ").expect("type"),
        Step::Type {
            selector: "#name".to_string(),
            text: "webdex".to_string()
        }
    );
}

#[test]
fn a_step_keeps_the_text_it_was_written_with() {
    for line in [
        "evaluate document.title",
        "type #name | webdex",
        "click #go",
        "waitFor #done",
        "read #done",
        "read #name@data-typed",
    ] {
        let step = Step::parse(line).expect("step");
        assert_eq!(step.to_string(), line);
    }
}

#[test]
fn step_parsing_rejects_a_line_it_cannot_read() {
    for line in [
        "",
        "   ",
        "scroll #down",
        "evaluate",
        "click",
        "type #name",
        "type | webdex",
        "read #name@",
    ] {
        let error = Step::parse(line).expect_err(line);
        assert!(
            matches!(error, webdex::error::Error::Config(_)),
            "{line} gave {error}"
        );
    }
}

#[test]
fn the_built_in_plan_parses() {
    let steps = plan();
    assert_eq!(steps.len(), actions::PLAN.len());
    for kind in ["evaluate", "type", "click", "waitFor", "read"] {
        assert!(
            steps.iter().any(|step| step.kind() == kind),
            "the plan has no {kind} step"
        );
    }
}

#[test]
fn the_fixture_serves_the_page_and_the_submit_page() {
    let fixture = actions::Fixture::start().expect("fixture");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();

    let mut response = agent.get(&fixture.url()).call().expect("the page");
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .expect("the body");
    for element in [
        "<form id=\"form\"",
        "<input id=\"name\"",
        "<input id=\"agree\"",
        "<select id=\"choice\"",
        "<button id=\"go\"",
        "<button id=\"send\"",
    ] {
        assert!(body.contains(element), "the fixture has no {element}");
    }

    let submit = format!("{}submit?name=webdex", fixture.url());
    let mut response = agent.get(&submit).call().expect("the submit page");
    let body = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .expect("the body");
    assert!(body.contains("id=\"sent\""), "the submit page was {body}");
}

#[test]
fn every_step_reports_what_the_page_answered() {
    let results = run_plan(working_handler());
    let steps = plan();
    assert_eq!(results.len(), steps.len());

    for (result, step) in results.iter().zip(&steps) {
        assert_eq!(result.step, step.to_string());
        assert_eq!(result.kind, step.kind());
        assert!(result.ok, "{} failed: {:?}", result.step, result.error);
        assert!(result.error.is_none());
    }

    assert_eq!(
        results[0].value.as_deref(),
        Some("webdex actions fixture"),
        "evaluate reads the title"
    );
    assert_eq!(
        results[1].value.as_deref(),
        Some("webdex"),
        "type reports the value the field took"
    );
    assert_eq!(
        results[2].value.as_deref(),
        Some("webdex"),
        "read returns the attribute the input event set"
    );
    assert_eq!(
        results[3].value.as_deref(),
        Some("25,40"),
        "click reports the point it clicked"
    );
    assert_eq!(results[6].kind, "waitFor");
    assert_eq!(
        results[7].value.as_deref(),
        Some("clicked:webdex agree:true choice:a"),
        "read returns the visible text"
    );
    assert_eq!(results[10].kind, "read");
}

#[test]
fn a_step_the_engine_cannot_do_fails_and_the_rest_go_on() {
    let results = run_plan(mouse_less_handler());

    let failed: Vec<&StepResult> = results.iter().filter(|result| !result.ok).collect();
    assert_eq!(failed.len(), 4, "every click failed: {results:?}");
    for result in &failed {
        assert_eq!(result.kind, "click");
        assert!(result.value.is_none());
        let error = result.error.as_deref().unwrap_or_default();
        assert!(
            error.contains("Input.dispatchMouseEvent is not implemented"),
            "the error was {error}"
        );
    }

    // The steps after the first failure still ran.
    assert!(results[0].ok);
    assert!(results[1].ok);
    assert!(results[6].ok, "waitFor still ran");
    assert!(results[10].ok, "the last read still ran");
}

#[test]
fn an_element_the_page_does_not_have_fails_the_step() {
    let handler: CdpHandler = Arc::new(|method: &str, params: &Value| {
        if method == "Runtime.evaluate"
            && params
                .get("expression")
                .and_then(Value::as_str)
                .is_some_and(|expression| expression.contains("querySelector(\"#missing\")"))
        {
            return object(json!({ "found": false }));
        }
        answer(method, params)
    });
    let cdp = FakeCdpServer::start(handler);
    let mut client = CdpClient::connect(&cdp.page_ws_url("1"), TIMEOUT).expect("connect");

    let steps = [
        Step::parse("click #missing").expect("step"),
        Step::parse("read #missing").expect("step"),
        Step::parse("type #missing | webdex").expect("step"),
    ];
    let results = drive::run_steps(&mut client, &steps, TIMEOUT);

    assert_eq!(results.len(), 3);
    for result in &results {
        assert!(!result.ok);
        assert!(
            result
                .error
                .as_deref()
                .unwrap_or_default()
                .contains("no element matches #missing"),
            "the error was {:?}",
            result.error
        );
    }
}

#[test]
fn the_probe_drives_a_fake_engine_end_to_end() {
    let tmp = TempDir::new("webdex-actions");
    let cdp = FakeCdpServer::start(working_handler());
    let server = FixtureServer::with_routes(routes(cdp.page_ws_url("1")));
    let script = daemon_script(tmp.path(), server.port());
    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        timeout: TIMEOUT,
        ..Config::default()
    };

    let report = probe_url(
        Engine::Tinybrowser,
        "http://fixture.test/",
        &plan(),
        &cfg,
        GENEROUS,
    );

    assert_eq!(report.engine, Engine::Tinybrowser);
    assert_eq!(report.verdict, Verdict::Acts);
    assert_eq!(report.steps.len(), plan().len());
    assert!(report.error.is_none(), "error was {:?}", report.error);
    assert!(report.peak_rss_bytes > 0);
}

#[test]
fn the_probe_reports_an_engine_that_cannot_be_started() {
    let tmp = TempDir::new("webdex-actions");
    let script = write_script(
        tmp.path(),
        "broken.sh",
        "echo 'engine exploded' >&2\nexit 9",
    );
    let cfg = Config {
        tinybrowser_bin: script.to_string_lossy().into_owned(),
        timeout: Duration::from_millis(500),
        ..Config::default()
    };

    let report = probe_url(
        Engine::Tinybrowser,
        "http://fixture.test/",
        &plan(),
        &cfg,
        GENEROUS,
    );

    assert_eq!(report.verdict, Verdict::Unsupported);
    assert!(report.steps.is_empty());
    assert!(
        report
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("did not report its endpoint"),
        "error was {:?}",
        report.error
    );
}

#[test]
fn the_matrix_shows_every_step_and_the_verdict() {
    let step = Step::parse("click #go").expect("step");
    let report = EngineReport {
        engine: Engine::Chrome,
        verdict: Verdict::Partial,
        steps: vec![
            StepResult::ok(&step, Some("25,40".to_string()), 3),
            StepResult::failed(&step, "no element matches #go", 1),
        ],
        error: None,
        stderr_tail: String::new(),
        peak_rss_bytes: 1024 * 1024,
        duration_ms: 10,
    };

    let text = actions::matrix(&[report]);

    assert!(text.contains("step"), "the matrix has a header: {text}");
    assert!(text.contains("chrome"), "the matrix names the engine");
    assert!(text.contains("ok"), "the matrix shows a step that ran");
    assert!(text.contains("FAIL"), "the matrix shows a step that failed");
    assert!(text.contains("partial"), "the matrix shows the verdict");
}

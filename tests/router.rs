//! The router: choose, attempt, escalate once, report.

mod common;
mod router_support;

use common::{FixtureServer, STATIC_PAGE};
use router_support::{FakeReader, breached_output, failed_output, ok_output, request};
use webdex::classify::{Engine, Reason};
use webdex::config::Config;
use webdex::error::Error;
use webdex::router::{AttemptStatus, OutputFormat, read_with};

const CHALLENGE_PAGE: &str = "<html><head><title>Just a moment...</title></head><body><div id=\"cf-chl-bypass\"></div><p>Enable JavaScript and cookies to continue</p></body></html>";
const EXOTIC_PAGE: &str = "<html><body><script>const socket = new WebSocket('wss://example.test/live');</script></body></html>";

#[test]
fn static_page_goes_to_the_lightest_engine() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(ok_output(STATIC_PAGE)));

    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the page is read");

    assert_eq!(result.engine, Engine::Tinybrowser);
    assert_eq!(result.attempts.len(), 1);
    assert_eq!(result.attempts[0].reason, Reason::Static);
    assert_eq!(result.attempts[0].status, AttemptStatus::Ok);
    assert!(result.content.contains("Static heading"));
    assert_eq!(reader.calls()[0].0, Engine::Tinybrowser);
}

#[test]
fn budget_breach_escalates_once_to_the_next_engine() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|engine| match engine {
        Engine::Tinybrowser => Ok(breached_output()),
        _ => Ok(ok_output(STATIC_PAGE)),
    });

    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the second engine reads the page");

    assert_eq!(result.engine, Engine::Lightpanda);
    assert_eq!(result.attempts.len(), 2);
    assert_eq!(result.attempts[0].status, AttemptStatus::BudgetExceeded);
    assert_eq!(result.attempts[1].reason, Reason::Escalated);
    assert_eq!(result.attempts[1].status, AttemptStatus::Ok);
    assert_eq!(reader.calls().len(), 2);
}

#[test]
fn second_breach_fails_with_both_attempts() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(breached_output()));

    let failure = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect_err("two breaches must fail");

    assert_eq!(failure.attempts.len(), 2);
    assert!(
        failure
            .attempts
            .iter()
            .all(|attempt| attempt.status == AttemptStatus::BudgetExceeded)
    );
    assert!(
        failure.message.contains("memory"),
        "message was {}",
        failure.message
    );
}

#[test]
fn engine_failure_escalates() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|engine| match engine {
        Engine::Tinybrowser => Err(Error::Engine {
            engine: "tinybrowser".to_string(),
            message: "renderer crashed".to_string(),
        }),
        _ => Ok(ok_output(STATIC_PAGE)),
    });
    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the second engine reads the page");

    assert_eq!(result.engine, Engine::Lightpanda);
    assert_eq!(result.attempts[0].status, AttemptStatus::Failed);
    assert!(
        result.attempts[0]
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("renderer crashed")
    );
}

#[test]
fn empty_result_escalates() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|engine| match engine {
        Engine::Tinybrowser => Ok(ok_output("<html><body></body></html>")),
        _ => Ok(ok_output(STATIC_PAGE)),
    });

    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the second engine reads the page");

    assert_eq!(result.engine, Engine::Lightpanda);
    assert_eq!(result.attempts[0].status, AttemptStatus::Unusable);
}

#[test]
fn bot_challenge_result_escalates() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|engine| match engine {
        Engine::Tinybrowser => Ok(ok_output(CHALLENGE_PAGE)),
        _ => Ok(ok_output(STATIC_PAGE)),
    });

    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the second engine reads the page");

    assert_eq!(result.attempts[0].status, AttemptStatus::Unusable);
    assert_eq!(result.engine, Engine::Lightpanda);
}

#[test]
fn forced_engine_is_used_once_without_escalation() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(breached_output()));
    let mut req = request(&server.url("/article"));
    req.engine = Some(Engine::Chrome);

    let failure =
        read_with(&req, &Config::default(), &reader).expect_err("a forced engine never escalates");

    assert_eq!(failure.attempts.len(), 1);
    assert_eq!(failure.attempts[0].engine, Engine::Chrome);
    assert_eq!(failure.attempts[0].reason, Reason::Forced);
    assert_eq!(reader.calls().len(), 1);
}

#[test]
fn forced_engine_can_succeed() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(ok_output(STATIC_PAGE)));
    let mut req = request(&server.url("/article"));
    req.engine = Some(Engine::Obscura);

    let result = read_with(&req, &Config::default(), &reader).expect("the forced engine reads");

    assert_eq!(result.engine, Engine::Obscura);
    assert_eq!(result.attempts.len(), 1);
    assert_eq!(result.attempts[0].reason, Reason::Forced);
}

#[test]
fn failed_probe_starts_at_the_most_tolerant_light_engine() {
    let reader = FakeReader::new(|_engine| Ok(ok_output(STATIC_PAGE)));

    let result = read_with(
        &request("http://localhost:1/page"),
        &Config::default(),
        &reader,
    )
    .expect("the engine reads the page");

    assert_eq!(result.engine, Engine::Obscura);
    assert_eq!(result.attempts[0].reason, Reason::ProbeFailed);
    assert!(!result.probe.ok);
}

#[test]
fn budget_override_reaches_the_engine() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(ok_output(STATIC_PAGE)));
    let mut req = request(&server.url("/article"));
    req.max_memory_bytes = Some(1234);

    read_with(&req, &Config::default(), &reader).expect("the page is read");

    assert_eq!(reader.calls()[0].1, 1234);
}

#[test]
fn chrome_has_no_heavier_engine_to_retry_with() {
    let server = FixtureServer::start(EXOTIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(breached_output()));

    let failure = read_with(&request(&server.url("/live")), &Config::default(), &reader)
        .expect_err("chrome is the last engine");

    assert_eq!(failure.attempts.len(), 1);
    assert_eq!(failure.attempts[0].engine, Engine::Chrome);
    assert_eq!(failure.attempts[0].reason, Reason::ExoticApis);
}

#[test]
fn markdown_format_is_rendered_from_the_html() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|_engine| Ok(ok_output(STATIC_PAGE)));
    let mut req = request(&server.url("/article"));
    req.format = OutputFormat::Markdown;

    let result = read_with(&req, &Config::default(), &reader).expect("the page is read");

    assert!(
        result.content.contains("# Static heading"),
        "content was {}",
        result.content
    );
}

#[test]
fn a_failed_attempt_keeps_its_peak_and_escalates() {
    let server = FixtureServer::start(STATIC_PAGE);
    let reader = FakeReader::new(|engine| match engine {
        Engine::Tinybrowser => Ok(failed_output("the page never produced a document")),
        _ => Ok(ok_output(STATIC_PAGE)),
    });

    let result = read_with(
        &request(&server.url("/article")),
        &Config::default(),
        &reader,
    )
    .expect("the second engine reads the page");

    assert_eq!(result.engine, Engine::Lightpanda);
    assert_eq!(result.attempts[0].status, AttemptStatus::Failed);
    assert_eq!(result.attempts[0].peak_rss_bytes, 40 * 1024 * 1024);
    assert!(
        result.attempts[0]
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("never produced a document")
    );
}

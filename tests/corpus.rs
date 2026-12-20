//! The corpus harness: comparing an engine with a reference on a list of pages.

use std::time::Duration;

use webdex::classify::Engine;
use webdex::config::Config;
use webdex::corpus::{self, CorpusOptions, PageStatus, text_similarity};
use webdex::engines::{AttemptOutput, PageContent};
use webdex::error::Error;
use webdex::router::PageReader;

const REFERENCE_HTML: &str =
    "<html><body><h1>Title</h1><p>alpha beta gamma delta epsilon zeta eta theta</p></body></html>";

/// What a scripted reader answers for one engine and URL.
type Behaviour = Box<dyn Fn(Engine, &str) -> Result<AttemptOutput, Error> + Send + Sync>;

struct ScriptedReader {
    behaviour: Behaviour,
}

impl ScriptedReader {
    fn new(
        behaviour: impl Fn(Engine, &str) -> Result<AttemptOutput, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            behaviour: Box::new(behaviour),
        }
    }
}

impl PageReader for ScriptedReader {
    fn read_page(
        &self,
        engine: Engine,
        url: &str,
        _cfg: &Config,
        _budget_bytes: u64,
    ) -> Result<AttemptOutput, Error> {
        (self.behaviour)(engine, url)
    }
}

fn output(html: &str, peak_rss_bytes: u64, ms: u64) -> AttemptOutput {
    AttemptOutput {
        content: PageContent {
            html: html.to_string(),
            ..PageContent::default()
        },
        peak_rss_bytes,
        duration: Duration::from_millis(ms),
        exit_code: Some(0),
        ..AttemptOutput::default()
    }
}

fn urls(list: &[&str]) -> Vec<String> {
    list.iter().map(|url| url.to_string()).collect()
}

#[test]
fn identical_texts_are_fully_similar() {
    assert_eq!(text_similarity("alpha beta", "alpha beta"), 1.0);
    assert_eq!(text_similarity("", ""), 1.0);
}

#[test]
fn texts_without_shared_words_score_zero() {
    assert_eq!(text_similarity("alpha beta", "gamma delta"), 0.0);
    assert_eq!(text_similarity("alpha", ""), 0.0);
}

#[test]
fn similarity_counts_repeated_words() {
    let similarity = text_similarity("alpha alpha beta", "alpha beta beta");
    assert!(
        (similarity - 0.5).abs() < 1e-9,
        "similarity was {similarity}"
    );
}

#[test]
fn normalize_lowercases_and_collapses_whitespace() {
    assert_eq!(
        corpus::normalize("  Alpha\n BETA\tgamma "),
        "alpha beta gamma"
    );
}

#[test]
fn read_urls_skips_comments_and_blank_lines() {
    let content = "# comment\n\nhttps://example.test/a\n   \nhttps://example.test/b  \n";
    assert_eq!(
        corpus::read_urls(content),
        urls(&["https://example.test/a", "https://example.test/b"])
    );
}

#[test]
fn run_counts_pass_fail_and_excluded_pages() {
    let reader = ScriptedReader::new(|engine, url| match (engine, url) {
        (Engine::Chrome, "https://example.test/broken") => Err(Error::Engine {
            engine: "chrome".to_string(),
            message: "no document".to_string(),
        }),
        (Engine::Obscura, "https://example.test/failing") => Ok(output(
            "<html><body><p>something else entirely</p></body></html>",
            20,
            30,
        )),
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&[
            "https://example.test/passing",
            "https://example.test/failing",
            "https://example.test/broken",
        ]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.pages, 3);
    assert_eq!(report.compared, 2);
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed, 1);
    assert_eq!(report.excluded, 1);
    assert!((report.pass_rate - 0.5).abs() < 1e-9);
    assert_eq!(report.results[0].status, PageStatus::Pass);
    assert_eq!(report.results[1].status, PageStatus::Fail);
    assert_eq!(report.results[2].status, PageStatus::ReferenceError);
    assert!(
        report.results[1]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("below the threshold")
    );
}

#[test]
fn an_engine_error_counts_as_a_failure_and_keeps_the_reference_cost() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => Err(Error::Engine {
            engine: "obscura".to_string(),
            message: "renderer crashed".to_string(),
        }),
        _ => Ok(output(REFERENCE_HTML, 60, 80)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.results[0].status, PageStatus::EngineError);
    assert_eq!(report.results[0].reference_peak_rss_bytes, 60);
    assert_eq!(report.results[0].reference_ms, 80);
    assert_eq!(report.failed, 1);
    assert_eq!(report.pass_rate, 0.0);
}

#[test]
fn a_challenge_page_is_an_engine_error() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => Ok(output(
            "<html><head><title>Just a moment...</title></head><body><div id=\"cf-chl-bypass\"></div></body></html>",
            20,
            30,
        )),
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.results[0].status, PageStatus::EngineError);
    assert!(
        report.results[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("challenge")
    );
}

#[test]
fn a_blocked_reference_excludes_the_page() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Chrome => Ok(output(
            "<html><head><title>403 Forbidden</title></head><body><h1>403 Forbidden</h1></body></html>",
            30,
            40,
        )),
        _ => Ok(output(REFERENCE_HTML, 20, 30)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.results[0].status, PageStatus::ReferenceError);
    assert!(
        report.results[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .starts_with("reference:")
    );
    assert_eq!(report.excluded, 1);
    assert_eq!(report.compared, 0);
}

#[test]
fn the_comparable_text_leaves_out_link_markers() {
    let html =
        "<html><body><h1>Title</h1><p>alpha</p><a href=\"https://one.test\">beta</a></body></html>";
    let text = webdex::extract::to_comparable_text(html);
    assert!(text.contains("beta"), "{text}");
    assert!(!text.contains('['), "{text}");
    assert!(!text.contains("https://one.test"), "{text}");
}

// One extra link used to renumber every later marker and the whole reference
// list, so two renderings of the same words looked different.
#[test]
fn an_extra_link_does_not_change_the_comparison() {
    let with_extra_link = "<html><body><p>alpha beta gamma</p><a href=\"https://one.test\"></a><a href=\"https://two.test\">delta</a></body></html>";
    let without =
        "<html><body><p>alpha beta gamma</p><a href=\"https://two.test\">delta</a></body></html>";
    let reader = ScriptedReader::new(move |engine, _url| match engine {
        Engine::Obscura => Ok(output(with_extra_link, 20, 30)),
        _ => Ok(output(without, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.results[0].status, PageStatus::Pass);
    assert_eq!(report.results[0].similarity, 1.0);
}

#[test]
fn a_failing_engine_reports_what_it_printed() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => {
            let mut attempt = output(REFERENCE_HTML, 20, 30);
            attempt.exit_code = Some(1);
            attempt.stderr_tail =
                "TypeError: Cannot read properties of undefined (reading 'get')".to_string();
            Ok(attempt)
        }
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    let reason = report.results[0].reason.as_deref().unwrap_or_default();
    assert!(reason.contains("the engine exited with code 1"), "{reason}");
    assert!(
        reason.contains("Cannot read properties of undefined"),
        "{reason}"
    );
}

#[test]
fn a_timed_out_engine_reports_what_it_printed() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => {
            let mut attempt = output(REFERENCE_HTML, 20, 30);
            attempt.timed_out = true;
            attempt.stderr_tail =
                "script deadline reached with load-delaying dynamic scripts still pending"
                    .to_string();
            Ok(attempt)
        }
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    let reason = report.results[0].reason.as_deref().unwrap_or_default();
    assert!(reason.contains("hit the time limit"), "{reason}");
    assert!(reason.contains("script deadline reached"), "{reason}");
}

#[test]
fn a_page_without_visible_text_reports_what_it_printed() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => {
            let mut attempt = output("<html><body></body></html>", 20, 30);
            attempt.stderr_tail =
                "TypeError: Cannot read properties of undefined (reading 'get')".to_string();
            Ok(attempt)
        }
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    let reason = report.results[0].reason.as_deref().unwrap_or_default();
    assert!(reason.contains("no visible text"), "{reason}");
    assert!(reason.contains("reading 'get'"), "{reason}");
}

#[test]
fn an_engine_error_reports_what_it_printed() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => {
            let mut attempt = output(REFERENCE_HTML, 20, 30);
            attempt.error = Some("the engine refused the page".to_string());
            attempt.stderr_tail = "Navigation failed: net::ERR_CONNECTION_REFUSED".to_string();
            Ok(attempt)
        }
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    let reason = report.results[0].reason.as_deref().unwrap_or_default();
    assert!(reason.contains("the engine refused the page"), "{reason}");
    assert!(reason.contains("ERR_CONNECTION_REFUSED"), "{reason}");
}

#[test]
fn the_corpus_pins_a_timezone_only_when_the_environment_has_none() {
    assert_eq!(corpus::timezone_to_pin(None), Some("UTC"));
    assert_eq!(
        corpus::timezone_to_pin(Some(std::ffi::OsStr::new("America/Lima"))),
        None
    );
}

#[test]
fn a_non_zero_exit_is_an_engine_error() {
    let reader = ScriptedReader::new(|engine, _url| match engine {
        Engine::Obscura => {
            let mut attempt = output(REFERENCE_HTML, 20, 30);
            attempt.exit_code = Some(9);
            Ok(attempt)
        }
        _ => Ok(output(REFERENCE_HTML, 30, 40)),
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&["https://example.test/page"]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.results[0].status, PageStatus::EngineError);
    assert!(
        report.results[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("exited with code 9")
    );
}

#[test]
fn medians_come_from_the_middle_page() {
    let reader = ScriptedReader::new(|engine, url| {
        let (peak, ms) = match url {
            "https://example.test/a" => (10, 100),
            "https://example.test/b" => (30, 300),
            _ => (20, 200),
        };
        match engine {
            Engine::Obscura => Ok(output(REFERENCE_HTML, peak, ms)),
            _ => Ok(output(REFERENCE_HTML, peak * 2, ms * 2)),
        }
    });
    let options = CorpusOptions {
        engine: Engine::Obscura,
        reference: Engine::Chrome,
        threshold: 0.95,
        budget_bytes: 512 * 1024 * 1024,
    };

    let report = corpus::run(
        &urls(&[
            "https://example.test/a",
            "https://example.test/b",
            "https://example.test/c",
        ]),
        &options,
        &Config::default(),
        &reader,
    );

    assert_eq!(report.median_engine_peak_rss_bytes, 20);
    assert_eq!(report.median_engine_ms, 200);
    assert_eq!(report.median_reference_peak_rss_bytes, 40);
    assert_eq!(report.median_reference_ms, 400);
}

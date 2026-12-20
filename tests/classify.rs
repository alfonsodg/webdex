//! Classification: which engine goes first for each kind of page.

use webdex::classify::{choose, Decision, Engine, Reason};
use webdex::probe::{analyze, Signals};

const STATIC_PAGE: &str = "<!doctype html><html><head><title>Static</title></head><body><h1>Heading</h1><p>This paragraph carries enough visible text to look like an ordinary article to the classifier, so the page is treated as static and goes to the lightest engine without running any heavy work at all.</p><p>A second paragraph adds more ordinary words so the visible text is comfortably above two hundred characters.</p></body></html>";

const SPA_PAGE: &str = r#"<!doctype html><html><head><title>App</title></head><body><div id="root"></div><script src="/bundle.js"></script><script>window.__NEXT_DATA__ = {};</script></body></html>"#;

const BOT_PAGE: &str = r#"<!doctype html><html><head><title>Just a moment</title></head><body><div id="cf-chl-bypass"></div><script src="/cdn-cgi/challenge-platform/h/b/orchestrate"></script></body></html>"#;

const EXOTIC_PAGE: &str = r#"<!doctype html><html><body><canvas id="c"></canvas><script>const socket = new WebSocket("wss://example.test/live"); navigator.serviceWorker.register("/sw.js"); const gl = document.getElementById("c").getContext("webgl");</script></body></html>"#;

#[test]
fn static_page_shows_no_javascript_signals() {
    let signals = analyze(STATIC_PAGE);
    assert!(signals.text_len >= 200, "text_len was {}", signals.text_len);
    assert!(!signals.needs_javascript);
    assert!(!signals.exotic_apis);
    assert!(!signals.bot_protection);
    assert_eq!(signals.external_scripts, 0);
}

#[test]
fn single_page_application_shell_needs_javascript() {
    let signals = analyze(SPA_PAGE);
    assert!(signals.needs_javascript);
    assert_eq!(signals.external_scripts, 1);
    assert!(signals.text_len < 200, "text_len was {}", signals.text_len);
}

#[test]
fn heavy_script_with_little_text_needs_javascript() {
    let filler = "var x = 1; ".repeat(4_000);
    let html = format!("<html><body><div>short</div><script>{filler}</script></body></html>");
    let signals = analyze(&html);
    assert!(
        signals.script_bytes > 20_000,
        "script_bytes was {}",
        signals.script_bytes
    );
    assert!(signals.needs_javascript);
}

#[test]
fn bot_wall_is_detected() {
    let signals = analyze(BOT_PAGE);
    assert!(signals.bot_protection);
}

#[test]
fn exotic_apis_are_detected() {
    let signals = analyze(EXOTIC_PAGE);
    assert!(signals.exotic_apis);
}

#[test]
fn ladder_runs_from_lightest_to_heaviest() {
    assert_eq!(Engine::Tinybrowser.heavier(), Some(Engine::Lightpanda));
    assert_eq!(Engine::Lightpanda.heavier(), Some(Engine::Obscura));
    assert_eq!(Engine::Obscura.heavier(), Some(Engine::Chrome));
    assert_eq!(Engine::Chrome.heavier(), None);
    assert!(Engine::Tinybrowser < Engine::Chrome);
}

#[test]
fn engine_names_round_trip() {
    for engine in Engine::ALL {
        assert_eq!(Engine::parse(engine.name()), Some(engine));
    }
    assert_eq!(Engine::parse("Chrome"), Some(Engine::Chrome));
    assert_eq!(Engine::parse(" obscura "), Some(Engine::Obscura));
    assert_eq!(Engine::parse("firefox"), None);
}

#[test]
fn static_page_goes_to_the_lightest_engine() {
    let decision = choose(&analyze(STATIC_PAGE), true);
    assert_eq!(
        decision,
        Decision {
            engine: Engine::Tinybrowser,
            reason: Reason::Static
        }
    );
}

#[test]
fn javascript_page_goes_to_lightpanda() {
    let decision = choose(&analyze(SPA_PAGE), true);
    assert_eq!(
        decision,
        Decision {
            engine: Engine::Lightpanda,
            reason: Reason::NeedsJavaScript
        }
    );
}

#[test]
fn bot_protected_page_goes_to_obscura() {
    let decision = choose(&analyze(BOT_PAGE), true);
    assert_eq!(
        decision,
        Decision {
            engine: Engine::Obscura,
            reason: Reason::BotProtected
        }
    );
}

#[test]
fn exotic_page_goes_to_chrome() {
    let decision = choose(&analyze(EXOTIC_PAGE), true);
    assert_eq!(
        decision,
        Decision {
            engine: Engine::Chrome,
            reason: Reason::ExoticApis
        }
    );
}

#[test]
fn exotic_apis_win_over_bot_protection() {
    let html = format!("{BOT_PAGE}<script>new WebSocket(\"wss://example.test\");</script>");
    let decision = choose(&analyze(&html), true);
    assert_eq!(decision.engine, Engine::Chrome);
}

#[test]
fn failed_probe_goes_to_the_most_tolerant_light_engine() {
    let decision = choose(&Signals::default(), false);
    assert_eq!(
        decision,
        Decision {
            engine: Engine::Obscura,
            reason: Reason::ProbeFailed
        }
    );
}

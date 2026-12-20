//! The judge: which rendered documents count as a usable page.

use webdex::judge::is_challenge;

#[test]
fn a_strong_challenge_marker_is_always_a_challenge() {
    let html = r#"<html><head><title>Just a moment</title></head><body><div id="cf-chl-bypass"></div></body></html>"#;
    assert!(is_challenge(html));
}

#[test]
fn a_short_forbidden_page_is_a_block_page() {
    let html =
        "<html><head><title>403 Forbidden</title></head><body><h1>403 Forbidden</h1></body></html>";
    assert!(is_challenge(html));
}

#[test]
fn a_short_interstitial_is_a_block_page() {
    let html = "<html><head><title>Oh noes!</title></head><body><h1>Oh noes!</h1><p>Your browser is not supported.</p></body></html>";
    assert!(is_challenge(html));
}

#[test]
fn a_long_article_that_mentions_a_block_stays_a_page() {
    let body = "The server answered 403 Forbidden when the token had expired. ".repeat(80);
    let html = format!("<html><body><article>{body}</article></body></html>");
    assert!(!is_challenge(&html));
}

#[test]
fn a_short_page_without_block_words_stays_a_page() {
    let html = "<html><body><h1>Hello</h1><p>A short page.</p></body></html>";
    assert!(!is_challenge(html));
}

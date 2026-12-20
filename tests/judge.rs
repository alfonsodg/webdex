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

// A news site with a reCAPTCHA badge is a page, not a challenge.
#[test]
fn a_long_page_with_a_captcha_widget_stays_a_page() {
    let body = "Breaking news from the newsroom, with more of the same. ".repeat(80);
    let html = format!(
        "<html><body><article>{body}</article><div class=\"g-recaptcha\"></div></body></html>"
    );
    assert!(!is_challenge(&html));
}

#[test]
fn a_short_page_with_a_captcha_widget_is_a_challenge() {
    let html =
        "<html><body><p>Checking your browser.</p><div class=\"g-recaptcha\"></div></body></html>";
    assert!(is_challenge(html));
}

// The refusal can be in the title alone: an Akamai page says so in the title and
// names its reference in the body.
#[test]
fn a_short_page_whose_title_refuses_the_request_is_a_block_page() {
    let html = "<html><head><title>Access Denied</title></head><body><p>Reference #18.97d7c617. errors.edgesuite.net</p></body></html>";
    assert!(is_challenge(html));
}

//! HTTP probe: reads the page without a browser and extracts the signals the
//! classifier needs.

use serde::Serialize;

use crate::config::Config;

/// A page with less visible text than this and a framework shell or heavy
/// scripts is treated as needing JavaScript.
pub const NEEDS_JS_TEXT_LIMIT: usize = 800;
/// Inline scripts above this size count as heavy.
pub const HEAVY_SCRIPT_BYTES: usize = 20_000;
/// The probe never keeps more than this many bytes of the response body.
pub const MAX_PROBE_BYTES: u64 = 2 * 1024 * 1024;

/// Markers of a client-rendered shell.
const SPA_MARKERS: [&str; 10] = [
    "id=\"root\"",
    "id='root'",
    "id=\"app\"",
    "id='app'",
    "id=\"__next\"",
    "id=\"__nuxt\"",
    "__next_data__",
    "data-reactroot",
    "ng-app",
    "data-v-app",
];

/// APIs the light engines do not implement.
const EXOTIC_MARKERS: [&str; 9] = [
    "new websocket(",
    "websocket(",
    "webglrenderingcontext",
    "getcontext(\"webgl\"",
    "getcontext('webgl'",
    "serviceworker.register",
    "rtcpeerconnection",
    "<video",
    "<canvas",
];

/// Markers of a bot wall or challenge page.
const BOT_MARKERS: [&str; 12] = [
    "cf-chl-bypass",
    "cf_chl_opt",
    "__cf_chl",
    "challenge-platform",
    "g-recaptcha",
    "hcaptcha",
    "datadome",
    "incapsula",
    "_incapsula_resource",
    "perimeterx",
    "px-captcha",
    "akamaighost",
];

/// What the probe learned about a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Signals {
    /// Length of the visible text, in characters.
    pub text_len: usize,
    /// Total size of inline scripts, in bytes.
    pub script_bytes: usize,
    /// Number of external scripts.
    pub external_scripts: usize,
    /// The page needs JavaScript to show its content.
    pub needs_javascript: bool,
    /// The page uses APIs the light engines do not implement.
    pub exotic_apis: bool,
    /// The page looks bot-protected.
    pub bot_protection: bool,
}

/// Result of the plain HTTP request.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// The request succeeded and returned an HTML document.
    pub ok: bool,
    /// HTTP status code, when there was a response.
    pub status: Option<u16>,
    /// Content-Type header, when there was a response.
    pub content_type: Option<String>,
    /// Response body, truncated to a bounded size.
    pub body: String,
    /// Signals extracted from the body.
    pub signals: Signals,
    /// Why the probe did not succeed, when it did not.
    pub error: Option<String>,
}

/// Extracts the classification signals from an HTML document.
pub fn analyze(html: &str) -> Signals {
    let lower = html.to_ascii_lowercase();
    let (text_len, script_bytes, external_scripts) = measure(html, &lower);
    let shell = SPA_MARKERS.iter().any(|marker| lower.contains(marker));
    Signals {
        text_len,
        script_bytes,
        external_scripts,
        needs_javascript: text_len < NEEDS_JS_TEXT_LIMIT
            && (shell || script_bytes > HEAVY_SCRIPT_BYTES),
        exotic_apis: EXOTIC_MARKERS.iter().any(|marker| lower.contains(marker)),
        bot_protection: BOT_MARKERS.iter().any(|marker| lower.contains(marker)),
    }
}

/// Walks the document once: visible text length, inline script bytes and the
/// number of external scripts. `lower` must be the ASCII-lowercase copy of
/// `html`, which keeps byte offsets identical.
fn measure(html: &str, lower: &str) -> (usize, usize, usize) {
    let mut text_len = 0usize;
    let mut script_bytes = 0usize;
    let mut external_scripts = 0usize;
    let mut index = 0usize;

    while index < lower.len() {
        let rest = &lower[index..];
        if rest.starts_with("<script") {
            let open_end = rest.find('>').map_or(lower.len(), |offset| index + offset);
            if lower[index..open_end].contains("src=") {
                external_scripts += 1;
            }
            let body_start = (open_end + 1).min(lower.len());
            let close = lower[body_start..]
                .find("</script")
                .map_or(lower.len(), |offset| body_start + offset);
            script_bytes += html[body_start..close].len();
            index = (close + "</script".len()).min(lower.len());
            continue;
        }
        if rest.starts_with("<style") || rest.starts_with("<!--") {
            let (close_marker, marker_len) = if rest.starts_with("<style") {
                ("</style", "</style".len())
            } else {
                ("-->", "-->".len())
            };
            let close = rest
                .find(close_marker)
                .map_or(lower.len(), |offset| index + offset);
            index = (close + marker_len).min(lower.len());
            continue;
        }
        if rest.starts_with('<') {
            let close = rest
                .find('>')
                .map_or(lower.len(), |offset| index + offset + 1);
            text_len += 1;
            index = close;
            continue;
        }
        let next = rest.find('<').map_or(lower.len(), |offset| index + offset);
        text_len += html[index..next].trim().chars().count();
        index = next;
    }

    (text_len, script_bytes, external_scripts)
}

/// Fetches the URL with a plain HTTP client and analyzes the body.
pub fn probe(url: &str, cfg: &Config) -> Probe {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(cfg.probe_timeout))
        .build()
        .into();

    let response = match agent.get(url).header("User-Agent", &cfg.user_agent).call() {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(code)) => {
            return Probe {
                status: Some(code),
                error: Some(format!("the server answered HTTP {code}")),
                ..Probe::default()
            };
        }
        Err(error) => {
            return Probe {
                error: Some(error.to_string()),
                ..Probe::default()
            };
        }
    };

    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let mut response = response;
    let body = match response
        .body_mut()
        .with_config()
        .limit(MAX_PROBE_BYTES)
        .read_to_string()
    {
        Ok(body) => body,
        Err(error) => {
            return Probe {
                status: Some(status),
                content_type,
                error: Some(format!("the body could not be read: {error}")),
                ..Probe::default()
            };
        }
    };

    let is_html = content_type
        .as_deref()
        .map_or(true, |value| value.contains("html"));
    if !is_html {
        return Probe {
            status: Some(status),
            content_type: content_type.clone(),
            error: Some(format!(
                "not an HTML document ({})",
                content_type.as_deref().unwrap_or("unknown type")
            )),
            ..Probe::default()
        };
    }

    Probe {
        ok: true,
        status: Some(status),
        content_type,
        signals: analyze(&body),
        body,
        error: None,
    }
}

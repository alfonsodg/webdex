//! Turning rendered HTML into the text the caller asked for.

/// Column width used when wrapping plain text.
const TEXT_WIDTH: usize = 100;

/// Visible text of an HTML document, wrapped at 100 columns.
pub fn to_text(html: &str) -> String {
    html2text::from_read(html.as_bytes(), TEXT_WIDTH).unwrap_or_else(|_| strip_tags(html))
}

/// Visible words of an HTML document for comparing two renderings of the same
/// page. It leaves out what the plain rendering adds around the words: the
/// `[12]` marker after every link, the reference list at the end, heading
/// prefixes and list bullets. One extra link renumbers every later marker, so
/// two identical pages would otherwise look different.
pub fn to_comparable_text(html: &str) -> String {
    html2text::from_read_with_decorator(
        html.as_bytes(),
        TEXT_WIDTH,
        html2text::render::TrivialDecorator::new(),
    )
    .unwrap_or_else(|_| strip_tags(html))
}

/// Markdown rendering of an HTML document.
pub fn to_markdown(html: &str) -> String {
    html2markdown::convert(html)
}

/// Contents of the first `<title>` element, trimmed and with the common
/// entities decoded.
pub fn title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = lower[open..].find('>')? + open + 1;
    let end = lower[start..].find("</title")? + start;
    let value = decode_entities(html[start..end].trim());
    (!value.is_empty()).then_some(value)
}

/// Last-resort conversion used when the HTML renderer fails: drop tags and
/// collapse whitespace.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside_tag = false;
    for character in html.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => {
                inside_tag = false;
                out.push(' ');
            }
            _ if !inside_tag => out.push(character),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Decodes the handful of entities that show up in titles.
fn decode_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

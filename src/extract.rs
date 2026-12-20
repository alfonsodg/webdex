//! Turning rendered HTML into the text the caller asked for.

/// Visible text of an HTML document, wrapped at 100 columns.
pub fn to_text(html: &str) -> String {
    unimplemented!("TODO: html2text::from_read")
}

/// Markdown rendering of an HTML document.
pub fn to_markdown(html: &str) -> String {
    unimplemented!("TODO: html2markdown::convert")
}

/// Contents of the first `<title>` element, trimmed.
pub fn title(html: &str) -> Option<String> {
    unimplemented!("TODO: find and decode the title element")
}

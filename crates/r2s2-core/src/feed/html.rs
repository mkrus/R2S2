/// Convert HTML to readable plain text.
///
/// Uses `htmd` for Markdown-like conversion (preserves headings, bullets,
/// blockquotes as ASCII equivalents). Falls back to stripping all tags if
/// htmd fails.
pub fn html_to_display_text(html: &str) -> String {
    match htmd::convert(html) {
        Ok(text) => text.trim().to_string(),
        Err(_) => strip_tags(html),
    }
}

/// Naive tag-stripping fallback: remove all `<...>` sequences and decode
/// common HTML entities.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(out.trim().to_string())
}

fn decode_entities(s: String) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_basic_html() {
        let result = html_to_display_text("<p>Hello <b>world</b></p>");
        assert!(result.contains("Hello"));
        assert!(result.contains("world"));
    }

    #[test]
    fn strips_tags_fallback() {
        assert_eq!(strip_tags("<p>Hello</p>"), "Hello");
    }

    #[test]
    fn decodes_entities_in_fallback() {
        assert_eq!(strip_tags("a &amp; b"), "a & b");
    }

    #[test]
    fn empty_input_returns_empty() {
        assert_eq!(html_to_display_text(""), "");
    }

    #[test]
    fn plain_text_passes_through() {
        let text = "Just plain text, no HTML.";
        let result = html_to_display_text(text);
        assert_eq!(result, text);
    }
}

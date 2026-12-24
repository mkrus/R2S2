use std::cell::RefCell;
use std::collections::HashSet;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{BufferQueue, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts};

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

/// The tags that go from a title with no trace.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "acronym", "b", "bdi", "bdo", "big", "cite", "code", "del", "dfn", "em", "font", "i", "img", "ins",
    "kbd", "mark", "nobr", "q", "s", "samp", "small", "span", "strike", "strong", "sub", "sup", "time", "tt", "u",
    "var", "wbr",
];

/// The tags that become a space in a title.
const BREAK_TAGS: &[&str] = &["br", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "ol", "p", "ul"];

/// The plain text of a feed or article title, on one line.
/// Only the tags of the two lists go, because a title can hold text such as `Vec<String>`.
pub fn title_to_plain_text(title: &str) -> String {
    // The lowercase letter of each close tag with a one-letter name.
    let closed: HashSet<char> = title
        .split("</")
        .skip(1)
        .filter_map(|tail| {
            let mut chars = tail.chars();
            let letter = chars.next()?.to_ascii_lowercase();
            chars.as_str().trim_start().starts_with('>').then_some(letter)
        })
        .collect();
    let mut html = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(start) = rest.find('<') {
        html.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some((len, replacement)) = title_tag(rest).filter(|&(len, _)| !is_type_parameter(&rest[..len], &closed)) {
            html.push_str(replacement);
            rest = &rest[len..];
        } else {
            html.push_str("&lt;");
            rest = &rest[1..];
        }
    }
    html.push_str(rest);

    let text: String = decode_html_text(&escape_bare_ampersands(&html))
        .chars()
        .filter(|&c| c.is_whitespace() || !(c.is_control() || matches!(c, '\u{ad}' | '\u{200b}' | '\u{feff}')))
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a tag is one uppercase letter that no close tag matches, such as the `<B>` of `Option<B>`.
fn is_type_parameter(tag: &str, closed: &HashSet<char>) -> bool {
    matches!(tag.as_bytes(), [b'<', letter, b'>']
        if letter.is_ascii_uppercase() && !closed.contains(&char::from(letter.to_ascii_lowercase())))
}

/// Escape each `&` that starts no `&…;`, as HTML also decodes some names with no semicolon.
fn escape_bare_ampersands(html: &str) -> String {
    let mut parts = html.split('&');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let name = part.trim_start_matches(|c: char| c == '#' || c.is_ascii_alphanumeric());
        out.push_str(if name.starts_with(';') { "&" } else { "&amp;" });
        out.push_str(part);
    }
    out
}

/// The length of the known tag at the start of `text`, and what replaces it.
fn title_tag(text: &str) -> Option<(usize, &'static str)> {
    let inner = text.strip_prefix('<')?;
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    let name_len = inner.find(|c: char| !c.is_ascii_alphanumeric())?;
    let (name, after) = inner.split_at(name_len);
    let is_in = |tags: &[&str]| tags.iter().any(|tag| tag.eq_ignore_ascii_case(name));
    let replacement = if is_in(INLINE_TAGS) {
        ""
    } else if is_in(BREAK_TAGS) {
        " "
    } else {
        return None;
    };

    let mut quote = None;
    let end = after.find(|c: char| {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            _ => {}
        }
        quote.is_none() && matches!(c, '<' | '>')
    })?;
    let attrs = after[..end].trim_end_matches('/');
    // The `=` tells attributes from text such as `a <b and c> d`.
    let is_tag = after[end..].starts_with('>')
        && (attrs.trim().is_empty() || (attrs.starts_with(char::is_whitespace) && attrs.contains('=')));
    is_tag.then(|| (text.len() - after.len() + end + 1, replacement))
}

#[derive(Default)]
struct TextSink(RefCell<String>);

impl TokenSink for TextSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<()> {
        if let Token::CharacterTokens(text) = token {
            self.0.borrow_mut().push_str(&text);
        }
        TokenSinkResult::Continue
    }
}

/// The text of HTML that has no tags, with its entities decoded.
fn decode_html_text(html: &str) -> String {
    let tokenizer = Tokenizer::new(TextSink::default(), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.0.take()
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

    #[test]
    fn a_title_loses_its_text_tags() {
        for (html, text) in [
            ("What <em>Dune</em> Has That Other Blockbusters Don\u{2019}t", "What Dune Has That Other Blockbusters Don\u{2019}t"),
            ("<STRONG class=\"x\">A</STRONG><span>b</span>", "Ab"),
            ("<a href='https://a.example/' title=\"1 > 0\">Link</a>", "Link"),
            ("<B>bold</B> <I>x</i>", "bold x"),
            ("<span>Why</span> PhantomData<S>", "Why PhantomData<S>"),
            ("H<sub>2</sub>O and <abbr>GC</abbr> for Box<A>", "H2O and GC for Box<A>"),
            ("<B>bold</B >", "bold"),
            ("One<br/>two<br />three<p>four</p>", "One two three four"),
        ] {
            assert_eq!(title_to_plain_text(html), text, "{html}");
        }
    }

    #[test]
    fn a_title_keeps_angle_brackets_that_are_not_text_tags() {
        for text in ["Vec<String> and <T>", "The <dialog> element", "1 < 2 > 0", "a <b and c> d", "I <3 you", "Cut <em", "<", "<b <", "<a=b>", "Option<B> explained",
            "Why PhantomData<S> matters", "fn f<I>(x: I)", "Result<P>"] {
            assert_eq!(title_to_plain_text(text), text);
        }
    }

    #[test]
    fn a_title_decodes_each_entity_once() {
        assert_eq!(title_to_plain_text("Q&amp;A &#8211; caf&eacute; &hellip;"), "Q&A \u{2013} caf\u{e9} \u{2026}");
        assert_eq!(title_to_plain_text("The &lt;em&gt; tag"), "The <em> tag");
        assert_eq!(title_to_plain_text("&amp;lt;"), "&lt;");
        assert_eq!(title_to_plain_text("AT&T & R&D"), "AT&T & R&D");
        assert_eq!(title_to_plain_text("?x=1&region=2&copy=4"), "?x=1&region=2&copy=4");
    }

    #[test]
    fn a_title_has_no_control_characters_and_single_spaces() {
        assert_eq!(title_to_plain_text(" \n A\t\r\n B&nbsp; C "), "A B C");
        assert_eq!(title_to_plain_text("A\nB\tC\u{85}D"), "A B C D");
        assert_eq!(title_to_plain_text("a\u{0}b\u{7}c\u{1b}d\u{9f}e\u{ad}f\u{200b}g\u{feff}h&#7;"), "abcdefgh");
        let family = "\u{1f468}\u{200d}\u{1f469}";
        assert_eq!(title_to_plain_text(family), family);
    }
}

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use slint::StyledText;

// The same options that Slint uses to parse styled text.
const PARSER_OPTIONS: Options = Options::ENABLE_STRIKETHROUGH;

/// Builds styled text from an article body in Markdown.
///
/// Falls back to plain text if Slint rejects the Markdown.
pub fn article_body(markdown: &str) -> StyledText {
    let parsed =
        simplify(markdown).and_then(|simplified| Ok(StyledText::from_markdown(&simplified)?));
    parsed.unwrap_or_else(|e| {
        log::warn!("article_body: {e}");
        StyledText::from_plain_text(markdown)
    })
}

/// Where blocks start, and whether a spacer goes before the next one.
enum Container {
    /// The document or a block quote. `has_block` is set once it holds a block.
    Blocks { has_block: bool },
    /// A list, whose items and their blocks stay together.
    List,
}

/// Puts a spacer before a block that follows another one in the same document or quote.
fn begin_block(events: &mut Vec<Event<'_>>, containers: &mut [Container]) {
    if let Some(Container::Blocks { has_block }) = containers.last_mut() {
        if *has_block {
            events.extend([
                Event::Start(Tag::Paragraph),
                Event::Text("\u{a0}".into()),
                Event::End(TagEnd::Paragraph),
            ]);
        }
        *has_block = true;
    }
}

/// Rewrites Markdown into the subset that `StyledText::from_markdown` accepts.
///
/// Slint rejects headings, images, code blocks, rules and most HTML.
/// Headings become bold paragraphs and images become links.
/// Code blocks become one inline code paragraph per line.
/// Rules and HTML are dropped.
///
/// `StyledText` puts no gap between paragraphs (slint-ui/slint#14586).
/// So a paragraph with only a non-breaking space separates two blocks,
/// except inside a list.
fn simplify(markdown: &str) -> anyhow::Result<String> {
    let mut events = Vec::new();
    let mut link_depth = 0;
    // For each open image: whether it became a link, and where its alt text starts.
    let mut images = Vec::new();
    // Inside a code block: whether it has emitted a line yet.
    let mut code_block_begun = None;
    let mut containers = vec![Container::Blocks { has_block: false }];

    for event in Parser::new_ext(markdown, PARSER_OPTIONS) {
        match event {
            Event::Start(Tag::Paragraph) => {
                begin_block(&mut events, &mut containers);
                events.push(event);
            }
            Event::Start(Tag::List(_)) => {
                begin_block(&mut events, &mut containers);
                containers.push(Container::List);
                events.push(event);
            }
            Event::Start(Tag::BlockQuote(_)) => {
                begin_block(&mut events, &mut containers);
                containers.push(Container::Blocks { has_block: false });
                events.push(event);
            }
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => {
                containers.pop();
                events.push(event);
            }
            Event::Start(Tag::Heading { .. }) => {
                begin_block(&mut events, &mut containers);
                events.extend([Event::Start(Tag::Paragraph), Event::Start(Tag::Strong)]);
            }
            Event::End(TagEnd::Heading(_)) => {
                events.extend([Event::End(TagEnd::Strong), Event::End(TagEnd::Paragraph)]);
            }
            Event::Start(Tag::Link { .. }) => {
                link_depth += 1;
                events.push(event);
            }
            Event::End(TagEnd::Link) => {
                link_depth -= 1;
                events.push(event);
            }
            Event::Start(Tag::Image {
                dest_url,
                title,
                id,
                ..
            }) => {
                // A link inside a link is not valid, so an image in a link keeps only its alt text.
                let as_link = link_depth == 0;
                if as_link {
                    events.push(Event::Start(Tag::Link {
                        link_type: LinkType::Inline,
                        dest_url,
                        title,
                        id,
                    }));
                }
                images.push((as_link, events.len()));
            }
            Event::End(TagEnd::Image) => {
                if let Some((as_link, alt_start)) = images.pop() {
                    if events.len() == alt_start {
                        events.push(Event::Text("image".into()));
                    }
                    if as_link {
                        events.push(Event::End(TagEnd::Link));
                    }
                }
            }
            Event::Start(Tag::CodeBlock(_)) => code_block_begun = Some(false),
            Event::End(TagEnd::CodeBlock) => code_block_begun = None,
            Event::Text(text) if code_block_begun.is_some() => {
                for line in text.lines().filter(|line| !line.trim().is_empty()) {
                    if code_block_begun == Some(false) {
                        begin_block(&mut events, &mut containers);
                        code_block_begun = Some(true);
                    }
                    events.extend([
                        Event::Start(Tag::Paragraph),
                        Event::Code(line.to_owned().into()),
                        Event::End(TagEnd::Paragraph),
                    ]);
                }
            }
            Event::Start(Tag::HtmlBlock)
            | Event::End(TagEnd::HtmlBlock)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Rule => {}
            event => events.push(event),
        }
    }

    let mut out = String::new();
    pulldown_cmark_to_cmark::cmark(events.iter(), &mut out, PARSER_OPTIONS)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepted(markdown: &str) -> String {
        let simplified = simplify(markdown).unwrap();
        if let Err(e) = StyledText::from_markdown(&simplified) {
            panic!("Slint rejects {simplified:?}: {e}");
        }
        simplified
    }

    #[test]
    fn keeps_inline_styles_and_links() {
        let out = accepted(
            "Some **bold**, *italic*, ~~gone~~, `code` and [a link](https://example.com).",
        );
        assert!(out.contains("**bold**"));
        assert!(out.contains("[a link](https://example.com)"));
    }

    #[test]
    fn heading_becomes_bold_paragraph() {
        assert_eq!(accepted("## Title\n\nText"), "**Title**\n\n\u{a0}\n\nText");
    }

    #[test]
    fn spacer_separates_paragraphs_but_not_lines() {
        assert_eq!(accepted("A\n\nB"), "A\n\n\u{a0}\n\nB");
        assert_eq!(accepted("A\nB"), "A\nB");
    }

    #[test]
    fn spacers_surround_a_list_but_not_its_items() {
        assert_eq!(
            accepted("Intro\n\n- one\n- two\n\nOutro"),
            "Intro\n\n\u{a0}\n\n* one\n* two\n\n\u{a0}\n\nOutro"
        );
        assert!(!accepted("* loose\n\n* list").contains('\u{a0}'));
    }

    #[test]
    fn spacer_separates_paragraphs_inside_a_quote() {
        assert_eq!(
            accepted("> A\n>\n> B"),
            "\n > \n > A\n > \n > \u{a0}\n > \n > B"
        );
    }

    #[test]
    fn image_becomes_link() {
        let out = accepted("![A cat](https://example.com/cat.png)");
        assert_eq!(out, "[A cat](https://example.com/cat.png)");
    }

    #[test]
    fn image_without_alt_text_gets_a_label() {
        let out = accepted("![](https://example.com/cat.png)");
        assert_eq!(out, "[image](https://example.com/cat.png)");
    }

    #[test]
    fn linked_image_keeps_outer_link() {
        let out = accepted("[![A cat](https://example.com/cat.png)](https://example.com)");
        assert_eq!(out, "[A cat](https://example.com)");
    }

    #[test]
    fn code_block_becomes_inline_code_lines() {
        let out = accepted("```\nlet a = 1;\n\nlet b = 2;\n```");
        assert_eq!(out, "`let a = 1;`\n\n`let b = 2;`");
    }

    #[test]
    fn drops_unsupported_blocks() {
        let out = accepted("> Quoted\n\n---\n\n<div>html</div>\n\nAfter <span>inline</span>");
        assert!(out.contains("> Quoted"));
        assert!(out.contains("After"));
        assert!(!out.contains("<"));
        assert!(!out.contains("---"));
    }

    #[test]
    fn block_quotes_are_kept() {
        let out = accepted(
            "> Outer
>
> > Inner

After",
        );
        let lines: Vec<&str> = out.lines().map(str::trim).collect();
        assert!(lines.contains(&"> Outer"), "{out:?}");
        assert!(
            lines
                .iter()
                .any(|line| line.matches('>').count() == 2 && line.ends_with("Inner")),
            "{out:?}"
        );
        assert!(lines.contains(&"After"), "{out:?}");
    }

    #[test]
    fn rewrites_inside_quotes_are_accepted() {
        let out = accepted(
            "> ## Title
>
> ```
> code
> ```",
        );
        assert!(out.contains("**Title**"), "{out:?}");
        assert!(out.contains("`code`"), "{out:?}");
    }

    #[test]
    fn lists_are_accepted() {
        accepted("* one\n* two\n  * nested\n\n1. first\n2. second");
        accepted("* loose\n\n* list\n\n  with paragraphs");
    }

    #[test]
    fn accepts_converted_feed_html() {
        let html = r#"
            <h2>Release notes</h2>
            <p><a href="https://example.com/big.png"><img src="https://example.com/small.png" alt=""></a></p>
            <p>New <strong>features</strong> and <em>fixes</em>. See <a href="https://example.com">the post</a>.</p>
            <blockquote><p>A quote with <code>code</code>.</p></blockquote>
            <pre><code>fn main() {}</code></pre>
            <hr>
            <ul><li>One</li><li>Two <ol><li>Nested</li></ol></li></ul>
            <table><tr><td>Cell</td></tr></table>
            <figure><img src="https://example.com/fig.png" alt="Figure"><figcaption>Caption</figcaption></figure>
        "#;
        accepted(&r2s2_core::feed::html::html_to_display_text(html));
    }

    #[test]
    fn converted_feed_html_keeps_text_and_link_urls() {
        let html = r#"<p>Fish &amp; chips, ~2x faster, <a href="https://example.com/?a=1&amp;b=2">a link</a>.</p>"#;
        let out = accepted(&r2s2_core::feed::html::html_to_display_text(html));
        let mut text = String::new();
        let mut urls = Vec::new();
        for event in Parser::new_ext(&out, PARSER_OPTIONS) {
            match event {
                Event::Text(t) => text.push_str(&t),
                Event::Start(Tag::Link { dest_url, .. }) => urls.push(dest_url.to_string()),
                _ => {}
            }
        }
        assert_eq!(text, "Fish & chips, ~2x faster, a link.");
        assert_eq!(urls, ["https://example.com/?a=1&b=2"]);
    }
}

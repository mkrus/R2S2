use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};
use r2s2_core::article_images::{ImageCache, download_address};
use r2s2_core::feed::parser::resolve_http;
use slint::StyledText;
use url::Url;

// The same options that Slint uses to parse styled text.
const PARSER_OPTIONS: Options = Options::ENABLE_STRIKETHROUGH;

/// The most of a stored text that a row reads.
const READ_LIMIT: usize = 4096;

/// The most characters of a row summary, more than any row can show.
const SUMMARY_LIMIT: usize = 1000;

/// The most different images of one article that are downloaded and shown.
const MAX_IMAGES: usize = 50;

/// Builds the body of an article from its Markdown, with each image as a link.
#[cfg(test)]
pub fn article_body(markdown: &str) -> StyledText {
    article_body_with_images(markdown, None, None)
}

/// Builds the body of an article, with each image that `cache` holds in place of its alt text.
/// With no cache, it reads no file.
/// A relative image address resolves against `link`, the article link.
///
/// The call decodes each image that it shows.
pub fn article_body_with_images(
    markdown: &str,
    link: Option<&str>,
    cache: Option<&ImageCache>,
) -> StyledText {
    let parsed = rewrite(markdown, link, cache).and_then(|out| {
        Ok(match cache {
            Some(cache) => StyledText::from_markdown_with_images(&out.markdown, cache.dir())?,
            None => StyledText::from_markdown(&out.markdown)?,
        })
    });
    or_plain_text(parsed, markdown)
}

/// The addresses of the images to download for an article, in body order.
pub fn image_addresses(markdown: &str, link: Option<&str>) -> Vec<Url> {
    rewrite(markdown, link, None).map(|out| out.addresses).unwrap_or_default()
}

/// Falls back to plain text if Slint rejects the Markdown.
fn or_plain_text(parsed: anyhow::Result<StyledText>, markdown: &str) -> StyledText {
    parsed.unwrap_or_else(|e| {
        log::warn!("article_body: {e}");
        StyledText::from_plain_text(markdown)
    })
}

/// The Markdown of a body with each image as a link.
#[cfg(test)]
fn simplify(markdown: &str) -> anyhow::Result<String> {
    Ok(rewrite(markdown, None, None)?.markdown)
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

/// Drops the spaces and line breaks at the start and end of inline content.
///
/// Bold text in Markdown cannot start or end with a space, including a non-breaking one.
fn trim_inline(events: &mut Vec<Event<'_>>) {
    let has_content = |event: &Event<'_>| match event {
        Event::Text(text) => !text.trim().is_empty(),
        event => !is_break(event),
    };
    let end = events.iter().rposition(has_content).map_or(0, |last| last + 1);
    events.truncate(end);
    let start = events.iter().position(has_content).unwrap_or(0);
    events.drain(..start);
    if let Some(Event::Text(text)) = events.first_mut() {
        *text = text.trim_start().to_owned().into();
    }
    if let Some(Event::Text(text)) = events.last_mut() {
        *text = text.trim_end().to_owned().into();
    }
}

/// The `http` or `https` URL of an image source.
/// A relative source needs a usable article link.
fn resolve(link: Option<&Url>, source: &str) -> Option<Url> {
    match Url::parse(source) {
        Ok(url) => matches!(url.scheme(), "http" | "https").then_some(url),
        Err(url::ParseError::RelativeUrlWithoutBase) => resolve_http(link?, source),
        Err(_) => None,
    }
}

/// A body as Slint takes it, and the addresses of its images.
struct Rewritten {
    markdown: String,
    addresses: Vec<Url>,
}

/// What the end of an image has to close.
struct OpenImage {
    in_own_link: bool,
    shown: bool,
    alt_start: usize,
}

/// Rewrites Markdown into the subset that `StyledText::from_markdown_with_images` accepts.
/// The only image sources that stay are names of files in `cache`.
///
/// Slint rejects headings, code blocks, rules and most HTML.
/// Headings become bold paragraphs.
/// An image that `cache` holds stays an image, inside a link to its address.
/// Each other image becomes a link.
/// A heading with no text is dropped.
/// Code blocks become one inline code paragraph per line.
/// Rules and HTML are dropped.
///
/// `StyledText` puts no gap between paragraphs (slint-ui/slint#14586).
/// So a paragraph with only a non-breaking space separates two blocks,
/// except inside a list.
fn rewrite(
    markdown: &str,
    link: Option<&str>,
    cache: Option<&ImageCache>,
) -> anyhow::Result<Rewritten> {
    let link = link
        .and_then(|link| Url::parse(link).ok())
        .filter(|link| matches!(link.scheme(), "http" | "https"));
    let mut addresses = Vec::new();
    let mut events = Vec::new();
    let mut link_depth = 0;
    let mut heading_start = 0;
    // What to close for each open image. `None` marks an image inside the alt text of another one.
    let mut images: Vec<Option<OpenImage>> = Vec::new();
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
            Event::Start(Tag::Heading { .. }) => heading_start = events.len(),
            Event::End(TagEnd::Heading(_)) => {
                let mut title = events.split_off(heading_start);
                trim_inline(&mut title);
                if !title.is_empty() {
                    begin_block(&mut events, &mut containers);
                    events.extend([Event::Start(Tag::Paragraph), Event::Start(Tag::Strong)]);
                    events.append(&mut title);
                    events.extend([Event::End(TagEnd::Strong), Event::End(TagEnd::Paragraph)]);
                }
            }
            Event::Start(Tag::Link { .. }) => {
                link_depth += 1;
                events.push(event);
            }
            Event::End(TagEnd::Link) => {
                link_depth -= 1;
                events.push(event);
            }
            // The alt text of an image can hold an image, which adds only its own alt text.
            Event::Start(Tag::Image { .. }) if !images.is_empty() => images.push(None),
            Event::Start(Tag::Image {
                dest_url,
                title,
                id,
                ..
            }) => {
                let target = resolve(link.as_ref(), &dest_url);
                let cached = target.as_ref().and_then(|target| {
                    let address = download_address(target);
                    if !addresses.contains(&address) {
                        if addresses.len() == MAX_IMAGES {
                            return None;
                        }
                        addresses.push(address.clone());
                    }
                    cache?.lookup(&address)
                });
                let relative = Url::parse(&dest_url) == Err(url::ParseError::RelativeUrlWithoutBase);
                let href: CowStr<'_> = match target {
                    Some(target) if cached.is_some() || relative => String::from(target).into(),
                    _ => dest_url,
                };
                // A link inside a link is not valid, so an image in a link gets none of its own.
                let in_own_link = link_depth == 0;
                if in_own_link {
                    events.push(Event::Start(Tag::Link {
                        link_type: LinkType::Inline,
                        dest_url: href,
                        title,
                        id,
                    }));
                }
                let shown = cached.is_some();
                if let Some(cached) = cached {
                    events.push(Event::Start(Tag::Image {
                        link_type: LinkType::Inline,
                        dest_url: cached.name.into(),
                        title: "".into(),
                        id: "".into(),
                    }));
                }
                images.push(Some(OpenImage { in_own_link, shown, alt_start: events.len() }));
            }
            Event::End(TagEnd::Image) => {
                if let Some(Some(image)) = images.pop() {
                    if events.len() == image.alt_start {
                        events.push(Event::Text("image".into()));
                    }
                    if image.shown {
                        events.push(Event::End(TagEnd::Image));
                    }
                    if image.in_own_link {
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
    pulldown_cmark_to_cmark::cmark(tighten_lists(events).iter(), &mut out, PARSER_OPTIONS)?;
    Ok(Rewritten { markdown: out, addresses })
}

/// For each list, in the order they start: whether it can be tight.
///
/// A block after a nested list or quote needs a blank line before it, which makes the list loose.
fn tight_lists(events: &[Event<'_>]) -> Vec<bool> {
    let mut tight = Vec::new();
    // For each open list or quote: the index of the list, and whether its open item holds a nested one.
    let mut open: Vec<(Option<usize>, bool)> = Vec::new();
    for event in events {
        if let Event::Start(Tag::Paragraph | Tag::List(_) | Tag::BlockQuote(_)) = event
            && let Some(&(Some(list), true)) = open.last()
        {
            tight[list] = false;
        }
        match event {
            Event::Start(Tag::List(_)) => {
                open.push((Some(tight.len()), false));
                tight.push(true);
            }
            Event::Start(Tag::BlockQuote(_)) => open.push((None, false)),
            Event::Start(Tag::Item) => {
                if let Some((_, has_nested)) = open.last_mut() {
                    *has_nested = false;
                }
            }
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => {
                open.pop();
                if let Some((_, has_nested)) = open.last_mut() {
                    *has_nested = true;
                }
            }
            _ => {}
        }
    }
    tight
}

fn is_break(event: &Event<'_>) -> bool {
    matches!(event, Event::SoftBreak | Event::HardBreak)
}

/// Makes each list tight where Markdown allows it, with line breaks between the paragraphs of an item.
///
/// `StyledText` starts a new line for each paragraph, also for the first one of a list item.
/// So the bullet of a loose list is alone on its line (slint-ui/slint#15651).
fn tighten_lists(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut tight_lists = tight_lists(&events).into_iter();
    // For each open list or quote: whether it is a tight list.
    let mut open = Vec::new();
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        let in_tight_list = open.last() == Some(&true);
        let event = match event {
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) if in_tight_list => {
                Event::HardBreak
            }
            event => event,
        };
        // Two breaks in a row leave a blank line, which makes the list loose.
        if in_tight_list
            && is_break(&event)
            && out.last().is_some_and(|last| is_break(last) || matches!(last, Event::Start(Tag::Item)))
        {
            continue;
        }
        match event {
            Event::Start(Tag::List(_)) => open.push(tight_lists.next().unwrap_or(false)),
            Event::Start(Tag::BlockQuote(_)) => open.push(false),
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => {
                open.pop();
            }
            _ => {}
        }
        // The last line of an item, or the line before a nested block, has no break after it.
        if matches!(
            event,
            Event::Start(Tag::List(_) | Tag::BlockQuote(_)) | Event::End(TagEnd::Item)
        ) {
            out.pop_if(|last| is_break(last));
        }
        out.push(event);
    }
    out
}

/// The first 4 KB of a stored text, cut at a `char` boundary, and whether the text was longer.
pub(crate) fn read_head(text: &str) -> (&str, bool) {
    if text.len() <= READ_LIMIT {
        return (text, false);
    }
    let end = (0..=READ_LIMIT).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    (&text[..end], true)
}

/// The part of the head that the summary reads.
/// A longer text is cut at the last line break within its head.
fn cut_head(head: &str, truncated: bool) -> &str {
    if !truncated {
        return head;
    }
    head.rfind('\n').map_or(head, |line_break| &head[..line_break])
}

/// The summary of an article row, from the head of its stored text.
/// When the cut at a line break leaves no text, the cut is at the character boundary.
pub(crate) fn head_summary(head: &str, truncated: bool) -> String {
    let source = cut_head(head, truncated);
    let summary = plain_summary(source);
    if summary.is_empty() && source.len() < head.len() { plain_summary(head) } else { summary }
}

/// The summary of an article row: the stored text with its Markdown removed.
#[cfg(test)]
fn row_summary(body: Option<&str>) -> String {
    let (head, truncated) = read_head(body.unwrap_or_default());
    head_summary(head, truncated)
}

/// The part of a stored text that the summary reads.
#[cfg(test)]
fn summary_source(text: &str) -> &str {
    let (head, truncated) = read_head(text);
    cut_head(head, truncated)
}

/// Whether raw HTML is a `<br>` tag.
fn is_line_break_tag(html: &str) -> bool {
    let name = html.trim().trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    name.trim().eq_ignore_ascii_case("br")
}

/// The text of `source` with its Markdown removed, as one line.
fn plain_summary(source: &str) -> String {
    let options = PARSER_OPTIONS | Options::ENABLE_TABLES;
    let mut out = String::new();
    // The text and the target of the open link, unless it is dropped.
    let mut link: Option<(String, String)> = None;
    let mut dropped_link = false;
    let mut image_depth = 0;
    let push = |out: &mut String, link: &mut Option<(String, String)>, text: &str| match link {
        Some((buffer, _)) => buffer.push_str(text),
        None => out.push_str(text),
    };

    for event in Parser::new_ext(source, options) {
        match event {
            Event::Start(Tag::Image { .. }) => image_depth += 1,
            Event::End(TagEnd::Image) => image_depth -= 1,
            Event::Start(Tag::Link { link_type, dest_url, .. }) => {
                if matches!(link_type, LinkType::Autolink | LinkType::Email) {
                    dropped_link = true;
                } else {
                    link = Some((String::new(), dest_url.to_string()));
                }
            }
            Event::End(TagEnd::Link) => {
                dropped_link = false;
                if let Some((text, target)) = link.take()
                    && text != target
                {
                    out.push_str(&text);
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if image_depth == 0 && !dropped_link {
                    push(&mut out, &mut link, &text);
                }
            }
            Event::SoftBreak | Event::HardBreak => push(&mut out, &mut link, " "),
            Event::InlineHtml(html) if is_line_break_tag(&html) => push(&mut out, &mut link, " "),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::TableHead
                | TagEnd::TableRow
                | TagEnd::TableCell,
            ) => out.push(' '),
            _ => {}
        }
    }

    let mut summary = String::new();
    let mut count = 0;
    for word in out.split(char::is_whitespace).filter(|word| !word.is_empty()) {
        if !summary.is_empty() {
            summary.push(' ');
            count += 1;
        }
        summary.push_str(word);
        count += word.chars().count();
        if count >= SUMMARY_LIMIT {
            break;
        }
    }
    let cut = summary.char_indices().nth(SUMMARY_LIMIT).map_or(summary.len(), |(i, _)| i);
    summary.truncate(cut);
    summary.truncate(summary.trim_end().len());
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_test::cache_with;

    fn accepted(markdown: &str) -> String {
        let simplified = simplify(markdown).unwrap();
        if let Err(e) = StyledText::from_markdown(&simplified) {
            panic!("Slint rejects {simplified:?}: {e}");
        }
        simplified
    }

    #[test]
    fn slint_loads_a_png_from_a_folder() {
        // A black PNG of one pixel.
        const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\
            \x3a\x7e\x9b\x55\0\0\0\x0aIDAT\x78\xda\x63\x60\0\0\0\x02\0\x01\xe5\x27\xde\xfc\
            \0\0\0\0IEND\xae\x42\x60\x82";
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("dot.png"), PNG).unwrap();

        let markdown = "![dot](dot.png)";
        let loaded = StyledText::from_markdown_with_images(markdown, dir.path()).unwrap();

        assert_ne!(loaded, StyledText::from_markdown(markdown).unwrap());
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
    fn a_heading_loses_the_spaces_at_its_ends() {
        let html = "<p>A</p><h2>Field of view&nbsp;</h2><p>B</p>";
        let markdown = r2s2_core::feed::html::html_to_display_text(html);
        assert_eq!(accepted(&markdown), "A\n\n\u{a0}\n\n**Field of view**\n\n\u{a0}\n\nB");
        assert_eq!(accepted("## \u{a0}Field\u{a0}of view"), "**Field\u{a0}of view**");
        assert_eq!(accepted("## \u{a0}*One* two&nbsp;\u{a0}"), accepted("## *One* two"));
        assert_eq!(accepted("## one *two*\u{a0}"), accepted("## one *two*"));
        assert_eq!(accepted("Title\n\u{a0}\n==="), "**Title**");
        assert_eq!(accepted("- ## Title\u{a0}\n\n  text"), accepted("- ## Title\n\n  text"));
    }

    #[test]
    fn a_heading_with_no_text_leaves_no_gap() {
        assert_eq!(accepted("A\n\n##\n\nB"), accepted("A\n\nB"));
        assert_eq!(accepted("A\n\n## \u{a0}\n\nB"), accepted("A\n\nB"));
        assert_eq!(accepted("## <i></i>\n\nB"), "B");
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
    fn an_item_text_starts_on_the_line_of_its_bullet_or_number() {
        assert_eq!(accepted("- one\n\n- two"), "* one\n* two");
        assert_eq!(article_body("- one\n\n- two"), article_body("- one\n- two"));
        assert_eq!(article_body("3. one\n\n4. two"), article_body("3. one\n4. two"));
        assert_eq!(
            article_body("- one\n\n  - inner\n\n  - last\n\n- two"),
            article_body("- one\n  - inner\n  - last\n- two")
        );
        assert_eq!(article_body("> - one\n>\n> - two"), article_body("> - one\n> - two"));
    }

    #[test]
    fn each_more_block_of_an_item_starts_a_line() {
        let lines = article_body("- one\n  more\n- two");
        assert_eq!(article_body("- one\n\n  more\n\n- two"), lines);
        assert_eq!(
            article_body("- # Title\n\n  text\n\n- two"),
            article_body("- **Title**\n  text\n- two")
        );
        assert_eq!(
            article_body("- one\n\n  ```\n  a\n\n  b\n  ```\n\n  more"),
            article_body("- one\n  `a`\n  `b`\n  more")
        );
    }

    #[test]
    fn a_line_of_dropped_html_in_an_item_leaves_no_blank_line() {
        let lines = article_body("- one\n  more\n- two");
        assert_eq!(article_body("- one\n\n  <i></i>\n\n  more\n\n- two"), lines);
        assert_eq!(article_body("- one\n  <i></i>\n\n  more\n\n- two"), lines);
        assert_eq!(article_body("- one\n  <i></i>\n  more\n\n- two"), lines);
        assert_eq!(article_body("- <i></i>\n\n  one\n\n  more\n\n- two"), lines);
    }

    #[test]
    fn a_heading_of_two_lines_in_an_item_is_accepted() {
        let html = "<ul><li><h3>Title<br>Subtitle</h3></li></ul>";
        let markdown = r2s2_core::feed::html::html_to_display_text(html);
        assert_eq!(accepted(&markdown), "* **Title**  \n  Subtitle");
    }

    #[test]
    fn a_quote_at_the_end_of_an_item_keeps_the_list_tight() {
        let out = accepted("- one\n\n  > A\n  >\n  > B\n\n- two");
        assert!(out.starts_with("* one\n"), "{out:?}");
        assert!(out.ends_with("\n* two"), "{out:?}");
        assert!(!out.contains("\n\n"), "{out:?}");
    }

    #[test]
    fn a_block_after_a_nested_list_or_quote_stays_out_of_it() {
        assert_eq!(
            accepted("- one\n\n  - inner\n\n  **after**\n\n- two"),
            "* one\n  \n  * inner\n  \n  **after**\n\n* two"
        );
        let quotes = accepted("- **one**\n\n  > A\n\n  > B\n\n- two");
        let starts = Parser::new_ext(&quotes, PARSER_OPTIONS)
            .filter(|event| matches!(event, Event::Start(Tag::BlockQuote(_))));
        assert_eq!(starts.count(), 2, "{quotes:?}");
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

    fn summary(markdown: &str) -> String {
        row_summary(Some(markdown))
    }

    #[test]
    fn a_summary_keeps_the_text_of_each_block_kind() {
        assert_eq!(summary("# Head"), "Head");
        assert_eq!(summary("- one\n- two"), "one two");
        assert_eq!(summary("> quoted"), "quoted");
        assert_eq!(summary("some *emphasis* and **strong**"), "some emphasis and strong");
        assert_eq!(summary("use `code` here"), "use code here");
        assert_eq!(summary("```\nlet a = 1;\n```"), "let a = 1;");
    }

    #[test]
    fn a_summary_keeps_the_text_of_a_link_and_drops_its_target() {
        assert_eq!(summary("see [the post](https://example.com/x) now"), "see the post now");
        assert_eq!(summary("see [example.com/x](https://other.example/y)"), "see example.com/x");
    }

    #[test]
    fn a_summary_drops_a_link_whose_text_is_its_target() {
        assert_eq!(summary("see [https://a.example](https://a.example) now"), "see now");
        assert_eq!(summary("see <https://a.example> now"), "see now");
        assert_eq!(summary("mail <me@a.example> now"), "mail now");
    }

    #[test]
    fn a_summary_drops_an_image_with_its_alt_text_and_a_rule_and_raw_html() {
        assert_eq!(summary("a ![alt text](https://a.example/i.png) b"), "a b");
        assert_eq!(summary("[![alt](https://a.example/i.png)](https://a.example)"), "");
        assert_eq!(summary("a\n\n---\n\nb"), "a b");
        assert_eq!(summary("a\n\n<div>\nhidden\n</div>\n\nb"), "a b");
        assert_eq!(summary("a <span>kept</span> b"), "a kept b");
        assert_eq!(summary("---"), "");
        assert_eq!(summary("<div>only html</div>"), "");
    }

    #[test]
    fn a_summary_puts_one_space_at_each_break_and_block_end() {
        assert_eq!(summary("one\ntwo"), "one two");
        assert_eq!(summary("one  \ntwo"), "one two");
        assert_eq!(summary("one\n\ntwo\n\n- a\n- b"), "one two a b");
    }

    #[test]
    fn a_summary_collapses_white_space_and_trims_the_ends() {
        assert_eq!(summary("  a \t\t b   "), "a b");
        assert_eq!(summary("a\u{a0}\u{a0}b"), "a b");
        assert_eq!(summary("\u{a0}a\u{a0}"), "a");
    }

    #[test]
    fn a_missing_body_gives_an_empty_summary() {
        assert_eq!(row_summary(None), "");
        assert_eq!(row_summary(Some("")), "");
    }

    #[test]
    fn a_summary_is_cut_at_1000_characters_on_a_character_boundary() {
        let long = "é".repeat(3000);
        let out = summary(&long);
        assert_eq!(out.chars().count(), 1000);
        assert!(out.chars().all(|c| c == 'é'));
        let words = "日本 ".repeat(1500);
        let out = summary(&words);
        assert!(out.chars().count() <= 1000);
        assert!(out.starts_with("日本 日本"));
        assert!(!out.ends_with(' '));
    }

    #[test]
    fn a_text_of_4_kb_or_less_is_read_whole() {
        let text = format!("{}tail", "a".repeat(4092));
        assert_eq!(text.len(), 4096);
        assert_eq!(summary_source(&text), text);
        assert!(summary(&format!("{} tail", "a ".repeat(400))).ends_with("tail"));
    }

    #[test]
    fn a_longer_text_is_cut_at_the_last_line_break_within_4_kb() {
        let text = format!("{}\n{}\n{}", "a".repeat(100), "b".repeat(3000), "c".repeat(2000));
        let read = summary_source(&text);
        assert_eq!(read, format!("{}\n{}", "a".repeat(100), "b".repeat(3000)));
        let none = "d".repeat(5000);
        assert_eq!(summary_source(&none).len(), 4096);
    }

    #[test]
    fn a_cut_with_no_line_break_stays_on_a_character_boundary() {
        let text = "é".repeat(3000);
        let read = summary_source(&text);
        assert_eq!(read.len(), 4096);
        assert!(text.starts_with(read));
        let odd = format!("a{}", "é".repeat(3000));
        assert_eq!(summary_source(&odd).len(), 4095);
    }

    #[test]
    fn a_cut_that_leaves_a_mark_open_shows_what_the_parser_gives() {
        let cut = format!("{} [open link](https://exam{}", "y ".repeat(2030), "z".repeat(100));
        let read = summary_source(&cut);
        assert!(read.ends_with("[open link](https://examzzzzzzzzzzz"), "{read}");
        assert_eq!(plain_summary("[open link](https://exam"), "[open link](https://exam");
    }

    #[test]
    fn a_table_keeps_its_cell_text_with_one_space_between_cells_and_rows() {
        assert_eq!(summary("| a | b |\n|---|---|\n| c | d |"), "a b c d");
        assert_eq!(summary("a|b\n-|-\n1|2"), "a b 1 2");
    }

    #[test]
    fn a_br_tag_is_a_line_break_in_any_spelling() {
        assert_eq!(summary("a<br>b"), "a b");
        assert_eq!(summary("a<br/>b"), "a b");
        assert_eq!(summary("a<BR>b"), "a b");
        assert_eq!(summary("a<br />b"), "a b");
        assert_eq!(summary("a<brx>b"), "ab");
    }

    #[test]
    fn a_link_that_holds_only_an_image_adds_nothing() {
        assert_eq!(summary("x [![alt](https://a.example/i.png)](https://a.example) y"), "x y");
    }

    #[test]
    fn a_line_break_cut_that_leaves_no_text_cuts_at_a_character_boundary_instead() {
        let leading_break = format!("\n{}", "a".repeat(5000));
        assert!(summary(&leading_break).starts_with("aaaa"));
        let image_first = format!("![](x)\n\n{}", "b".repeat(5000));
        assert!(summary(&image_first).starts_with("bbbb"));
        let normal = format!("one\n{}", "c".repeat(5000));
        assert_eq!(summary(&normal), "one", "a cut that leaves text stays at the line break");
    }

    const LINK: Option<&str> = Some("https://site.example/posts/1");

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    fn addresses(markdown: &str, link: Option<&str>) -> Vec<String> {
        image_addresses(markdown, link).into_iter().map(String::from).collect()
    }

    /// The name of the cache file of `address`.
    fn name_of(cache: &ImageCache, address: &str) -> String {
        cache.lookup(&url(address)).expect("the image is cached").name
    }

    fn rewritten(markdown: &str, link: Option<&str>, cache: Option<&ImageCache>) -> String {
        let out = rewrite(markdown, link, cache).unwrap().markdown;
        if let Err(e) = StyledText::from_markdown(&out) {
            panic!("Slint rejects {out:?}: {e}");
        }
        out
    }

    /// The sources of the images, and the targets of the links.
    fn sources_and_targets(markdown: &str) -> (Vec<String>, Vec<String>) {
        let (mut sources, mut targets) = (Vec::new(), Vec::new());
        for event in Parser::new_ext(markdown, PARSER_OPTIONS) {
            match event {
                Event::Start(Tag::Image { dest_url, .. }) => sources.push(dest_url.to_string()),
                Event::Start(Tag::Link { dest_url, .. }) => targets.push(dest_url.to_string()),
                _ => {}
            }
        }
        (sources, targets)
    }

    #[test]
    fn an_article_downloads_50_images_at_most() {
        assert_eq!(MAX_IMAGES, 50);
    }

    #[test]
    fn image_addresses_come_in_body_order_and_once_each() {
        let markdown = "![](https://b.example/2.png) [![](https://a.example/1.png#x)](https://x.example)\n\n\
            ![](https://b.example/2.png) ![](https://me:secret@a.example/1.png) ![](HTTP://c.example/3.png)";
        assert_eq!(
            addresses(markdown, LINK),
            ["https://b.example/2.png", "https://a.example/1.png", "http://c.example/3.png"]
        );
    }

    #[test]
    fn image_addresses_stop_at_50_different_ones() {
        let image = |i: usize| format!("![](https://a.example/{i}.png) ");
        let markdown = format!("{}{}", image(0), (0..60).map(image).collect::<String>());
        let found = addresses(&markdown, LINK);
        assert_eq!(found.len(), 50);
        assert_eq!(found[49], "https://a.example/49.png");
    }

    #[test]
    fn a_relative_image_address_resolves_against_a_usable_article_link() {
        let markdown = "![](pic.png) ![](/top.png) ![](//cdn.example/c.png)";
        assert_eq!(
            addresses(markdown, LINK),
            [
                "https://site.example/posts/pic.png",
                "https://site.example/top.png",
                "https://cdn.example/c.png",
            ]
        );
        for link in [None, Some("/posts/1"), Some("mailto:a@a.example"), Some("")] {
            assert_eq!(addresses(markdown, link), Vec::<String>::new(), "{link:?}");
        }
    }

    #[test]
    fn a_data_or_file_image_address_is_not_downloaded() {
        let markdown = "![](data:image/png;base64,AAAA) ![](file:///etc/passwd) ![](ftp://a.example/x)";
        assert_eq!(addresses(markdown, LINK), Vec::<String>::new());
    }

    #[test]
    fn a_cached_image_stays_an_image_inside_a_link_to_its_address() {
        let (_dir, cache) = cache_with(&["https://example.com/cat.png"], 3, 3);
        let name = name_of(&cache, "https://example.com/cat.png");
        let out = |markdown| rewritten(markdown, LINK, Some(&cache));

        assert_eq!(
            out("![A cat](https://example.com/cat.png)"),
            format!("[![A cat]({name})](https://example.com/cat.png)")
        );
        assert_eq!(
            out("![](https://example.com/cat.png)"),
            format!("[![image]({name})](https://example.com/cat.png)")
        );
        assert_eq!(
            out("[![A cat](https://example.com/cat.png) here](https://example.com)"),
            format!("[![A cat]({name}) here](https://example.com)")
        );
    }

    #[test]
    fn the_body_shows_a_cached_image_only_while_its_file_is_there() {
        let address = "https://example.com/cat.png";
        let (dir, cache) = cache_with(&[address], 3, 3);
        let markdown = "![A cat](https://example.com/cat.png)";
        let alt_text = article_body(markdown);
        let body = || article_body_with_images(markdown, LINK, Some(&cache));

        assert_ne!(body(), alt_text);
        assert_eq!(article_body_with_images(markdown, LINK, None), alt_text);
        std::fs::remove_file(cache.dir().join(name_of(&cache, address))).unwrap();
        assert_eq!(body(), alt_text);
        drop(dir);
        assert_eq!(body(), alt_text);
    }

    #[test]
    fn the_51st_image_stays_alt_text_even_when_cached() {
        let all: Vec<String> = (0..51).map(|i| format!("https://a.example/{i}.png")).collect();
        let (_dir, cache) = cache_with(&all.iter().map(String::as_str).collect::<Vec<_>>(), 1, 1);
        let markdown: String = all.iter().map(|a| format!("![]({a}) ")).collect();

        let (sources, targets) = sources_and_targets(&rewritten(&markdown, LINK, Some(&cache)));

        assert_eq!(sources.len(), 50);
        assert_eq!(targets, all);
        assert!(!sources.contains(&name_of(&cache, &all[50])));
    }

    #[test]
    fn a_relative_image_with_no_file_links_to_the_resolved_address() {
        let markdown = "![one](pic.png) [![two](/two.png)](https://x.example)";
        let alt_text = "[one](https://site.example/posts/pic.png) [two](https://x.example)";
        assert_eq!(rewritten(markdown, LINK, None), alt_text);
        let dir = tempfile::tempdir().unwrap();
        let empty = ImageCache::new(dir.path().to_owned());
        assert_eq!(rewritten(markdown, LINK, Some(&empty)), alt_text);

        let first: String = (0..50).map(|i| format!("![](https://a.example/{i}) ")).collect();
        let (_, targets) =
            sources_and_targets(&rewritten(&format!("{first}![](pic.png)"), LINK, Some(&empty)));
        assert_eq!(targets[50], "https://site.example/posts/pic.png");

        for link in [None, Some("mailto:a@a.example")] {
            assert_eq!(rewritten("![one](pic.png)", link, None), "[one](pic.png)", "{link:?}");
        }
    }

    #[test]
    fn a_source_from_the_feed_loads_no_file() {
        let other = "https://other.example/secret.png";
        let (_dir, cache) = cache_with(&[other], 3, 3);
        let name = name_of(&cache, other);
        let bodies = [
            format!("![a]({name})"),
            format!("![a](<{name}>)"),
            format!("![a](./{name})"),
            format!("![a](../images/{name})"),
            format!("![a](file:{name})"),
            format!("[![a]({name})](https://x.example)"),
            format!("## ![a]({name})"),
            format!("![![a]({name})](https://x.example/no.png)"),
            format!(r"\!\[a\]({name})"),
            format!("&#33;[a]({name})"),
            format!("!&#91;a&#93;({name})"),
            format!("`![a]({name})`"),
            format!("![a][r]\n\n[r]: {name}"),
        ];
        for markdown in &bodies {
            for link in [None, LINK] {
                assert_eq!(
                    article_body_with_images(markdown, link, Some(&cache)),
                    article_body_with_images(markdown, link, None),
                    "{markdown}"
                );
            }
        }
    }

    #[test]
    fn the_images_of_converted_feed_html_load() {
        let cases: [(&str, &[&str]); 9] = [
            (r#"<p><img src="https://a.example/1.png" alt="One"></p>"#, &["https://a.example/1.png"]),
            (r#"<p><img src="https://a.example/1.png"></p>"#, &["https://a.example/1.png"]),
            (
                r#"<a href="https://x.example"><img src="https://a.example/1.png" alt="One"></a>"#,
                &["https://a.example/1.png"],
            ),
            (
                r#"<figure><img src="/fig.png" alt="Fig" title="A title"><figcaption>Caption</figcaption></figure>"#,
                &["https://site.example/fig.png"],
            ),
            (r#"<h2><img src="https://a.example/h.png" alt="H"></h2>"#, &["https://a.example/h.png"]),
            (
                r#"<ul><li><img src="https://a.example/1.png" alt="One"></li><li>two</li></ul>"#,
                &["https://a.example/1.png"],
            ),
            (
                r#"<p>Hi <img src="https://s.w.org/images/core/emoji/15/72x72/1f642.png" alt="🙂" class="wp-smiley" style="height: 1em;"></p>"#,
                &["https://s.w.org/images/core/emoji/15/72x72/1f642.png"],
            ),
            (
                r#"<img src="https://t.example/p.gif?id=1&amp;r=2" width="1" height="1" alt="">"#,
                &["https://t.example/p.gif?id=1&r=2"],
            ),
            (
                r#"<p><img src="https://a.example/my photo (1).png?a=1&amp;b=2" alt="S"><img src="https://a.example/odd).png" alt="P"></p>"#,
                &["https://a.example/my%20photo%20(1).png?a=1&b=2", "https://a.example/odd).png"],
            ),
        ];
        for (html, expected) in cases {
            let markdown = r2s2_core::feed::html::html_to_display_text(html);
            assert_eq!(addresses(&markdown, LINK), expected, "{markdown}");
            let (_dir, cache) = cache_with(expected, 3, 3);
            let (sources, _) = sources_and_targets(&rewritten(&markdown, LINK, Some(&cache)));
            let names: Vec<String> = expected.iter().map(|a| name_of(&cache, a)).collect();
            assert_eq!(sources, names, "{markdown}");
            assert_ne!(
                article_body_with_images(&markdown, LINK, Some(&cache)),
                article_body_with_images(&markdown, LINK, None),
                "{markdown}"
            );
        }
    }
}

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, StartTag, TagToken, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use url::Url;

/// The icon links that a page declares, best first.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Declared {
    /// `apple-touch-icon` and `apple-touch-icon-precomposed`.
    pub touch: Vec<Url>,
    /// `icon` and `shortcut icon`.
    pub icon: Vec<Url>,
}

/// The bytes that the tokenizer gets between two looks at the clock.
/// A tag with many attributes costs time that grows with the square of their number.
const CHUNK: usize = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Touch,
    Icon,
}

struct Link {
    kind: Kind,
    url: Url,
    /// The largest declared size, as width times height.
    area: Option<u64>,
}

/// Collects the `<link>` tags of a page.
/// The content of some elements is not markup, such as a script, so it is skipped.
struct LinkSink<'a> {
    page_url: &'a Url,
    links: RefCell<Vec<Link>>,
}

impl TokenSink for LinkSink<'_> {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<()> {
        let TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        if tag.kind != StartTag {
            return TokenSinkResult::Continue;
        }
        match &*tag.name {
            "link" => {
                let attr = |name: &str| {
                    tag.attrs
                        .iter()
                        .find(|attr| &*attr.name.local == name)
                        .map(|attr| attr.value.to_string())
                };
                if let Some(link) = link_of(self.page_url, attr("rel"), attr("href"), attr("sizes")) {
                    self.links.borrow_mut().push(link);
                }
                TokenSinkResult::Continue
            }
            "script" => TokenSinkResult::RawData(RawKind::ScriptData),
            "style" | "iframe" | "noembed" | "noframes" | "xmp" => TokenSinkResult::RawData(RawKind::Rawtext),
            "title" | "textarea" => TokenSinkResult::RawData(RawKind::Rcdata),
            "plaintext" => TokenSinkResult::Plaintext,
            _ => TokenSinkResult::Continue,
        }
    }
}

fn link_of(page_url: &Url, rel: Option<String>, href: Option<String>, sizes: Option<String>) -> Option<Link> {
    let rel = rel?.to_ascii_lowercase();
    let mut touch = false;
    let mut icon = false;
    for token in rel.split_ascii_whitespace() {
        match token {
            "apple-touch-icon" | "apple-touch-icon-precomposed" => touch = true,
            "icon" => icon = true,
            _ => {}
        }
    }
    let kind = if touch {
        Kind::Touch
    } else if icon {
        Kind::Icon
    } else {
        return None;
    };
    let href = href?;
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let mut url = page_url.join(href).ok()?;
    url.set_fragment(None);
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(Link { kind, url, area: sizes.as_deref().and_then(largest_area) })
}

/// The largest `WxH` of a `sizes` value.
/// A token that is not `WxH` with positive numbers, such as `any`, counts for nothing.
fn largest_area(sizes: &str) -> Option<u64> {
    sizes
        .split_ascii_whitespace()
        .filter_map(|token| {
            let (width, height) = token.split_once(['x', 'X'])?;
            let number = |text: &str| {
                let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
                // A number too big for `u64` is read as the largest one.
                digits.then(|| text.parse::<u64>().unwrap_or(u64::MAX)).filter(|&n| n > 0)
            };
            Some(number(width)?.saturating_mul(number(height)?))
        })
        .max()
}

/// The icon links of a page, ranked, with the URLs resolved against `page_url`.
/// A link inside an element whose content is not markup, such as a script string, is not a link of the page.
/// A tag that a cut page leaves open is lost, and the rest stays.
/// The tokenizer gets the page in chunks.
/// After `limit` the parse stops, and the links found by then stay.
pub(crate) fn declared_icons(html: &str, page_url: &Url, limit: Duration) -> Declared {
    let sink = LinkSink { page_url, links: RefCell::new(Vec::new()) };
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let started = Instant::now();
    let mut rest = html;
    let mut finished = true;
    while !rest.is_empty() {
        if started.elapsed() >= limit {
            finished = false;
            break;
        }
        let mut end = CHUNK.min(rest.len());
        while !rest.is_char_boundary(end) {
            end += 1;
        }
        let (chunk, tail) = rest.split_at(end);
        let input = BufferQueue::default();
        input.push_back(StrTendril::from_slice(chunk));
        let _ = tokenizer.feed(&input);
        rest = tail;
    }
    if finished {
        tokenizer.end();
    }
    let links = tokenizer.sink.links.take();

    let mut seen = HashSet::new();
    let ranked = |kind: Kind| {
        let mut links: Vec<&Link> = links.iter().filter(|link| link.kind == kind).collect();
        // The sort is stable, so equal sizes keep the page order.
        links.sort_by_key(|link| (link.area.is_none(), Reverse(link.area)));
        links
    };
    let touch = ranked(Kind::Touch);
    let icon = ranked(Kind::Icon);
    let mut unique = |links: Vec<&Link>| -> Vec<Url> {
        links
            .into_iter()
            .filter(|link| seen.insert(link.url.clone()))
            .map(|link| link.url.clone())
            .collect()
    };
    Declared { touch: unique(touch), icon: unique(icon) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Url {
        Url::parse("https://site.example/blog/post").unwrap()
    }

    fn declared(html: &str) -> Declared {
        declared_icons(html, &page(), Duration::from_secs(60))
    }

    fn urls(list: &[Url]) -> Vec<&str> {
        list.iter().map(Url::as_str).collect()
    }

    #[test]
    fn a_link_inside_a_raw_text_element_is_not_a_candidate() {
        for tag in ["script", "style", "title", "textarea", "xmp", "iframe", "noembed", "noframes"] {
            let html = format!(
                r#"<{tag}>var a = '<link rel="icon" href="/in-{tag}.png">';</{tag}><link rel="icon" href="/after.png">"#
            );
            let found = declared(&html);
            assert_eq!(urls(&found.icon), ["https://site.example/after.png"], "{tag}");
        }
        let found = declared(r#"<plaintext><link rel="icon" href="/in-plaintext.png">"#);
        assert_eq!(found, Declared::default());
        let found = declared(r#"<link rel="icon" href="/before.png"><plaintext><link rel="icon" href="/in.png">"#);
        assert_eq!(urls(&found.icon), ["https://site.example/before.png"]);
    }

    #[test]
    fn a_raw_text_element_ends_at_its_own_end_tag() {
        let html = r#"<script>if (a < b) { x = "</scrip" } </script><link rel="icon" href="/ok.png"><style>a{}</style><link rel="icon" href="/ok2.png">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/ok.png", "https://site.example/ok2.png"]);
    }

    #[test]
    fn sizes_rank_the_largest_first_and_several_sizes_rank_by_the_largest() {
        let html = r#"
            <link rel="icon" href="/16.png" sizes="16x16">
            <link rel="icon" href="/many.png" sizes="16x16 64x64 32x32">
            <link rel="icon" href="/48.png" sizes="48x48">
            <link rel="icon" href="/wide.png" sizes="100x20">"#;
        let found = declared(html);
        assert_eq!(
            urls(&found.icon),
            [
                "https://site.example/many.png",
                "https://site.example/48.png",
                "https://site.example/wide.png",
                "https://site.example/16.png"
            ]
        );
    }

    #[test]
    fn unsized_links_come_after_sized_ones_in_page_order_and_any_ranks_as_unsized() {
        let html = r#"
            <link rel="icon" href="/a.png">
            <link rel="icon" href="/any.png" sizes="any">
            <link rel="icon" href="/bad.png" sizes="big">
            <link rel="icon" href="/zero.png" sizes="0x0">
            <link rel="icon" href="/16.png" sizes="16x16">
            <link rel="icon" href="/b.png">"#;
        let found = declared(html);
        assert_eq!(
            urls(&found.icon),
            [
                "https://site.example/16.png",
                "https://site.example/a.png",
                "https://site.example/any.png",
                "https://site.example/bad.png",
                "https://site.example/zero.png",
                "https://site.example/b.png"
            ]
        );
    }

    #[test]
    fn equal_sizes_keep_the_page_order() {
        let html = r#"<link rel="icon" href="/b.png" sizes="32x32"><link rel="icon" href="/a.png" sizes="32X32"><link rel="icon" href="/c.png" sizes="32x32">"#;
        assert_eq!(
            urls(&declared(html).icon),
            ["https://site.example/b.png", "https://site.example/a.png", "https://site.example/c.png"]
        );
    }

    #[test]
    fn a_link_with_icon_and_touch_counts_as_touch_only() {
        let html = r#"<link rel="icon apple-touch-icon" href="/both.png"><link rel="icon" href="/plain.png">"#;
        let found = declared(html);
        assert_eq!(urls(&found.touch), ["https://site.example/both.png"]);
        assert_eq!(urls(&found.icon), ["https://site.example/plain.png"]);
    }

    #[test]
    fn the_same_url_counts_once_at_its_best_place() {
        let html = r#"
            <link rel="icon" href="/same.png" sizes="16x16">
            <link rel="icon" href="/same.png" sizes="64x64">
            <link rel="icon" href="/other.png" sizes="32x32">
            <link rel="apple-touch-icon" href="/same.png">"#;
        let found = declared(html);
        assert_eq!(urls(&found.touch), ["https://site.example/same.png"]);
        assert_eq!(urls(&found.icon), ["https://site.example/other.png"]);
        let html = r#"<link rel="icon" href="/same.png" sizes="16x16"><link rel="icon" href="/x.png" sizes="32x32"><link rel="icon" href="/same.png" sizes="64x64">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/same.png", "https://site.example/x.png"]);
    }

    #[test]
    fn rel_tokens_ignore_case_and_need_a_whole_token() {
        let html = r#"
            <LINK REL="Shortcut ICON" HREF="/shortcut.ico">
            <link rel="ICON" href="/upper.png">
            <link rel="iconic" href="/iconic.png">
            <link rel="my-icon" href="/my.png">
            <link rel="stylesheet" href="/style.css">
            <link href="/no-rel.png">
            <link rel="APPLE-TOUCH-ICON" href="/touch.png">"#;
        let found = declared(html);
        assert_eq!(urls(&found.touch), ["https://site.example/touch.png"]);
        assert_eq!(urls(&found.icon), ["https://site.example/shortcut.ico", "https://site.example/upper.png"]);
    }

    #[test]
    fn precomposed_ranks_with_touch_by_size_then_page_order() {
        let html = r#"
            <link rel="apple-touch-icon" href="/a.png" sizes="57x57">
            <link rel="apple-touch-icon-precomposed" href="/p.png" sizes="152x152">
            <link rel="apple-touch-icon" href="/b.png">
            <link rel="apple-touch-icon-precomposed" href="/c.png">
            <link rel="apple-touch-icon apple-touch-icon-precomposed" href="/both.png" sizes="180x180">"#;
        let found = declared(html);
        assert_eq!(
            urls(&found.touch),
            [
                "https://site.example/both.png",
                "https://site.example/p.png",
                "https://site.example/a.png",
                "https://site.example/b.png",
                "https://site.example/c.png"
            ]
        );
        assert!(found.icon.is_empty());
    }

    #[test]
    fn unusable_hrefs_are_dropped() {
        let html = r#"
            <link rel="icon" href="">
            <link rel="icon" href="   ">
            <link rel="icon">
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" href="javascript:void(0)">
            <link rel="icon" href="http://[bad">
            <link rel="icon" href="ftp://site.example/a.ico">
            <link rel="icon" href="/good.png">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/good.png"]);
    }

    #[test]
    fn a_relative_href_resolves_against_the_page_url() {
        let html = r#"
            <link rel="icon" href="rel.png">
            <link rel="icon" href="/abs.png">
            <link rel="icon" href="//cdn.example/proto.png">
            <link rel="icon" href="  spaced.png  ">
            <link rel="icon" href="https://other.example/full.png?v=1">"#;
        assert_eq!(
            urls(&declared(html).icon),
            [
                "https://site.example/blog/rel.png",
                "https://site.example/abs.png",
                "https://cdn.example/proto.png",
                "https://site.example/blog/spaced.png",
                "https://other.example/full.png?v=1"
            ]
        );
    }

    #[test]
    fn real_pages_give_their_links() {
        let wikipedia = r#"<!DOCTYPE html><html><head><meta charset="UTF-8"><title>Page - Wikipedia</title>
            <link rel="icon" href="/static/favicon/wikipedia.ico">
            <link rel="apple-touch-icon" href="/static/apple-touch/wikipedia.png">
            <link rel="search" type="application/opensearchdescription+xml" href="/w/opensearch_desc.php"></head><body></body></html>"#;
        let found = declared(wikipedia);
        assert_eq!(urls(&found.touch), ["https://site.example/static/apple-touch/wikipedia.png"]);
        assert_eq!(urls(&found.icon), ["https://site.example/static/favicon/wikipedia.ico"]);

        let wordpress = r#"<html><head>
            <link rel="icon" href="https://s.example/cropped-32x32.png" sizes="32x32" />
            <link rel="icon" href="https://s.example/cropped-192x192.png" sizes="192x192" />
            <link rel="apple-touch-icon" href="https://s.example/cropped-180x180.png" />
            <meta name="msapplication-TileImage" content="https://s.example/cropped-270x270.png" /></head></html>"#;
        let found = declared(wordpress);
        assert_eq!(urls(&found.touch), ["https://s.example/cropped-180x180.png"]);
        assert_eq!(
            urls(&found.icon),
            ["https://s.example/cropped-192x192.png", "https://s.example/cropped-32x32.png"]
        );

        let any = r#"<link rel="icon" href="/icon.svg" sizes="any"><link rel="icon" href="/icon-32.png" sizes="32x32">"#;
        assert_eq!(urls(&declared(any).icon), ["https://site.example/icon-32.png", "https://site.example/icon.svg"]);
    }

    #[test]
    fn a_cut_page_keeps_the_tags_before_the_cut() {
        let html = r#"<link rel="icon" href="/a.png"><link rel="icon" href="/b.png"><link rel="ic"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/a.png", "https://site.example/b.png"]);
        let html = r#"<link rel="icon" href="/a.png"><link rel="icon" href="/b.p"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/a.png"]);
    }

    #[test]
    fn a_huge_size_does_not_overflow() {
        let html = r#"<link rel="icon" href="/huge.png" sizes="4294967296x4294967296"><link rel="icon" href="/big.png" sizes="512x512">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/huge.png", "https://site.example/big.png"]);
    }

    #[test]
    fn a_commented_out_link_is_not_a_candidate() {
        let html = r#"<!-- <link rel="icon" href="/old.png"> --><link rel="icon" href="/new.png">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/new.png"]);
    }

    #[test]
    fn a_size_too_big_for_u64_reads_as_the_largest() {
        let html = r#"<link rel="icon" href="/small.png" sizes="16x16"><link rel="icon" href="/big.png" sizes="99999999999999999999x1"><link rel="icon" href="/empty.png" sizes="x1">"#;
        assert_eq!(
            urls(&declared(html).icon),
            ["https://site.example/big.png", "https://site.example/small.png", "https://site.example/empty.png"]
        );
    }

    #[test]
    fn links_that_differ_only_in_the_fragment_are_one() {
        let html = r#"<link rel="icon" href="/a.png#1"><link rel="icon" href="/a.png#2">"#;
        assert_eq!(urls(&declared(html).icon), ["https://site.example/a.png"]);
    }

    #[test]
    fn a_slow_tag_stops_the_parse_and_keeps_the_links_found() {
        let attributes: String = (0..200_000).map(|i| format!(" a{i}")).collect();
        let html = format!(r#"<link rel="icon" href="/first.png"><link rel="icon" href="/slow.png"{attributes}>"#);
        let started = Instant::now();
        let found = declared_icons(&html, &page(), Duration::from_millis(100));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(urls(&found.icon), ["https://site.example/first.png"]);
    }

    #[test]
    fn a_normal_page_of_1_mb_gives_all_its_links() {
        let mut html = String::from(r#"<link rel="icon" href="/first.png">"#);
        while html.len() < 1024 * 1024 {
            html.push_str(r#"<div class="post" id="p1"><a href="/x?a=1&amp;b=2">Link text é</a><p>Some text.</p></div>"#);
        }
        html.push_str(r#"<link rel="icon" href="/last.png">"#);
        let found = declared_icons(&html, &page(), Duration::from_secs(60));
        assert_eq!(urls(&found.icon), ["https://site.example/first.png", "https://site.example/last.png"]);
    }

    const LINK: &str = r#"<link rel="icon" href="/after.png">"#;

    fn after_png(html: &str) -> Vec<String> {
        urls(&declared(html).icon).into_iter().map(String::from).collect()
    }

    #[test]
    fn a_character_that_straddles_a_chunk_cut_does_not_panic() {
        // One ASCII byte and 8192 two-byte characters: the last one crosses the cut at 16384.
        let html = format!("a{}{LINK}", "é".repeat(8192));
        assert!(!html.is_char_boundary(CHUNK));
        assert_eq!(after_png(&html), ["https://site.example/after.png"]);
    }

    #[test]
    fn a_cut_on_a_character_boundary_works() {
        let html = format!("{}{LINK}", "é".repeat(8192));
        assert!(html.is_char_boundary(CHUNK));
        assert_eq!(after_png(&html), ["https://site.example/after.png"]);
    }

    #[test]
    fn a_link_tag_split_across_a_cut_is_found() {
        let html = format!("{}{LINK}", " ".repeat(CHUNK - 10));
        assert_eq!(after_png(&html), ["https://site.example/after.png"]);
    }

    #[test]
    fn a_script_end_tag_split_across_a_cut_still_ends_the_script() {
        let start = r#"<script>var a = '<link rel="icon" href="/in-script.png">';"#;
        let html = format!("{start}{}</script>{LINK}", " ".repeat(CHUNK - start.len() - 4));
        assert_eq!(&html[CHUNK - 4..CHUNK + 4], "</script");
        assert_eq!(after_png(&html), ["https://site.example/after.png"]);
    }
}

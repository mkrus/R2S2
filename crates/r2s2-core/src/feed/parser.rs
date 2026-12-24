use feed_rs::parser as feed_parser;
use url::Url;

use crate::feed::html::{html_to_display_text, title_to_plain_text};
use crate::model::Article;

/// Feed-level metadata extracted alongside articles.
pub struct ParsedFeed {
    pub articles: Vec<Article>,
    /// Title sourced from the feed's channel/feed element (not an article title).
    pub title: Option<String>,
    /// The site link, set by the fetcher from `links` with [`site_link`].
    pub site_url: Option<String>,
    /// The links of the feed element, in feed order.
    pub links: Vec<FeedLink>,
    /// The images of the feed element: Atom `icon`, then `logo` or RSS `image`.
    /// Empty URIs are left out.
    /// `HttpFetcher::fetch` makes them absolute `http` or `https` URLs and drops the others.
    pub image_urls: Vec<String>,
}

/// A link of the feed element, as the parser gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedLink {
    /// As feed-rs resolves it against an absolute `xml:base` in scope, else as written.
    pub href: String,
    pub rel: Option<String>,
}

/// The URL with no user name and no password.
pub(crate) fn without_user_info(url: &Url) -> Url {
    let mut url = url.clone();
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// The text of a URL for the log, with no user name and no password.
/// The user name and password are the parts that the URL parser reads as user info.
/// So an unencoded password that holds a `/`, `?` or `#` gives a different URL, and it is shown.
/// Text that does not parse as a URL with a host is shown as it is, unless it holds an `@`.
/// Text with an `@` is then hidden, on purpose, as it may hold user info.
pub fn redacted(text: &str) -> String {
    match Url::parse(text) {
        Ok(url) if !url.cannot_be_a_base() => without_user_info(&url).into(),
        _ if !text.contains('@') => text.to_string(),
        _ => "<invalid url>".to_string(),
    }
}

/// Resolve `href` against `base` to an absolute `http` or `https` URL.
/// The URL takes no user name or password from `base`.
/// An `href` that is empty after white space is trimmed gives none.
pub fn resolve_http(base: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    let url = without_user_info(base).join(href).ok()?;
    (!href.is_empty() && matches!(url.scheme(), "http" | "https")).then_some(url)
}

/// The feed images that resolve against `base` to a usable URL, in order.
pub(crate) fn resolve_images(images: &[String], base: &Url) -> Vec<String> {
    images.iter().filter_map(|image| resolve_http(base, image)).map(String::from).collect()
}

/// Pick the site link: the first usable link with `rel="alternate"` or no `rel`,
/// else the first usable link.
/// A usable link resolves against `base` to an absolute `http` or `https` URL.
/// A link that resolves against `base` takes no user name or password from it.
pub fn site_link(links: &[FeedLink], base: &Url) -> Option<String> {
    let usable: Vec<(&FeedLink, Url)> = links
        .iter()
        .filter_map(|l| Some((l, resolve_http(base, &l.href)?)))
        .collect();
    let is_alternate = |l: &FeedLink| l.rel.as_deref().is_none_or(|r| r.eq_ignore_ascii_case("alternate"));
    let (_, url) = usable.iter().find(|(l, _)| is_alternate(l)).or(usable.first())?;
    Some(url.to_string())
}

/// Parse raw feed bytes (RSS or Atom).
///
/// `feed_id` is stamped onto every article. `Article::id` is set to 0 — the DB
/// assigns the real row ID on upsert.
pub fn parse_feed(bytes: &[u8], feed_id: i64) -> anyhow::Result<ParsedFeed> {
    let feed = feed_parser::parse(bytes)?;

    let title = feed.title.map(|t| title_to_plain_text(&t.content)).filter(|s| !s.is_empty());
    let links = feed.links.into_iter().map(|l| FeedLink { href: l.href, rel: l.rel }).collect();
    let image_urls = [feed.icon, feed.logo]
        .into_iter()
        .flatten()
        .map(|image| image.uri.trim().to_string())
        .filter(|uri| !uri.is_empty())
        .collect();

    let articles = feed
        .entries
        .into_iter()
        .map(|entry| entry_to_article(entry, feed_id))
        .collect();

    Ok(ParsedFeed { articles, title, site_url: None, links, image_urls })
}

fn entry_to_article(entry: feed_rs::model::Entry, feed_id: i64) -> Article {
    let guid = entry.id;

    let title = entry
        .title
        .map(|t| title_to_plain_text(&t.content))
        .filter(|s| !s.is_empty());

    let link = entry.links.into_iter().next().map(|l| l.href);

    // Prefer content over summary; convert HTML to plain text.
    let body = entry
        .content
        .and_then(|c| c.body)
        .or_else(|| entry.summary.map(|s| s.content))
        .map(|html| html_to_display_text(&html))
        .filter(|s| !s.is_empty());

    // Epoch milliseconds hold every jiff date that feed-rs gives, also before 1970.
    let published_at = entry
        .published
        .or(entry.updated)
        .and_then(|dt| chrono::DateTime::from_timestamp_millis(dt.timestamp().as_millisecond()));

    Article {
        id: 0, // DB assigns the real ID on upsert
        feed_id,
        guid,
        title,
        link,
        body,
        published_at,
        is_read: false,
        is_starred: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS_FIXTURE: &[u8] = br#"<?xml version="1.0"?>
<rss version="2.0">
  <channel>
    <title>Test Feed</title>
    <link>https://example.com</link>
    <item>
      <title>Article One</title>
      <link>https://example.com/1</link>
      <guid>https://example.com/1</guid>
      <description>&lt;p&gt;Body of article one.&lt;/p&gt;</description>
      <pubDate>Mon, 01 Jan 2024 12:00:00 +0000</pubDate>
    </item>
    <item>
      <title>Article Two</title>
      <link>https://example.com/2</link>
      <guid>https://example.com/2</guid>
    </item>
  </channel>
</rss>"#;

    const ATOM_FIXTURE: &[u8] = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Atom Feed</title>
  <entry>
    <id>urn:uuid:1</id>
    <title>Atom Article</title>
    <link href="https://example.com/atom/1"/>
    <content type="html">&lt;p&gt;Atom body.&lt;/p&gt;</content>
    <updated>2024-06-01T00:00:00Z</updated>
  </entry>
</feed>"#;

    #[test]
    fn parses_rss_items() {
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(parsed.articles.len(), 2);
        assert_eq!(parsed.articles[0].title.as_deref(), Some("Article One"));
        assert_eq!(parsed.articles[0].link.as_deref(), Some("https://example.com/1"));
        assert!(parsed.articles[0].body.as_ref().unwrap().contains("Body of article one"));
        assert_eq!(parsed.articles[0].feed_id, 1);
        assert!(!parsed.articles[0].is_read);
    }

    fn base() -> Url {
        Url::parse("https://feeds.example/dir/feed.xml").unwrap()
    }

    fn link(href: &str, rel: Option<&str>) -> FeedLink {
        FeedLink { href: href.into(), rel: rel.map(Into::into) }
    }

    fn atom_with_links(links: &str) -> Vec<u8> {
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>T</title><id>x</id>{links}</feed>"#
        )
        .into_bytes()
    }

    #[test]
    fn extracts_feed_title_and_links() {
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Test Feed"));
        assert_eq!(parsed.site_url, None);
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.links[0].href, "https://example.com/");
        let site = site_link(&parsed.links, &base()).unwrap();
        assert!(site.starts_with("https://example.com"), "{site}");
    }

    #[test]
    fn parsed_feed_keeps_the_links_in_order() {
        let xml = atom_with_links(
            r#"<link rel="self" href="https://a.example/self"/><link href="https://a.example/two"/><link rel="alternate" href="https://a.example/three"/>"#,
        );
        let hrefs: Vec<_> = parse_feed(&xml, 1).unwrap().links.into_iter().map(|l| l.href).collect();
        assert_eq!(hrefs, ["https://a.example/self", "https://a.example/two", "https://a.example/three"]);
    }

    #[test]
    fn site_link_prefers_alternate_or_no_rel() {
        let links = [
            link("https://a.example/self", Some("self")),
            link("https://a.example/plain", None),
            link("https://a.example/alt", Some("alternate")),
        ];
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://a.example/plain"));
        let links = [link("https://a.example/self", Some("self")), link("https://a.example/alt", Some("alternate"))];
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://a.example/alt"));
    }

    #[test]
    fn site_link_falls_back_to_the_first_usable_link() {
        let links = [link("https://a.example/self", Some("self")), link("https://a.example/other", Some("related"))];
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://a.example/self"));
        assert_eq!(site_link(&[], &base()), None);
    }

    #[test]
    fn site_link_from_atom_with_self_first_and_rss_without_links() {
        let xml = atom_with_links(r#"<link rel="self" href="https://a.example/feed"/><link rel="alternate" href="https://a.example/"/>"#);
        let parsed = parse_feed(&xml, 1).unwrap();
        assert_eq!(site_link(&parsed.links, &base()).as_deref(), Some("https://a.example/"));
        let rss = br#"<rss version="2.0"><channel><title>T</title></channel></rss>"#;
        assert_eq!(site_link(&parse_feed(rss, 1).unwrap().links, &base()), None);
    }

    #[test]
    fn site_link_skips_unusable_links_for_both_rules() {
        let links = [
            link("", Some("alternate")),
            link("   ", None),
            link("mailto:a@example.com", Some("alternate")),
            link("javascript:void(0)", None),
            link("https://a.example/self", Some("self")),
        ];
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://a.example/self"));
        assert_eq!(site_link(&links[..4], &base()), None);
    }

    #[test]
    fn rel_is_one_value_compared_without_case() {
        let pick = |rel: &str| site_link(&[link("https://a.example/x", Some(rel)), link("https://a.example/y", None)], &base());
        assert_eq!(pick("ALTERNATE").as_deref(), Some("https://a.example/x"));
        assert_eq!(pick("self alternate").as_deref(), Some("https://a.example/y"));
        assert_eq!(pick("alternates").as_deref(), Some("https://a.example/y"));
    }

    #[test]
    fn a_relative_alternate_link_wins_and_resolves_against_the_base() {
        let links = [link("/home", Some("self")), link("page", Some("alternate"))];
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://feeds.example/dir/page"));
    }

    #[test]
    fn an_absolute_xml_base_makes_the_links_absolute() {
        let xml = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:base="https://blog.example/root/">
  <title>T</title><id>x</id>
  <link href="home"/>
  <link rel="alternate" xml:base="https://other.example/" href="deep/page"/>
</feed>"#;
        let hrefs: Vec<_> = parse_feed(xml, 1).unwrap().links.into_iter().map(|l| l.href).collect();
        assert_eq!(hrefs, ["https://blog.example/root/home", "https://other.example/deep/page"]);
        let links = parse_feed(xml, 1).unwrap().links;
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://blog.example/root/home"));
    }

    #[test]
    fn an_empty_href_under_an_absolute_xml_base_is_the_base() {
        let feed = |base: &str, href: &str| {
            format!(
                r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"{base}><title>T</title><id>x</id>
<link rel="alternate" href="{href}"/><link rel="self" href="https://x.example/feed"/></feed>"#
            )
        };
        for href in ["", "   "] {
            let with = parse_feed(feed(r#" xml:base="https://blog.example/""#, href).as_bytes(), 1).unwrap();
            assert_eq!(site_link(&with.links, &base()).as_deref(), Some("https://blog.example/"), "{href:?}");
            let without = parse_feed(feed("", href).as_bytes(), 1).unwrap();
            assert_eq!(site_link(&without.links, &base()).as_deref(), Some("https://x.example/feed"), "{href:?}");
        }
    }

    #[test]
    fn a_link_resolved_against_the_base_takes_no_user_info_from_it() {
        let base = Url::parse("https://u:p@feeds.example/dir/feed.xml").unwrap();
        let links = [link("home", None)];
        assert_eq!(site_link(&links, &base).as_deref(), Some("https://feeds.example/dir/home"));
        let links = [link("https://v:q@site.example/", None)];
        assert_eq!(site_link(&links, &base).as_deref(), Some("https://v:q@site.example/"));
    }

    #[test]
    fn a_feed_image_resolved_against_the_base_takes_no_user_info_from_it() {
        let base = Url::parse("https://u:p@feeds.example/dir/feed.xml").unwrap();
        let images = ["img/a.png".to_string(), "  /b.png ".into(), "".into(), "mailto:a@b.example".into(), "https://c.example/c.png".into()];
        assert_eq!(
            resolve_images(&images, &base),
            ["https://feeds.example/dir/img/a.png", "https://feeds.example/b.png", "https://c.example/c.png"]
        );
    }

    #[test]
    fn a_url_for_the_log_has_no_user_info() {
        assert_eq!(redacted("https://u:p@h.example/f.xml?a=1"), "https://h.example/f.xml?a=1");
        assert_eq!(redacted("not a url"), "not a url");
        assert_eq!(redacted("u:p@host/feed"), "<invalid url>");
        assert_eq!(redacted("http://u:p@[bad"), "<invalid url>");
        assert_eq!(redacted("http://u:1234/ab@h/feed"), "http://u:1234/ab@h/feed");
        assert_eq!(redacted("mailto:u:p@h"), "<invalid url>");
    }

    #[test]
    fn a_relative_xml_base_with_no_absolute_base_is_not_used() {
        let xml = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:base="sub/">
  <title>T</title><id>x</id>
  <link href="home"/>
</feed>"#;
        let links = parse_feed(xml, 1).unwrap().links;
        assert_eq!(links[0].href, "home");
        assert_eq!(site_link(&links, &base()).as_deref(), Some("https://feeds.example/dir/home"));
    }

    #[test]
    fn the_guid_of_an_item_with_no_guid_does_not_depend_on_a_base() {
        let rss = br#"<rss version="2.0"><channel><title>T</title>
<item><title>No id</title><link>/posts/1</link></item></channel></rss>"#;
        let parsed = parse_feed(rss, 1).unwrap();
        assert_eq!(parsed.articles[0].guid, "ba93af52d1f2ad6adc184b7865eca5a1");
        assert_eq!(parsed.articles[0].link.as_deref(), Some("/posts/1"));
    }

    #[test]
    fn the_atom_icon_comes_before_the_atom_logo() {
        let xml = atom_with_links(r#"<logo>https://a.example/logo.png</logo><icon>https://a.example/icon.png</icon>"#);
        let parsed = parse_feed(&xml, 1).unwrap();
        assert_eq!(parsed.image_urls, ["https://a.example/icon.png", "https://a.example/logo.png"]);
        let xml = atom_with_links(r#"<logo>https://a.example/logo.png</logo>"#);
        assert_eq!(parse_feed(&xml, 1).unwrap().image_urls, ["https://a.example/logo.png"]);
        assert!(parse_feed(&atom_with_links(""), 1).unwrap().image_urls.is_empty());
    }

    #[test]
    fn an_atom_image_with_an_empty_uri_is_left_out() {
        let xml = atom_with_links("<icon>  </icon><logo>https://a.example/logo.png</logo>");
        assert_eq!(parse_feed(&xml, 1).unwrap().image_urls, ["https://a.example/logo.png"]);
    }

    #[test]
    fn a_relative_atom_image_stays_as_written_without_an_absolute_xml_base() {
        let xml = atom_with_links(r#"<icon>img/icon.png</icon>"#);
        assert_eq!(parse_feed(&xml, 1).unwrap().image_urls, ["img/icon.png"]);
        let xml = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:base="https://b.example/root/"><title>T</title><id>x</id><icon>icon.png</icon></feed>"#;
        assert_eq!(parse_feed(xml, 1).unwrap().image_urls, ["https://b.example/root/icon.png"]);
    }

    const RSS_091_IMAGE: &str = r#"<rss version="0.91"><channel><title>T</title><link>https://a.example/</link><description>d</description>
<image>{image}</image></channel></rss>"#;

    const RSS_10_IMAGE: &str = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/">
<channel rdf:about="https://a.example/"><title>T</title><link>https://a.example/</link><description>d</description>
<image rdf:resource="https://a.example/logo.png"/></channel>
<image rdf:about="https://a.example/logo.png">{image}</image>
<item rdf:about="https://a.example/1"><title>I</title><link>https://a.example/1</link></item></rdf:RDF>"#;

    const RSS_20_IMAGE: &str = r#"<rss version="2.0"><channel><title>T</title><image>{image}</image></channel></rss>"#;

    #[test]
    fn an_rss_image_url_is_read_in_rss_2_0_0_91_and_1_0() {
        let image = "<url>https://a.example/rss.png</url><title>T</title><link>https://a.example/</link>";
        for (name, template) in [("2.0", RSS_20_IMAGE), ("0.91", RSS_091_IMAGE), ("1.0", RSS_10_IMAGE)] {
            let xml = template.replace("{image}", image);
            let parsed = parse_feed(xml.as_bytes(), 1).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(parsed.image_urls, ["https://a.example/rss.png"], "{name}");
        }
    }

    #[test]
    fn an_rss_image_with_no_url_gives_no_image_in_rss_2_0_0_91_and_1_0() {
        let image = "<title>T</title><link>https://a.example/</link><url></url>";
        for (name, template) in [("2.0", RSS_20_IMAGE), ("0.91", RSS_091_IMAGE), ("1.0", RSS_10_IMAGE)] {
            let xml = template.replace("{image}", image);
            let parsed = parse_feed(xml.as_bytes(), 1).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(parsed.image_urls.is_empty(), "{name}: {:?}", parsed.image_urls);
        }
    }

    #[test]
    fn parses_atom_entries() {
        let parsed = parse_feed(ATOM_FIXTURE, 2).unwrap();
        assert_eq!(parsed.articles.len(), 1);
        assert_eq!(parsed.articles[0].title.as_deref(), Some("Atom Article"));
        assert!(parsed.articles[0].body.as_ref().unwrap().contains("Atom body"));
        assert_eq!(parsed.articles[0].feed_id, 2);
        assert_eq!(parsed.title.as_deref(), Some("Atom Feed"));
    }

    #[test]
    fn article_ids_are_zero_before_db_insert() {
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert!(parsed.articles.iter().all(|a| a.id == 0));
    }

    #[test]
    fn article_with_no_body_has_none() {
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        let two = parsed.articles.iter().find(|a| a.guid.contains("/2")).unwrap();
        assert!(two.body.is_none());
    }

    const DATED_ATOM: &[u8] = br#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Dates</title>
  <entry>
    <id>offset</id>
    <published>2024-06-01T02:30:00+02:00</published>
    <updated>2024-07-01T00:00:00Z</updated>
  </entry>
  <entry>
    <id>updated-only</id>
    <updated>2024-06-01T00:00:00Z</updated>
  </entry>
  <entry>
    <id>before-1970</id>
    <published>1969-12-31T23:59:59.250Z</published>
  </entry>
</feed>"#;

    #[test]
    fn dates_convert_to_utc() {
        let utc = |s: &str| Some(s.parse::<chrono::DateTime<chrono::Utc>>().unwrap());
        let rss = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(rss.articles[0].published_at, utc("2024-01-01T12:00:00Z"));
        assert_eq!(rss.articles[1].published_at, None);

        let atom = parse_feed(DATED_ATOM, 1).unwrap();
        let dates: Vec<_> = atom.articles.iter().map(|a| a.published_at).collect();
        assert_eq!(
            dates,
            [utc("2024-06-01T00:30:00Z"), utc("2024-06-01T00:00:00Z"), utc("1969-12-31T23:59:59.250Z")]
        );
    }

    #[test]
    fn invalid_bytes_returns_error() {
        assert!(parse_feed(b"not xml at all", 1).is_err());
    }

    #[test]
    fn titles_are_plain_text_in_rss_and_atom() {
        let cases = [
            ("What &lt;em&gt;Dune&lt;/em&gt; Has", "What Dune Has"),
            ("<![CDATA[What <em>Dune</em> Has]]>", "What Dune Has"),
            ("<![CDATA[It&#8217;s <i>AT&amp;T</i>]]>", "It\u{2019}s AT&T"),
            ("AT&amp;T &amp;#8211; news", "AT&T \u{2013} news"),
            ("A Vec&lt;String&gt; if 1 &lt; 2", "A Vec<String> if 1 < 2"),
        ];
        for (written, shown) in cases {
            let rss = format!(
                r#"<rss version="2.0"><channel><title>{written}</title><item><guid>1</guid><title>{written}</title></item></channel></rss>"#
            );
            let atom = |kind: &str| {
                format!(
                    r#"<feed xmlns="http://www.w3.org/2005/Atom"><title{kind}>{written}</title><id>x</id><entry><id>1</id><title{kind}>{written}</title></entry></feed>"#
                )
            };
            for xml in [rss, atom(""), atom(r#" type="html""#)] {
                let parsed = parse_feed(xml.as_bytes(), 1).unwrap();
                assert_eq!(parsed.title.as_deref(), Some(shown), "{xml}");
                assert_eq!(parsed.articles[0].title.as_deref(), Some(shown), "{xml}");
            }
        }
    }

    #[test]
    fn a_title_with_no_text_is_no_title() {
        let rss = br#"<rss version="2.0"><channel><title>&lt;b&gt; &lt;/b&gt;</title><item><guid>1</guid><title>&lt;img src="a.png"&gt;</title></item></channel></rss>"#;
        let parsed = parse_feed(rss, 1).unwrap();
        assert_eq!(parsed.title, None);
        assert_eq!(parsed.articles[0].title, None);
    }

    #[test]
    fn an_escaped_tag_in_a_title_stays_in_rss_and_goes_in_atom() {
        let title = "The &amp;lt;em&amp;gt; tag";
        let rss = format!(r#"<rss version="2.0"><channel><title>{title}</title></channel></rss>"#);
        assert_eq!(parse_feed(rss.as_bytes(), 1).unwrap().title.as_deref(), Some("The <em> tag"));
        // feed-rs unescapes an Atom title twice.
        let atom = format!(r#"<feed xmlns="http://www.w3.org/2005/Atom"><title type="html">{title}</title><id>x</id></feed>"#);
        assert_eq!(parse_feed(atom.as_bytes(), 1).unwrap().title.as_deref(), Some("The tag"));
    }
}

use crate::model::{Feed, Folder, LOCAL_SOURCE_ID};

/// A folder parsed from an OPML file, containing zero or more feed URLs.
#[derive(Debug, Clone, PartialEq)]
pub struct OpmlFolder {
    /// `None` means the feeds are ungrouped (top-level `<outline>` with xmlUrl).
    pub name: Option<String>,
    pub feed_urls: Vec<String>,
}

/// Parse an OPML document and return a flat list of folders with their feeds.
///
/// Supports two structures:
/// - Flat: `<outline xmlUrl="..."/>` at the top level → ungrouped
/// - Nested: `<outline text="Folder"><outline xmlUrl="..."/></outline>` → grouped
pub fn parse_opml(xml: &str) -> Vec<OpmlFolder> {
    let mut folders: Vec<OpmlFolder> = Vec::new();
    let mut ungrouped: Vec<String> = Vec::new();
    let mut current_folder: Option<(String, Vec<String>)> = None;
    let mut depth: usize = 0;

    for line in xml.lines() {
        let trimmed = line.trim();

        if trimmed.starts_with("<outline") {
            let xml_url = attr(trimmed, "xmlUrl").or_else(|| attr(trimmed, "xmlurl"));
            let text = attr(trimmed, "text").or_else(|| attr(trimmed, "title"));
            let self_closing = trimmed.ends_with("/>");

            match (depth, xml_url, text) {
                // Depth 0, no xmlUrl → folder container
                (0, None, Some(name)) if !self_closing => {
                    current_folder = Some((name, Vec::new()));
                }
                // Depth 0, has xmlUrl → ungrouped feed
                (0, Some(url), _) => {
                    ungrouped.push(url);
                }
                // Depth 1, has xmlUrl → feed inside a folder
                (1, Some(url), _) => {
                    if let Some((_, ref mut urls)) = current_folder {
                        urls.push(url);
                    } else {
                        ungrouped.push(url);
                    }
                }
                _ => {}
            }

            if !self_closing {
                depth += 1;
            }
        } else if trimmed.starts_with("</outline>") {
            depth = depth.saturating_sub(1);
            if depth == 0
                && let Some((name, urls)) = current_folder.take()
            {
                folders.push(OpmlFolder { name: Some(name), feed_urls: urls });
            }
        }
    }

    if !ungrouped.is_empty() {
        folders.push(OpmlFolder { name: None, feed_urls: ungrouped });
    }

    folders
}

/// Write the Local feeds as an OPML document, each in its folder.
///
/// Feeds with no folder go at the top level, and a folder with no feed is left out.
/// Each outline is on its own line, as `parse_opml` needs.
pub fn write_opml(folders: &[Folder], feeds: &[Feed]) -> String {
    let local: Vec<&Feed> = feeds.iter().filter(|f| f.source_id == LOCAL_SOURCE_ID).collect();
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n<head>\n<title>R2S2</title>\n</head>\n<body>\n",
    );
    for folder in folders {
        let inside: Vec<_> = local.iter().filter(|f| f.folder_id == Some(folder.id)).collect();
        if inside.is_empty() {
            continue;
        }
        xml.push_str(&format!("<outline text=\"{}\">\n", escape(&folder.name)));
        for feed in inside {
            write_feed(&mut xml, feed);
        }
        xml.push_str("</outline>\n");
    }
    for feed in &local {
        if !folders.iter().any(|folder| feed.folder_id == Some(folder.id)) {
            write_feed(&mut xml, feed);
        }
    }
    xml.push_str("</body>\n</opml>\n");
    xml
}

fn write_feed(xml: &mut String, feed: &Feed) {
    let title = feed.title.as_deref().unwrap_or(&feed.url);
    xml.push_str(&format!(
        "<outline type=\"rss\" text=\"{}\" xmlUrl=\"{}\"/>\n",
        escape(title),
        escape(&feed.url)
    ));
}

/// Escape an attribute value, so that it stays on one line.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            // XML allows no other such character, not even as a reference.
            c if !xml_allows(c) => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether an XML 1.0 document can hold the character.
fn xml_allows(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..)
}

/// Replace each XML entity and character reference with its character, in one pass.
/// Any other `&` stays as it is.
fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let (c, len) = entity(rest).unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// The character of the entity at the start of `text`, and the length of the entity.
fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.find(';')?;
    let c = match &text[1..end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        name => {
            let number = name.strip_prefix('#')?;
            let (digits, radix) = match number.strip_prefix('x') {
                Some(hex) => (hex, 16),
                None => (number, 10),
            };
            // `from_str_radix` also takes a sign.
            if !digits.chars().all(|c| c.is_digit(radix)) {
                return None;
            }
            char::from_u32(u32::from_str_radix(digits, radix).ok()?).filter(|&c| xml_allows(c))?
        }
    };
    Some((c, end + 1))
}

/// Extract the value of a named attribute from an XML tag string.
fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(decode_entities(&tag[start..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPML_NESTED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="1.0">
  <head><title>Feeds</title></head>
  <body>
    <outline text="Tech">
      <outline text="Hacker News" xmlUrl="https://news.ycombinator.com/rss"/>
      <outline text="Lobsters" xmlUrl="https://lobste.rs/rss"/>
    </outline>
    <outline text="News">
      <outline text="BBC" xmlUrl="https://feeds.bbci.co.uk/news/rss.xml"/>
    </outline>
  </body>
</opml>"#;

    const OPML_FLAT: &str = r#"<?xml version="1.0"?>
<opml version="1.0">
  <body>
    <outline text="Feed A" xmlUrl="https://a.com/rss"/>
    <outline text="Feed B" xmlUrl="https://b.com/rss"/>
  </body>
</opml>"#;

    const OPML_MIXED: &str = r#"<?xml version="1.0"?>
<opml version="1.0">
  <body>
    <outline text="Tech">
      <outline text="HN" xmlUrl="https://news.ycombinator.com/rss"/>
    </outline>
    <outline text="Ungrouped Feed" xmlUrl="https://ungrouped.com/rss"/>
  </body>
</opml>"#;

    #[test]
    fn parses_nested_opml() {
        let folders = parse_opml(OPML_NESTED);
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].name.as_deref(), Some("Tech"));
        assert_eq!(folders[0].feed_urls.len(), 2);
        assert!(folders[0].feed_urls[0].contains("ycombinator"));
        assert_eq!(folders[1].name.as_deref(), Some("News"));
        assert_eq!(folders[1].feed_urls.len(), 1);
    }

    #[test]
    fn parses_flat_opml_as_ungrouped() {
        let folders = parse_opml(OPML_FLAT);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, None);
        assert_eq!(folders[0].feed_urls.len(), 2);
    }

    #[test]
    fn parses_mixed_opml() {
        let folders = parse_opml(OPML_MIXED);
        let tech = folders.iter().find(|f| f.name.as_deref() == Some("Tech")).unwrap();
        assert_eq!(tech.feed_urls.len(), 1);
        let ungrouped = folders.iter().find(|f| f.name.is_none()).unwrap();
        assert_eq!(ungrouped.feed_urls.len(), 1);
        assert!(ungrouped.feed_urls[0].contains("ungrouped"));
    }

    #[test]
    fn empty_opml_returns_empty() {
        assert!(parse_opml("<opml><body></body></opml>").is_empty());
    }

    fn folder(id: i64, source_id: i64, name: &str) -> Folder {
        Folder { id, source_id, name: name.into(), position: 0 }
    }

    fn feed(source_id: i64, folder_id: Option<i64>, title: Option<&str>, url: &str) -> Feed {
        Feed {
            id: 0,
            source_id,
            folder_id,
            url: url.into(),
            title: title.map(Into::into),
            site_url: None,
            etag: None,
            last_modified: None,
            icon_attempted_at: None,
            position: 0,
        }
    }

    fn parsed(name: Option<&str>, urls: &[&str]) -> OpmlFolder {
        OpmlFolder { name: name.map(Into::into), feed_urls: urls.iter().map(|u| u.to_string()).collect() }
    }

    #[test]
    fn export_holds_each_local_feed_in_its_folder_and_no_other_feed() {
        let folders = [folder(1, 1, "Tech"), folder(2, 1, "Empty"), folder(3, 2, "Remote")];
        let feeds = [
            feed(1, Some(1), Some("A"), "https://a.example/feed"),
            feed(1, None, None, "https://b.example/feed"),
            feed(2, Some(3), Some("C"), "https://c.example/feed"),
            feed(2, None, Some("D"), "https://d.example/feed"),
            feed(1, Some(1), Some("E"), "https://e.example/feed"),
        ];
        let xml = write_opml(&folders, &feeds);
        assert_eq!(
            parse_opml(&xml),
            [
                parsed(Some("Tech"), &["https://a.example/feed", "https://e.example/feed"]),
                parsed(None, &["https://b.example/feed"]),
            ]
        );
        assert!(!xml.contains("Empty") && !xml.contains("Remote"), "{xml}");
        assert!(xml.contains(r#"text="https://b.example/feed""#), "a feed with no title: {xml}");
    }

    #[test]
    fn export_and_import_keep_special_characters() {
        let name = "R&D <\"new\"> d'été 日本 &amp;\nnext";
        let url = "https://example.com/ü?a=1&b=<2>&c=\"3\"&d=&amp;";
        let folders = [folder(1, 1, name)];
        let feeds = [feed(1, Some(1), Some("x\"/> <outline"), url)];
        let xml = write_opml(&folders, &feeds);
        assert_eq!(parse_opml(&xml), [parsed(Some(name), &[url])]);
        assert!(xml.contains("R&amp;D &lt;&quot;new&quot;&gt;"), "{xml}");
    }

    #[test]
    fn export_drops_characters_that_xml_does_not_allow() {
        let folders = [folder(1, 1, "a\u{1}b\u{fffe}c\u{ffff}d")];
        let feeds = [feed(1, Some(1), None, "https://a.example/feed")];
        assert!(write_opml(&folders, &feeds).contains(r#"text="abcd""#));
    }

    #[test]
    fn import_keeps_a_bad_numeric_reference_as_written() {
        let decoded = |value: &str| attr(&format!("<outline text=\"{value}\"/>"), "text").unwrap();
        for bad in ["&#+38;", "&#x+26;", "&#-38;", "&#0;", "&#1;", "&#x1F;", "&#xD800;", "&#xFFFE;", "&#65535;"] {
            assert_eq!(decoded(bad), bad);
        }
        assert_eq!(decoded("&#9;&#10;&#13;&#xFFFD;&#x10000;"), "\t\n\r\u{fffd}\u{10000}");
    }

    #[test]
    fn import_decodes_each_entity_once() {
        let decoded = |value: &str| attr(&format!("<outline text=\"{value}\"/>"), "text").unwrap();
        assert_eq!(decoded("&amp;amp;"), "&amp;");
        assert_eq!(decoded("&lt;&gt;&quot;&apos;&#38;&#x26;&#xe9;&#233;"), "<>\"'&&éé");
        assert_eq!(decoded("a&b &copy; &#; &#xZ; &#1114112; & ;"), "a&b &copy; &#; &#xZ; &#1114112; & ;");
        assert_eq!(decoded("?a=1&b=2&amp;c=3&"), "?a=1&b=2&c=3&");
    }
}

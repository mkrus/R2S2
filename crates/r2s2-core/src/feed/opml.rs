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
            if depth > 0 {
                depth -= 1;
            }
            if depth == 0 {
                if let Some((name, urls)) = current_folder.take() {
                    folders.push(OpmlFolder { name: Some(name), feed_urls: urls });
                }
            }
        }
    }

    if !ungrouped.is_empty() {
        folders.push(OpmlFolder { name: None, feed_urls: ungrouped });
    }

    folders
}

/// Extract the value of a named attribute from an XML tag string.
fn attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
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
}

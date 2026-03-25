use feed_rs::parser as feed_parser;

use crate::feed::html::html_to_display_text;
use crate::model::Article;

/// Parse raw feed bytes (RSS or Atom) into a list of articles.
///
/// `feed_id` is assigned to every article. `id` is set to 0 — the DB assigns
/// the real row ID on upsert.
pub fn parse_feed(bytes: &[u8], feed_id: i64) -> anyhow::Result<Vec<Article>> {
    let feed = feed_parser::parse(bytes)?;
    let articles = feed
        .entries
        .into_iter()
        .map(|entry| entry_to_article(entry, feed_id))
        .collect();
    Ok(articles)
}

fn entry_to_article(entry: feed_rs::model::Entry, feed_id: i64) -> Article {
    let guid = entry.id;

    let title = entry
        .title
        .map(|t| t.content)
        .filter(|s| !s.is_empty());

    let link = entry
        .links
        .into_iter()
        .next()
        .map(|l| l.href);

    // Prefer content over summary; convert HTML to plain text.
    let body = entry
        .content
        .and_then(|c| c.body)
        .or_else(|| entry.summary.map(|s| s.content))
        .map(|html| html_to_display_text(&html))
        .filter(|s| !s.is_empty());

    let published_at = entry
        .published
        .or(entry.updated)
        .map(|dt| dt.with_timezone(&chrono::Utc));

    Article {
        id: 0,
        feed_id,
        guid,
        title,
        link,
        body,
        published_at,
        is_read: false,
        is_starred: false,
        feedly_entry_id: None,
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
        let articles = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(articles.len(), 2);
        assert_eq!(articles[0].title.as_deref(), Some("Article One"));
        assert_eq!(articles[0].link.as_deref(), Some("https://example.com/1"));
        assert!(articles[0].body.as_ref().unwrap().contains("Body of article one"));
        assert_eq!(articles[0].feed_id, 1);
        assert!(!articles[0].is_read);
    }

    #[test]
    fn parses_atom_entries() {
        let articles = parse_feed(ATOM_FIXTURE, 2).unwrap();
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].title.as_deref(), Some("Atom Article"));
        assert!(articles[0].body.as_ref().unwrap().contains("Atom body"));
        assert_eq!(articles[0].feed_id, 2);
    }

    #[test]
    fn article_ids_are_zero_before_db_insert() {
        let articles = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert!(articles.iter().all(|a| a.id == 0));
    }

    #[test]
    fn article_with_no_body_has_none() {
        let articles = parse_feed(RSS_FIXTURE, 1).unwrap();
        // "Article Two" has no description
        let two = articles.iter().find(|a| a.guid.contains("/2")).unwrap();
        assert!(two.body.is_none());
    }

    #[test]
    fn invalid_bytes_returns_error() {
        assert!(parse_feed(b"not xml at all", 1).is_err());
    }
}

use feed_rs::parser as feed_parser;

use crate::feed::html::html_to_display_text;
use crate::model::Article;

/// Feed-level metadata extracted alongside articles.
pub struct ParsedFeed {
    pub articles: Vec<Article>,
    /// Title sourced from the feed's channel/feed element (not an article title).
    pub title: Option<String>,
    /// Primary link for the feed's website.
    pub site_url: Option<String>,
}

/// Parse raw feed bytes (RSS or Atom).
///
/// `feed_id` is stamped onto every article. `Article::id` is set to 0 — the DB
/// assigns the real row ID on upsert.
pub fn parse_feed(bytes: &[u8], feed_id: i64) -> anyhow::Result<ParsedFeed> {
    let feed = feed_parser::parse(bytes)?;

    let title = feed.title.map(|t| t.content).filter(|s| !s.is_empty());
    let site_url = feed.links.into_iter().next().map(|l| l.href);

    let articles = feed
        .entries
        .into_iter()
        .map(|entry| entry_to_article(entry, feed_id))
        .collect();

    Ok(ParsedFeed { articles, title, site_url })
}

fn entry_to_article(entry: feed_rs::model::Entry, feed_id: i64) -> Article {
    let guid = entry.id;

    let title = entry
        .title
        .map(|t| t.content)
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
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(parsed.articles.len(), 2);
        assert_eq!(parsed.articles[0].title.as_deref(), Some("Article One"));
        assert_eq!(parsed.articles[0].link.as_deref(), Some("https://example.com/1"));
        assert!(parsed.articles[0].body.as_ref().unwrap().contains("Body of article one"));
        assert_eq!(parsed.articles[0].feed_id, 1);
        assert!(!parsed.articles[0].is_read);
    }

    #[test]
    fn extracts_feed_title_and_site_url() {
        let parsed = parse_feed(RSS_FIXTURE, 1).unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Test Feed"));
        assert!(parsed.site_url.as_deref().unwrap_or("").starts_with("https://example.com"));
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
}

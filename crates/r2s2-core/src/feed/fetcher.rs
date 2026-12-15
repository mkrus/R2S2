use std::time::Duration;

use reqwest::{Client, StatusCode};

use crate::feed::parser::{parse_feed, redacted, resolve_images, site_link};
use crate::store::{FeedFetcher, FetchResult};

/// HTTP implementation of [`FeedFetcher`].
///
/// Sends conditional requests using `If-None-Match` and
/// `If-Modified-Since` headers when etag/last_modified are available,
/// avoiding redundant parsing when feeds haven't changed.
pub struct HttpFetcher {
    client: Client,
}

impl HttpFetcher {
    pub fn new() -> anyhow::Result<Self> {
        let client = Client::builder()
            .user_agent(concat!("r2s2/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { client })
    }
}


impl FeedFetcher for HttpFetcher {
    async fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> anyhow::Result<FetchResult> {
        let mut req = self.client.get(url);

        if let Some(etag) = etag {
            req = req.header("If-None-Match", etag);
        }
        if let Some(lm) = last_modified {
            req = req.header("If-Modified-Since", lm);
        }

        let response = req.send().await?;
        let final_url = response.url().clone();

        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(FetchResult::NotModified);
        }

        if !response.status().is_success() {
            anyhow::bail!("fetch {}: HTTP {}", redacted(url), response.status());
        }

        let new_etag = response
            .headers()
            .get("ETag")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let new_last_modified = response
            .headers()
            .get("Last-Modified")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let bytes = response.bytes().await?;
        // feed_id is unknown at this layer; the sync loop stamps the correct id
        // onto each article after matching the URL to its DB row.
        let mut parsed = parse_feed(&bytes, 0)?;
        parsed.site_url = site_link(&parsed.links, &final_url);
        parsed.image_urls = resolve_images(&parsed.image_urls, &final_url);

        Ok(FetchResult::Feed {
            parsed,
            etag: new_etag,
            last_modified: new_last_modified,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    /// A fetcher that connects to local test servers directly, even with a proxy set.
    fn local_fetcher() -> HttpFetcher {
        let client = Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
        HttpFetcher { client }
    }

    /// Answers one request with `status` on a free local port, and returns the URL.
    fn serve_once(status: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/feed", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            // Read the whole request, so that the close doesn't reset the connection.
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let _ = write!(&stream, "HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
        });
        url
    }

    #[tokio::test]
    async fn a_failed_status_names_the_status_and_the_url() {
        let url = serve_once("404 Not Found");
        let e = local_fetcher().fetch(&url, None, None).await.err().expect("an error");
        let message = e.to_string();
        assert!(message.contains("404 Not Found"), "{message}");
        assert!(message.contains(&url), "{message}");
    }

    #[tokio::test]
    async fn a_failed_status_hides_the_user_info() {
        let url = serve_once("500 Internal Server Error").replace("http://", "http://u:secret@");
        let e = local_fetcher().fetch(&url, None, None).await.err().expect("an error");
        let message = e.to_string();
        assert!(message.contains("500"), "{message}");
        assert!(!message.contains("secret"), "{message}");
    }

    #[tokio::test]
    async fn not_modified_is_not_an_error() {
        let url = serve_once("304 Not Modified");
        let result = local_fetcher().fetch(&url, Some("\"e\""), None).await.unwrap();
        assert!(matches!(result, FetchResult::NotModified));
    }

    /// Answers each request in turn with the next raw response, and returns the base URL.
    fn serve_all(responses: Vec<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let _ = stream.write_all(response.as_bytes());
            }
        });
        base
    }

    fn redirect(to: &str) -> String {
        format!("HTTP/1.1 302 Found\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
    }

    fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/xml\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    async fn site_url_after_redirect(body: &str) -> Option<String> {
        let base = serve_all(vec![redirect("/new/feed.xml"), ok(body)]);
        let result = local_fetcher().fetch(&format!("{base}/old"), None, None).await.unwrap();
        let FetchResult::Feed { parsed, .. } = result else { panic!("a feed") };
        parsed.site_url.map(|u| u.replace(&base, "BASE"))
    }

    #[tokio::test]
    async fn a_relative_site_link_resolves_against_the_final_feed_url() {
        let body = r#"<rss version="2.0"><channel><title>T</title><link>home</link></channel></rss>"#;
        assert_eq!(site_url_after_redirect(body).await.as_deref(), Some("BASE/new/home"));
    }

    #[tokio::test]
    async fn a_relative_xml_base_is_not_used_for_the_site_link() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom" xml:base="sub/"><title>T</title><id>x</id><link href="home"/></feed>"#;
        assert_eq!(site_url_after_redirect(body).await.as_deref(), Some("BASE/new/home"));
    }

    #[tokio::test]
    async fn a_feed_with_no_usable_link_has_no_site_url() {
        let body = r#"<rss version="2.0"><channel><title>T</title></channel></rss>"#;
        assert_eq!(site_url_after_redirect(body).await, None);
    }

    #[tokio::test]
    async fn relative_feed_images_resolve_against_the_final_feed_url_with_no_user_info() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>T</title><id>x</id>
<icon>img/icon.png</icon><logo>https://cdn.example/logo.png</logo></feed>"#;
        let base = serve_all(vec![redirect("/new/feed.xml"), ok(body)]);
        let with_user = base.replace("http://", "http://u:p@");
        let result = local_fetcher().fetch(&format!("{with_user}/old"), None, None).await.unwrap();
        let FetchResult::Feed { parsed, .. } = result else { panic!("a feed") };
        assert_eq!(parsed.image_urls, [format!("{base}/new/img/icon.png"), "https://cdn.example/logo.png".into()]);
    }

    #[tokio::test]
    async fn feed_images_that_are_not_http_are_dropped() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>T</title><id>x</id>
<icon>mailto:a@b.example</icon><logo>data:image/png;base64,AAAA</logo></feed>"#;
        let base = serve_all(vec![ok(body)]);
        let result = local_fetcher().fetch(&format!("{base}/feed"), None, None).await.unwrap();
        let FetchResult::Feed { parsed, .. } = result else { panic!("a feed") };
        assert!(parsed.image_urls.is_empty());
    }
}

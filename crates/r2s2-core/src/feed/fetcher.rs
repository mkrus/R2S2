use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, StatusCode};

use crate::feed::parser::parse_feed;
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

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new().expect("failed to build HTTP client")
    }
}

#[async_trait]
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

        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(FetchResult::NotModified);
        }

        if !response.status().is_success() {
            anyhow::bail!("fetch {url}: HTTP {}", response.status());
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
        let parsed = parse_feed(&bytes, 0)?;

        Ok(FetchResult::Feed {
            parsed,
            etag: new_etag,
            last_modified: new_last_modified,
        })
    }
}

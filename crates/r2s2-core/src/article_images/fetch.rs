//! One image request.

use std::future::Future;
use std::time::Duration;

use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};
use url::Url;

use super::{ImageError, download_address};
use crate::feed::icon::follows;

/// Downloads the bytes of an article image.
pub trait ImageFetcher: Send + Sync + 'static {
    fn fetch_image(&self, url: Url) -> impl Future<Output = Result<Vec<u8>, ImageError>> + Send;
}

#[derive(Debug, Clone)]
struct Limits {
    response_bytes: usize,
    timeout: Duration,
    redirects: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            response_bytes: 10 * 1024 * 1024,
            timeout: Duration::from_secs(30),
            redirects: 5,
        }
    }
}

/// The client builder of the image fetcher.
///
/// It sends no `Referer`, keeps no cookies,
/// and follows at most `limits.redirects` redirects, only to `http` and `https` URLs.
fn image_client_builder(limits: &Limits) -> ClientBuilder {
    let max_redirects = limits.redirects;
    let policy = Policy::custom(move |attempt| {
        if follows(attempt.url().scheme(), attempt.previous().len(), max_redirects) {
            attempt.follow()
        } else {
            attempt.error("redirect refused")
        }
    });
    Client::builder()
        .user_agent(concat!("r2s2/", env!("CARGO_PKG_VERSION")))
        .referer(false)
        .redirect(policy)
}

/// HTTP implementation of [`ImageFetcher`].
pub struct HttpImageFetcher {
    client: Client,
    limits: Limits,
}

impl HttpImageFetcher {
    pub fn new() -> anyhow::Result<Self> {
        let limits = Limits::default();
        let client = image_client_builder(&limits).build()?;
        Ok(Self { client, limits })
    }

    #[cfg(test)]
    fn with_client(client: Client, limits: Limits) -> Self {
        Self { client, limits }
    }
}

impl ImageFetcher for HttpImageFetcher {
    /// One request, with a time limit for the request and the body together.
    async fn fetch_image(&self, url: Url) -> Result<Vec<u8>, ImageError> {
        let request = async {
            let mut response = self
                .client
                .get(download_address(&url))
                .send()
                .await
                .map_err(|_| ImageError::Fetch)?;
            if !response.status().is_success() {
                return Err(ImageError::Status(response.status().as_u16()));
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ImageError::Fetch)? {
                if body.len() + chunk.len() > self.limits.response_bytes {
                    return Err(ImageError::TooLarge);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(body)
        };
        tokio::time::timeout(self.limits.timeout, request)
            .await
            .map_err(|_| ImageError::Timeout)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::icon::tests::{Reply, TestServer};

    fn fetcher(limits: Limits) -> HttpImageFetcher {
        let client = image_client_builder(&limits).no_proxy().build().unwrap();
        HttpImageFetcher::with_client(client, limits)
    }

    fn short_limits() -> Limits {
        Limits { timeout: Duration::from_secs(5), ..Limits::default() }
    }

    async fn get(address: &str) -> Result<Vec<u8>, ImageError> {
        fetcher(short_limits()).fetch_image(Url::parse(address).unwrap()).await
    }

    /// The address of `server` with a user name and a password.
    fn with_user_info(server: &TestServer, path: &str) -> String {
        server.url(path).replace("http://", "http://name:secret@")
    }

    #[test]
    fn the_default_limits_are_10_mib_30_seconds_and_5_redirects() {
        let limits = Limits::default();
        assert_eq!(limits.response_bytes, 10_485_760);
        assert_eq!(limits.timeout, Duration::from_secs(30));
        assert_eq!(limits.redirects, 5);
    }

    /// A server whose `/0` answers after `redirects` redirects.
    fn chain(redirects: usize) -> TestServer {
        let paths: Vec<String> = (0..=redirects).map(|i| format!("/{i}")).collect();
        let routes = paths
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let reply = match paths.get(i + 1) {
                    Some(next) => Reply::redirect(next),
                    None => Reply::ok(b"end".to_vec()),
                };
                (path.as_str(), reply)
            })
            .collect();
        TestServer::start(routes)
    }

    #[tokio::test]
    async fn five_redirects_pass_and_six_fail() {
        let server = chain(5);
        assert_eq!(get(&server.url("/0")).await, Ok(b"end".to_vec()));
        let server = chain(6);
        assert_eq!(get(&server.url("/0")).await, Err(ImageError::Fetch));
        assert_eq!(server.seen().len(), 6, "the last target gets no request");
    }

    #[tokio::test]
    async fn a_file_or_ftp_address_is_not_fetched() {
        for target in ["file:///etc/passwd", "ftp://127.0.0.1/x.png"] {
            let server = TestServer::start(vec![("/a", Reply::redirect(target))]);
            // The redirect is refused, or comes back as the answer.
            let got = get(&server.url("/a")).await;
            assert!(matches!(got, Err(ImageError::Fetch | ImageError::Status(302))), "{target}: {got:?}");
            assert_eq!(server.seen(), ["/a"]);
            assert_eq!(get(target).await, Err(ImageError::Fetch), "{target}");
        }
    }

    #[tokio::test]
    async fn a_request_carries_no_cookie_no_referer_and_no_authorization() {
        let other = TestServer::start(vec![("/end", Reply::ok(b"end".to_vec()))]);
        let target = with_user_info(&other, "/end");
        let server = TestServer::start(vec![
            ("/a?q=1", Reply::redirect("/b").with_header("set-cookie", "id=1; Path=/")),
            ("/b", Reply::redirect(&target).with_header("set-cookie", "id=2; Path=/")),
        ]);

        let got = get(&format!("{}?q=1#part", with_user_info(&server, "/a"))).await;

        assert_eq!(got, Ok(b"end".to_vec()));
        let heads = [server.heads(), other.heads()].concat();
        assert_eq!(heads.len(), 3);
        assert!(heads[0].starts_with("GET /a?q=1 "), "{}", heads[0]);
        for head in heads {
            let head = head.to_lowercase();
            assert!(head.contains("user-agent: r2s2/"), "{head}");
            for name in ["cookie:", "referer:", "authorization:"] {
                assert!(!head.contains(name), "{name} in {head}");
            }
        }
    }

    #[tokio::test]
    async fn ten_mib_pass_and_one_byte_more_fails() {
        for (size, expected) in [(10_485_760, Ok(10_485_760)), (10_485_761, Err(ImageError::TooLarge))] {
            let server = TestServer::start(vec![("/a", Reply::ok(vec![7; size]))]);
            assert_eq!(get(&server.url("/a")).await.map(|body| body.len()), expected);
        }
    }

    #[tokio::test]
    async fn a_body_that_stalls_fails_at_the_timeout() {
        let server = TestServer::start(vec![("/a", Reply::stall(b"part".to_vec()))]);
        let limits = Limits { timeout: Duration::from_millis(300), ..Limits::default() };
        let got = fetcher(limits).fetch_image(Url::parse(&server.url("/a")).unwrap()).await;
        assert_eq!(got, Err(ImageError::Timeout));
    }

    #[tokio::test]
    async fn an_error_status_and_a_refused_connection_fail() {
        let server = TestServer::start(vec![("/500", Reply::status("500 Internal Server Error"))]);
        assert_eq!(get(&server.url("/404")).await, Err(ImageError::Status(404)));
        assert_eq!(get(&server.url("/500")).await, Err(ImageError::Status(500)));
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(get(&format!("http://127.0.0.1:{port}/a")).await, Err(ImageError::Fetch));
    }
}

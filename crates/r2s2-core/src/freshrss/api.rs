//! The client of the Google Reader API of FreshRSS.
//!
//! No log line holds a password, a token or the user info of an address.

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, Response, StatusCode};
use url::Url;

/// The path of the API below the web address of the server.
const API_PATH: &str = "/api/greader.php";

/// The number of redirects that one request follows.
const MAX_REDIRECTS: usize = 5;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Why a request to the server failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreshRssError {
    SignInRefused,
    Unreachable,
    /// The system does not trust the server certificate.
    Certificate,
    /// The answer is not from FreshRSS, a refused redirect included.
    NotFreshRss,
    /// The server answered with this HTTP status.
    ServerStatus(u16),
}

impl std::fmt::Display for FreshRssError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignInRefused => f.write_str("sign-in refused"),
            Self::Unreachable => f.write_str("server unreachable"),
            Self::Certificate => f.write_str("certificate not trusted"),
            Self::NotFreshRss => f.write_str("not a FreshRSS answer"),
            Self::ServerStatus(code) => write!(f, "HTTP status {code}"),
        }
    }
}

impl std::error::Error for FreshRssError {}

/// The name of an HTTP status, such as "Internal Server Error", when it has one.
pub fn status_name(code: u16) -> Option<&'static str> {
    StatusCode::from_u16(code).ok()?.canonical_reason()
}

/// The web address of a server, from what the user typed.
/// An address with no scheme gets `https://`, a path stays, and a final slash, a query and a fragment go.
/// `None` when it is not an `http` or `https` address with a host, or holds a user name or a password.
pub fn web_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let mut url = if typed.contains("://") {
        Url::parse(typed).ok()?
    } else {
        // A mistyped scheme, such as `http:/host`, must not send the password to a host named `http`.
        let lower = typed.to_ascii_lowercase();
        if lower.starts_with("http:") || lower.starts_with("https:") {
            return None;
        }
        Url::parse(&format!("https://{typed}")).ok()?
    };
    let web = matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|host| !host.is_empty());
    if !web || has_user_info(&url) {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url.as_str().trim_end_matches('/').to_string())
}

fn has_user_info(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some()
}

/// Whether a redirect from `from` may go to `to`:
/// the same host, on any port, and never from `https` to `http`.
fn may_follow(from: &Url, to: &Url) -> bool {
    let scheme = match to.scheme() {
        "https" => true,
        "http" => from.scheme() == "http",
        _ => false,
    };
    scheme && from.host_str() == to.host_str() && !has_user_info(to)
}

/// The requests to a FreshRSS server.
pub trait FreshRssApi: Send + Sync + 'static {
    /// Sign in to the server at `server_url`, a [`web_address`], and return the token.
    fn sign_in(
        &self,
        server_url: &str,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Result<String, FreshRssError>> + Send;
}

/// The HTTP implementation of [`FreshRssApi`].
/// It refuses a certificate that the system does not trust.
pub struct HttpFreshRssApi {
    client: Client,
}

impl HttpFreshRssApi {
    pub fn new() -> anyhow::Result<Self> {
        Self::build(Client::builder().timeout(TIMEOUT))
    }

    fn build(builder: ClientBuilder) -> anyhow::Result<Self> {
        let client = builder
            .user_agent(concat!("r2s2/", env!("CARGO_PKG_VERSION")))
            // `post` follows them, because `reqwest` turns a redirected `POST` into a `GET`.
            .redirect(Policy::none())
            .build()?;
        Ok(Self { client })
    }

    /// Post a form, and follow the redirects that `may_follow` allows with the same body and header.
    async fn post(&self, mut url: Url, form: &str, authorization: Option<&str>) -> Result<Response, FreshRssError> {
        for _ in 0..=MAX_REDIRECTS {
            log::debug!("freshrss: POST {url}");
            let mut request = self
                .client
                .post(url.clone())
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(form.to_string());
            if let Some(authorization) = authorization {
                request = request.header(AUTHORIZATION, authorization);
            }
            let response = request.send().await.map_err(|e| transport_error(&e))?;
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok(response);
            }
            url = response
                .headers()
                .get(LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .filter(|next| may_follow(&url, next))
                .ok_or(FreshRssError::NotFreshRss)?;
        }
        Err(FreshRssError::NotFreshRss)
    }

    async fn client_login(&self, server_url: &str, username: &str, password: &str) -> Result<String, FreshRssError> {
        let url = Url::parse(&format!("{server_url}{API_PATH}/accounts/ClientLogin"))
            .map_err(|_| FreshRssError::Unreachable)?;
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("Email", username)
            .append_pair("Passwd", password)
            .finish();
        let response = self.post(url, &form, None).await?;
        match response.status().as_u16() {
            200 => {}
            401 => return Err(FreshRssError::SignInRefused),
            404 | 201..=399 => return Err(FreshRssError::NotFreshRss),
            code => return Err(FreshRssError::ServerStatus(code)),
        }
        let body = response.text().await.map_err(|e| transport_error(&e))?;
        body.lines()
            .find_map(|line| line.strip_prefix("Auth="))
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(String::from)
            .ok_or(FreshRssError::NotFreshRss)
    }
}

impl FreshRssApi for HttpFreshRssApi {
    async fn sign_in(&self, server_url: &str, username: &str, password: &str) -> Result<String, FreshRssError> {
        let result = self.client_login(server_url, username, password).await;
        if let Err(e) = &result {
            log::warn!("freshrss: sign-in failed: {e}");
        }
        result
    }
}

fn transport_error(error: &reqwest::Error) -> FreshRssError {
    if is_certificate_error(error) { FreshRssError::Certificate } else { FreshRssError::Unreachable }
}

fn is_certificate_error(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut next = Some(error);
    while let Some(error) = next {
        if matches!(error.downcast_ref::<rustls::Error>(), Some(rustls::Error::InvalidCertificate(_))) {
            return true;
        }
        // An `io::Error` does not give the error that it wraps as its source.
        next = match error.downcast_ref::<std::io::Error>().and_then(|io| io.get_ref()) {
            Some(inner) => Some(inner),
            None => error.source(),
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

    use super::*;

    fn builder() -> ClientBuilder {
        Client::builder().no_proxy().timeout(Duration::from_secs(5))
    }

    fn api() -> HttpFreshRssApi {
        HttpFreshRssApi::build(builder()).unwrap()
    }

    /// The head lines and the body of a request.
    type Request = (Vec<String>, String);

    /// The requests that a test server got.
    #[derive(Clone, Default)]
    struct Requests(Arc<Mutex<Vec<Request>>>);

    impl Requests {
        fn all(&self) -> Vec<Request> {
            self.0.lock().unwrap().clone()
        }

        fn header(&self, request: usize, name: &str) -> Option<String> {
            self.all()[request].0.iter().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case(name).then(|| value.trim().to_string())
            })
        }
    }

    /// Reads one request, records it, and writes the answer.
    fn serve_one(stream: &mut (impl Read + Write), requests: &Requests, answer: &str) -> Option<()> {
        let mut reader = BufReader::new(&mut *stream);
        let mut head = Vec::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? <= 2 {
                break;
            }
            let line = line.trim_end().to_string();
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().ok()?;
            }
            head.push(line);
        }
        if head.is_empty() {
            return None;
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        requests.0.lock().unwrap().push((head, String::from_utf8(body).ok()?));
        stream.write_all(answer.as_bytes()).ok()?;
        stream.flush().ok()
    }

    fn answer(status: &str, headers: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n{body}", body.len())
    }

    fn signed_in() -> String {
        answer("200 OK", "", "SID=a/1\nLSID=null\nAuth=a/token123\n")
    }

    fn redirect(status: &str, location: &str) -> String {
        answer(status, &format!("location: {location}\r\n"), "")
    }

    fn listen() -> (TcpListener, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        (listener, port)
    }

    /// Gives this answer to each request on the listener.
    fn serve_on(listener: TcpListener, answer: String) -> Requests {
        let requests = Requests::default();
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                serve_one(&mut stream, &seen, &answer);
            }
        });
        requests
    }

    /// A plain server on a free local port, with its web address.
    fn serve(answer: String) -> (String, Requests) {
        let (listener, port) = listen();
        (format!("http://127.0.0.1:{port}"), serve_on(listener, answer))
    }

    /// A TLS server with a certificate that no system trusts, and that certificate.
    fn serve_tls(answer: String) -> (String, Requests, reqwest::Certificate) {
        let key = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
        let certificate = reqwest::Certificate::from_der(key.cert.der()).unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![key.cert.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.signing_key.serialize_der())),
            )
            .unwrap();
        let config = Arc::new(config);
        let (listener, port) = listen();
        let requests = Requests::default();
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let connection = rustls::ServerConnection::new(config.clone()).unwrap();
                let mut tls = rustls::StreamOwned::new(connection, stream);
                if serve_one(&mut tls, &seen, &answer).is_some() {
                    tls.conn.send_close_notify();
                    let _ = tls.flush();
                }
            }
        });
        (format!("https://127.0.0.1:{port}"), requests, certificate)
    }

    async fn sign_in(api: &HttpFreshRssApi, server: &str) -> Result<String, FreshRssError> {
        api.sign_in(server, "user", "password").await
    }

    #[test]
    fn the_web_address_gets_a_scheme_and_keeps_its_path() {
        for (typed, address) in [
            ("rss.example.com", "https://rss.example.com"),
            ("  https://rss.example.com/  ", "https://rss.example.com"),
            ("rss.example.com/reader/", "https://rss.example.com/reader"),
            ("rss.example.com:8443", "https://rss.example.com:8443"),
            ("http://nas.local:8080", "http://nas.local:8080"),
            ("HTTPS://RSS.example.com/A?x=1#y", "https://rss.example.com/A"),
        ] {
            assert_eq!(web_address(typed).as_deref(), Some(address), "{typed:?}");
        }
    }

    #[test]
    fn an_address_that_is_not_a_web_address_is_refused() {
        for typed in [
            "",
            "   ",
            "https://",
            "ftp://rss.example.com",
            "file:///etc/hosts",
            "http:/nas.local",
            "HTTPS:nas.local",
            "rss example.com",
            "https://user@rss.example.com",
            "https://user:secret@rss.example.com",
            "user:secret@rss.example.com",
        ] {
            assert_eq!(web_address(typed), None, "{typed:?}");
        }
    }

    #[test]
    fn a_redirect_may_change_the_port_and_add_tls_only() {
        let follows = |from: &str, to: &str| may_follow(&Url::parse(from).unwrap(), &Url::parse(to).unwrap());
        assert!(follows("http://a.example/x", "http://a.example:8080/y"));
        assert!(follows("https://a.example/x", "https://a.example:8443/y"));
        assert!(follows("http://a.example/x", "https://a.example/y"));
        assert!(!follows("https://a.example/x", "http://a.example/y"));
        assert!(!follows("https://a.example/x", "https://b.example/x"));
        assert!(!follows("https://a.example/x", "https://www.a.example/x"));
        assert!(!follows("http://a.example/x", "ftp://a.example/x"));
        assert!(!follows("https://a.example/x", "https://u:p@a.example/x"));
    }

    #[tokio::test]
    async fn a_sign_in_posts_the_form_and_returns_the_token() {
        let (server, requests) = serve(signed_in());

        let token = api().sign_in(&format!("{server}/reader"), "a user", "p&w=1").await;

        assert_eq!(token.as_deref(), Ok("a/token123"));
        let (head, body) = &requests.all()[0];
        assert_eq!(head[0], "POST /reader/api/greader.php/accounts/ClientLogin HTTP/1.1");
        assert_eq!(body, "Email=a+user&Passwd=p%26w%3D1");
        assert_eq!(requests.header(0, "content-type").as_deref(), Some("application/x-www-form-urlencoded"));
        assert!(requests.header(0, "user-agent").unwrap().starts_with("r2s2/"));
        assert_eq!(requests.header(0, "cookie"), None);
    }

    #[tokio::test]
    async fn each_answer_has_its_cause() {
        for (reply, cause) in [
            (answer("401 Unauthorized", "", "Unauthorized!"), FreshRssError::SignInRefused),
            (answer("404 Not Found", "", "<h1>Not Found</h1>"), FreshRssError::NotFreshRss),
            (answer("200 OK", "", "<!DOCTYPE html><html></html>"), FreshRssError::NotFreshRss),
            (answer("200 OK", "", "Auth=\n"), FreshRssError::NotFreshRss),
            (answer("204 No Content", "", ""), FreshRssError::NotFreshRss),
            (answer("500 Internal Server Error", "", ""), FreshRssError::ServerStatus(500)),
            (answer("503 Service Unavailable", "", "Service Unavailable!"), FreshRssError::ServerStatus(503)),
        ] {
            let (server, _) = serve(reply.clone());
            assert_eq!(sign_in(&api(), &server).await, Err(cause), "{reply}");
        }
    }

    #[tokio::test]
    async fn a_refused_connection_is_unreachable() {
        let (listener, port) = listen();
        drop(listener);
        let result = sign_in(&api(), &format!("http://127.0.0.1:{port}")).await;
        assert_eq!(result, Err(FreshRssError::Unreachable));
    }

    #[tokio::test]
    async fn a_server_that_does_not_answer_is_unreachable() {
        // The system accepts the connection, and nothing reads it.
        let (_listener, port) = listen();
        let api = HttpFreshRssApi::build(builder().timeout(Duration::from_millis(300))).unwrap();
        let result = sign_in(&api, &format!("http://127.0.0.1:{port}")).await;
        assert_eq!(result, Err(FreshRssError::Unreachable));
    }

    #[tokio::test]
    async fn a_certificate_that_the_system_does_not_trust_fails_and_gets_no_request() {
        let (server, requests, _) = serve_tls(signed_in());
        assert_eq!(sign_in(&api(), &server).await, Err(FreshRssError::Certificate));
        assert!(requests.all().is_empty());
    }

    #[tokio::test]
    async fn a_redirect_to_another_port_keeps_the_method_the_body_and_the_header() {
        for status in ["301 Moved", "302 Found", "303 See Other", "307 Temporary", "308 Permanent"] {
            let (target, arrived) = serve(signed_in());
            let (server, _) = serve(redirect(status, &format!("{target}/moved")));

            let response = api()
                .post(Url::parse(&server).unwrap(), "a=1", Some("GoogleLogin auth=t"))
                .await
                .unwrap_or_else(|e| panic!("{status}: {e}"));

            assert_eq!(response.status().as_u16(), 200);
            assert_eq!(arrived.all()[0].0[0], "POST /moved HTTP/1.1", "{status}");
            assert_eq!(arrived.all()[0].1, "a=1", "{status}");
            assert_eq!(arrived.header(0, "authorization").as_deref(), Some("GoogleLogin auth=t"), "{status}");
        }
    }

    #[tokio::test]
    async fn a_redirect_from_http_to_https_is_followed() {
        let (target, arrived, certificate) = serve_tls(signed_in());
        let (server, _) = serve(redirect("301 Moved", &format!("{target}/moved")));
        let api = HttpFreshRssApi::build(builder().tls_certs_only([certificate])).unwrap();

        assert_eq!(sign_in(&api, &server).await.as_deref(), Ok("a/token123"));
        assert_eq!(arrived.all()[0].1, "Email=user&Passwd=password");
    }

    #[tokio::test]
    async fn a_redirect_from_https_to_http_sends_nothing() {
        let (target, arrived) = serve(signed_in());
        let (server, first, certificate) = serve_tls(redirect("307 Temporary", &target));
        let api = HttpFreshRssApi::build(builder().tls_certs_only([certificate])).unwrap();

        assert_eq!(sign_in(&api, &server).await, Err(FreshRssError::NotFreshRss));
        assert_eq!(first.all().len(), 1);
        assert!(arrived.all().is_empty(), "{:?}", arrived.all());
    }

    #[tokio::test]
    async fn a_redirect_to_another_host_sends_nothing() {
        // `localhost` reaches the same server, under another host name.
        let (listener, port) = listen();
        let arrived = serve_on(listener, signed_in());
        let (server, _) = serve(redirect("307 Temporary", &format!("http://localhost:{port}/")));

        assert_eq!(sign_in(&api(), &server).await, Err(FreshRssError::NotFreshRss));
        assert!(arrived.all().is_empty(), "{:?}", arrived.all());
    }

    #[tokio::test]
    async fn a_redirect_with_no_location_is_not_freshrss() {
        let (server, _) = serve(answer("302 Found", "", ""));
        assert_eq!(sign_in(&api(), &server).await, Err(FreshRssError::NotFreshRss));
    }

    #[tokio::test]
    async fn a_request_follows_at_most_5_redirects() {
        let (server, requests) = serve(redirect("307 Temporary", "/again"));
        assert_eq!(sign_in(&api(), &server).await, Err(FreshRssError::NotFreshRss));
        assert_eq!(requests.all().len(), 6);
    }

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    struct Recorder;

    impl log::Log for Recorder {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            LOG.with(|lines| lines.borrow_mut().push(record.args().to_string()));
        }

        fn flush(&self) {}
    }

    #[tokio::test]
    async fn no_log_line_holds_the_password_or_the_token() {
        log::set_logger(&Recorder).expect("no other logger in the core tests");
        log::set_max_level(log::LevelFilter::Trace);
        let password = "pass-9f3a";

        let (ok, _) = serve(signed_in());
        let (moved, _) = serve(redirect("307 Temporary", &format!("{ok}/moved")));
        let (refused, _) = serve(answer("401 Unauthorized", "", "Unauthorized!"));
        for server in [ok, moved, refused] {
            let _ = api().sign_in(&server, "user", password).await;
        }

        let lines = LOG.with(|lines| lines.borrow().clone());
        assert!(lines.iter().any(|line| line.contains("ClientLogin")), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("sign-in refused")), "{lines:?}");
        for secret in [password, "a/token123"] {
            assert!(!lines.iter().any(|line| line.contains(secret)), "{lines:?}");
        }
    }
}

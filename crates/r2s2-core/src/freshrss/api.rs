//! The client of the Google Reader API of FreshRSS.
//!
//! No log line holds a password, a token or the user info of an address.

use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use url::Url;

use crate::model::FreshRssAccount;

/// The path of the API below the web address of the server.
const API_PATH: &str = "/api/greader.php";

/// The number of redirects that one request follows.
const MAX_REDIRECTS: usize = 5;

const TIMEOUT: Duration = Duration::from_secs(30);

/// The most ids that one page of an id list holds.
const IDS_PER_PAGE: &str = "1000";

/// The most items that one request for contents asks for.
const ITEMS_PER_REQUEST: usize = 250;

const READ_STATE: &str = "user/-/state/com.google/read";
const STARRED_STATE: &str = "user/-/state/com.google/starred";
const READING_LIST: &str = "user/-/state/com.google/reading-list";

/// A feed of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerFeed {
    /// Such as `feed/12`.
    pub remote_id: String,
    pub url: String,
    /// As the server sends it.
    pub title: String,
    /// Can be empty.
    pub site_url: String,
    pub category: Option<String>,
    /// The server leaves its articles out of the lists of all feeds, except the starred one.
    pub own_stream: bool,
}

/// An article of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerItem {
    pub remote_id: i64,
    pub feed_remote_id: String,
    /// As the server sends it.
    pub title: String,
    /// Can be empty.
    pub link: String,
    /// In seconds since the Unix epoch.
    pub published: Option<i64>,
    /// HTML.
    pub content: String,
}

/// A list of article ids of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdList {
    Unread,
    Starred,
    /// The read articles since this time, in seconds since the Unix epoch.
    ReadSince(i64),
    /// Every article of one feed, of any age.
    All,
}

/// A change of the state of articles on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Read(bool),
    Starred(bool),
}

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
    /// The server lists no feed, and the app has feeds of it.
    EmptyFeedList,
}

impl std::fmt::Display for FreshRssError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignInRefused => f.write_str("sign-in refused"),
            Self::Unreachable => f.write_str("server unreachable"),
            Self::Certificate => f.write_str("certificate not trusted"),
            Self::NotFreshRss => f.write_str("not a FreshRSS answer"),
            Self::ServerStatus(code) => write!(f, "HTTP status {code}"),
            Self::EmptyFeedList => f.write_str("empty feed list"),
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

    /// The token that [`edit_tag`](Self::edit_tag) needs.
    fn edit_token(&self, account: &FreshRssAccount) -> impl Future<Output = Result<String, FreshRssError>> + Send;

    /// Every feed of the server.
    fn feeds(&self, account: &FreshRssAccount) -> impl Future<Output = Result<Vec<ServerFeed>, FreshRssError>> + Send;

    /// Every id of a list, over all feeds or over the feed with the server id `feed`.
    fn item_ids(
        &self,
        account: &FreshRssAccount,
        list: IdList,
        feed: Option<&str>,
    ) -> impl Future<Output = Result<Vec<i64>, FreshRssError>> + Send;

    /// The articles with these ids.
    /// The server leaves out an id that it does not have.
    fn items(
        &self,
        account: &FreshRssAccount,
        ids: &[i64],
    ) -> impl Future<Output = Result<Vec<ServerItem>, FreshRssError>> + Send;

    /// Change the state of these articles.
    fn edit_tag(
        &self,
        account: &FreshRssAccount,
        token: &str,
        ids: &[i64],
        mark: Mark,
    ) -> impl Future<Output = Result<(), FreshRssError>> + Send;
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
            // `send` follows them, because `reqwest` turns a redirected `POST` into a `GET`.
            .redirect(Policy::none())
            .build()?;
        Ok(Self { client })
    }

    /// Post a form, or get with no form.
    /// It follows the redirects that `may_follow` allows with the same method, body and header.
    async fn send(&self, mut url: Url, form: Option<&str>, authorization: Option<&str>) -> Result<Response, FreshRssError> {
        for _ in 0..=MAX_REDIRECTS {
            let mut request = match form {
                Some(form) => self
                    .client
                    .post(url.clone())
                    .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(form.to_string()),
                None => self.client.get(url.clone()),
            };
            log::debug!("freshrss: {} {url}", if form.is_some() { "POST" } else { "GET" });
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

    /// The body of a 200 to a request with the token of the account.
    async fn call(
        &self,
        account: &FreshRssAccount,
        path: &str,
        query: &[(&str, &str)],
        form: Option<&str>,
    ) -> Result<String, FreshRssError> {
        let mut url = api_url(&account.server_url, path)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let authorization = format!("GoogleLogin auth={}", account.auth_token);
        let result = match self.send(url, form, Some(&authorization)).await {
            Ok(response) => body_of(response).await,
            Err(e) => Err(e),
        };
        result.inspect_err(|e| log::warn!("freshrss: {path} failed: {e}"))
    }

    async fn client_login(&self, server_url: &str, username: &str, password: &str) -> Result<String, FreshRssError> {
        let url = api_url(server_url, "accounts/ClientLogin")?;
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("Email", username)
            .append_pair("Passwd", password)
            .finish();
        let body = body_of(self.send(url, Some(&form), None).await?).await?;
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

    async fn edit_token(&self, account: &FreshRssAccount) -> Result<String, FreshRssError> {
        let body = self.call(account, "reader/api/0/token", &[], None).await?;
        let token = body.trim_end_matches(['\r', '\n']);
        let one_line = !token.is_empty() && !token.contains(['<', '\n']);
        one_line.then(|| token.to_string()).ok_or(FreshRssError::NotFreshRss)
    }

    async fn feeds(&self, account: &FreshRssAccount) -> Result<Vec<ServerFeed>, FreshRssError> {
        let body = self.call(account, "reader/api/0/subscription/list", &[("output", "json")], None).await?;
        let list: SubscriptionList = json(&body)?;
        list.subscriptions
            .into_iter()
            .map(|feed| {
                if feed.id.is_empty() || feed.url.is_empty() {
                    return Err(FreshRssError::NotFreshRss);
                }
                Ok(ServerFeed {
                    remote_id: feed.id,
                    url: feed.url,
                    title: feed.title,
                    site_url: feed.html_url,
                    category: feed.categories.into_iter().next().map(|category| category.label),
                    // "Show in its feed".
                    own_stream: feed.priority == "feed",
                })
            })
            .collect()
    }

    async fn item_ids(
        &self,
        account: &FreshRssAccount,
        list: IdList,
        feed: Option<&str>,
    ) -> Result<Vec<i64>, FreshRssError> {
        let since;
        let stream: &[(&str, &str)] = match list {
            IdList::Unread => &[("s", feed.unwrap_or(READING_LIST)), ("xt", READ_STATE)],
            IdList::Starred => &[("s", STARRED_STATE)],
            IdList::All => &[("s", feed.unwrap_or(READING_LIST))],
            IdList::ReadSince(time) => {
                since = time.to_string();
                match feed {
                    Some(feed) => &[("s", feed), ("it", READ_STATE), ("ot", &since)],
                    None => &[("s", READ_STATE), ("ot", &since)],
                }
            }
        };
        let mut ids = Vec::new();
        let mut continuation: Option<String> = None;
        loop {
            let mut query = stream.to_vec();
            query.push(("n", IDS_PER_PAGE));
            if let Some(continuation) = &continuation {
                query.push(("c", continuation));
            }
            let body = self.call(account, "reader/api/0/stream/items/ids", &query, None).await?;
            let page: IdPage = json(&body)?;
            for item in page.item_refs {
                ids.push(item.id.parse().map_err(|_| FreshRssError::NotFreshRss)?);
            }
            match page.continuation {
                None => return Ok(ids),
                // A page that does not move on would repeat for ever.
                next if next == continuation => return Err(FreshRssError::NotFreshRss),
                next => continuation = next,
            }
        }
    }

    async fn items(&self, account: &FreshRssAccount, ids: &[i64]) -> Result<Vec<ServerItem>, FreshRssError> {
        let mut items = Vec::new();
        for batch in ids.chunks(ITEMS_PER_REQUEST) {
            let form = id_form(batch).finish();
            let body = self.call(account, "reader/api/0/stream/items/contents", &[], Some(&form)).await?;
            let page: ItemPage = json(&body)?;
            for item in page.items {
                items.push(ServerItem {
                    remote_id: decimal_id(&item.id).ok_or(FreshRssError::NotFreshRss)?,
                    feed_remote_id: item.origin.stream_id,
                    title: item.title,
                    link: item.canonical.into_iter().next().map(|link| link.href).unwrap_or_default(),
                    published: item.published,
                    content: item.summary.content,
                });
            }
        }
        Ok(items)
    }

    async fn edit_tag(
        &self,
        account: &FreshRssAccount,
        token: &str,
        ids: &[i64],
        mark: Mark,
    ) -> Result<(), FreshRssError> {
        let (state, on) = match mark {
            Mark::Read(on) => (READ_STATE, on),
            Mark::Starred(on) => (STARRED_STATE, on),
        };
        let form = id_form(ids).append_pair(if on { "a" } else { "r" }, state).append_pair("T", token).finish();
        let body = self.call(account, "reader/api/0/edit-tag", &[], Some(&form)).await?;
        (body.trim() == "OK").then_some(()).ok_or(FreshRssError::NotFreshRss)
    }
}

fn api_url(server_url: &str, path: &str) -> Result<Url, FreshRssError> {
    Url::parse(&format!("{server_url}{API_PATH}/{path}")).map_err(|_| FreshRssError::Unreachable)
}

/// The body of a 200, and the cause of any other status.
async fn body_of(response: Response) -> Result<String, FreshRssError> {
    match response.status().as_u16() {
        200 => response.text().await.map_err(|e| transport_error(&e)),
        401 => Err(FreshRssError::SignInRefused),
        404 | 201..=399 => Err(FreshRssError::NotFreshRss),
        code => Err(FreshRssError::ServerStatus(code)),
    }
}

fn json<T: DeserializeOwned>(body: &str) -> Result<T, FreshRssError> {
    serde_json::from_str(body).map_err(|_| FreshRssError::NotFreshRss)
}

/// A form with one `i` for each id.
fn id_form(ids: &[i64]) -> url::form_urlencoded::Serializer<'static, String> {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    for id in ids {
        form.append_pair("i", &id.to_string());
    }
    form
}

/// The id of an item, such as `tag:google.com,2005:reader/item/000663…`, as the id lists give it.
fn decimal_id(tag: &str) -> Option<i64> {
    let hex = tag.rsplit('/').next()?;
    i64::from_str_radix(hex, 16).ok()
}

#[derive(Deserialize)]
struct SubscriptionList {
    subscriptions: Vec<Subscription>,
}

#[derive(Deserialize)]
struct Subscription {
    id: String,
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default, rename = "htmlUrl")]
    html_url: String,
    #[serde(default)]
    categories: Vec<Category>,
    #[serde(default, rename = "frss:priority")]
    priority: String,
}

#[derive(Deserialize)]
struct Category {
    label: String,
}

#[derive(Deserialize)]
struct IdPage {
    #[serde(rename = "itemRefs")]
    item_refs: Vec<ItemRef>,
    continuation: Option<String>,
}

#[derive(Deserialize)]
struct ItemRef {
    id: String,
}

#[derive(Deserialize)]
struct ItemPage {
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    origin: Origin,
    #[serde(default)]
    title: String,
    #[serde(default)]
    canonical: Vec<Link>,
    published: Option<i64>,
    #[serde(default)]
    summary: Summary,
}

#[derive(Deserialize)]
struct Origin {
    #[serde(rename = "streamId")]
    stream_id: String,
}

#[derive(Deserialize)]
struct Link {
    #[serde(default)]
    href: String,
}

#[derive(Deserialize, Default)]
struct Summary {
    #[serde(default)]
    content: String,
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
        serve_request(stream, requests, |_, _| answer.to_string())
    }

    fn serve_request(
        stream: &mut (impl Read + Write),
        requests: &Requests,
        answer_for: impl Fn(&str, &str) -> String,
    ) -> Option<()> {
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
        let body = String::from_utf8(body).ok()?;
        let answer = answer_for(&head[0], &body);
        requests.0.lock().unwrap().push((head, body));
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
                .send(Url::parse(&server).unwrap(), Some("a=1"), Some("GoogleLogin auth=t"))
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

    /// A plain server that answers each request by its request line and body.
    fn serve_by(answer_for: impl Fn(&str, &str) -> String + Send + 'static) -> (String, Requests) {
        let (listener, port) = listen();
        let requests = Requests::default();
        let seen = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                serve_request(&mut stream, &seen, |line, body| answer_for(line, body));
            }
        });
        (format!("http://127.0.0.1:{port}"), requests)
    }

    fn account(server: &str) -> FreshRssAccount {
        FreshRssAccount { source_id: 2, server_url: server.into(), username: "user".into(), auth_token: "a/t1".into() }
    }

    const JSON: &str = "content-type: application/json; charset=UTF-8\r\n";
    const HTML: &str = "content-type: text/html; charset=UTF-8\r\n";

    fn json_answer(body: &str) -> String {
        answer("200 OK", JSON, body)
    }

    #[tokio::test]
    async fn the_edit_token_is_one_line_of_a_text_html_answer() {
        let (server, requests) = serve(answer("200 OK", HTML, "abc123ZZZ\n"));
        assert_eq!(api().edit_token(&account(&server)).await.as_deref(), Ok("abc123ZZZ"));
        assert_eq!(requests.all()[0].0[0], "GET /api/greader.php/reader/api/0/token HTTP/1.1");
        assert_eq!(requests.header(0, "authorization").as_deref(), Some("GoogleLogin auth=a/t1"));

        for body in ["<!DOCTYPE html>\n<html></html>\n", "<html></html>", "", "a\nb\n"] {
            let (server, _) = serve(answer("200 OK", HTML, body));
            assert_eq!(api().edit_token(&account(&server)).await, Err(FreshRssError::NotFreshRss), "{body:?}");
        }
    }

    #[tokio::test]
    async fn the_feed_list_keeps_its_links_and_category_names_as_sent() {
        let body = r#"{"subscriptions":[
            {"id":"feed/2","title":"R\uff06D","url":"https://a.example/f?x=1&y=2","htmlUrl":"",
             "categories":[{"id":"user/-/label/Q&A","label":"Q&A"}],"iconUrl":"x","frss:priority":"main"},
            {"id":"feed/5","title":"Five","url":"https://b.example/feed","htmlUrl":"https://b.example/","categories":[]}]}"#;
        let (server, requests) = serve(json_answer(body));

        let feeds = api().feeds(&account(&server)).await.unwrap();

        assert_eq!(
            feeds[0],
            ServerFeed {
                remote_id: "feed/2".into(),
                url: "https://a.example/f?x=1&y=2".into(),
                title: "R\u{ff06}D".into(),
                site_url: String::new(),
                category: Some("Q&A".into()),
                own_stream: false,
            }
        );
        assert_eq!((feeds[1].category.as_deref(), feeds[1].site_url.as_str()), (None, "https://b.example/"));
        assert_eq!(
            requests.all()[0].0[0],
            "GET /api/greader.php/reader/api/0/subscription/list?output=json HTTP/1.1"
        );
    }

    #[tokio::test]
    async fn a_half_parsed_or_cut_feed_list_fails_as_a_whole() {
        let good = r#"{"id":"feed/1","url":"https://a.example/feed"}"#;
        for body in [
            format!(r#"{{"subscriptions":[{good},{{"id":"feed/2"}}]}}"#),
            format!(r#"{{"subscriptions":[{good},{{"url":"https://b.example/"}}]}}"#),
            format!(r#"{{"subscriptions":[{good},{{"id":"feed/2","url":""}}]}}"#),
            format!(r#"{{"subscriptions":[{good}"#),
            "<!DOCTYPE html><html></html>".to_string(),
            "{}".to_string(),
        ] {
            let (server, _) = serve(json_answer(&body));
            assert_eq!(api().feeds(&account(&server)).await, Err(FreshRssError::NotFreshRss), "{body}");
        }
        let cut = format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 500\r\n\r\n{good}");
        let (server, _) = serve(cut);
        assert_eq!(api().feeds(&account(&server)).await, Err(FreshRssError::Unreachable));
    }

    #[tokio::test]
    async fn each_status_of_a_call_has_its_cause() {
        for (status, cause) in [
            ("401 Unauthorized", FreshRssError::SignInRefused),
            ("404 Not Found", FreshRssError::NotFreshRss),
            ("500 Internal Server Error", FreshRssError::ServerStatus(500)),
            ("503 Service Unavailable", FreshRssError::ServerStatus(503)),
        ] {
            let (server, _) = serve(answer(status, "", ""));
            assert_eq!(api().feeds(&account(&server)).await, Err(cause), "{status}");
        }
    }

    #[tokio::test]
    async fn an_id_list_is_read_page_by_page() {
        let (server, requests) = serve_by(|line, _| {
            json_answer(match line.contains("c=12") {
                false => r#"{"itemRefs":[{"id":"11"},{"id":"12"}],"continuation":"12"}"#,
                true => r#"{"itemRefs":[{"id":"13"}]}"#,
            })
        });

        let ids = api().item_ids(&account(&server), IdList::Unread, None).await;

        assert_eq!(ids, Ok(vec![11, 12, 13]));
        let path = "GET /api/greader.php/reader/api/0/stream/items/ids?s=user%2F-%2Fstate%2Fcom.google%2Freading-list\
                    &xt=user%2F-%2Fstate%2Fcom.google%2Fread&n=1000";
        assert_eq!(requests.all()[0].0[0], format!("{path} HTTP/1.1"));
        assert_eq!(requests.all()[1].0[0], format!("{path}&c=12 HTTP/1.1"));
    }

    #[tokio::test]
    async fn each_id_list_asks_for_its_stream() {
        let (server, requests) = serve(json_answer(r#"{"itemRefs":[]}"#));
        let account = account(&server);
        assert_eq!(api().item_ids(&account, IdList::Starred, None).await, Ok(vec![]));
        assert_eq!(api().item_ids(&account, IdList::ReadSince(1_700_000_000), None).await, Ok(vec![]));
        let lines: Vec<String> = requests.all().iter().map(|r| r.0[0].clone()).collect();
        assert!(lines[0].contains("?s=user%2F-%2Fstate%2Fcom.google%2Fstarred&n=1000 "), "{lines:?}");
        assert!(lines[1].contains("?s=user%2F-%2Fstate%2Fcom.google%2Fread&ot=1700000000&n=1000 "), "{lines:?}");
    }

    #[tokio::test]
    async fn the_lists_of_one_feed_ask_for_its_stream() {
        let (server, requests) = serve(json_answer(r#"{"itemRefs":[]}"#));
        let account = account(&server);
        assert_eq!(api().item_ids(&account, IdList::Unread, Some("feed/7")).await, Ok(vec![]));
        assert_eq!(api().item_ids(&account, IdList::ReadSince(1_700_000_000), Some("feed/7")).await, Ok(vec![]));
        let lines: Vec<String> = requests.all().iter().map(|r| r.0[0].clone()).collect();
        let xt = "?s=feed%2F7&xt=user%2F-%2Fstate%2Fcom.google%2Fread&n=1000 ";
        assert!(lines[0].contains(xt), "{lines:?}");
        let it = "?s=feed%2F7&it=user%2F-%2Fstate%2Fcom.google%2Fread&ot=1700000000&n=1000 ";
        assert!(lines[1].contains(it), "{lines:?}");
    }

    #[tokio::test]
    async fn the_list_of_all_ids_of_a_feed_has_no_filter_and_pages() {
        let (server, requests) = serve_by(|line, _| {
            json_answer(match line.contains("c=12") {
                false => r#"{"itemRefs":[{"id":"12"}],"continuation":"12"}"#,
                true => r#"{"itemRefs":[{"id":"13"}]}"#,
            })
        });

        let ids = api().item_ids(&account(&server), IdList::All, Some("feed/7")).await;

        assert_eq!(ids, Ok(vec![12, 13]));
        let path = "GET /api/greader.php/reader/api/0/stream/items/ids?s=feed%2F7&n=1000";
        assert_eq!(requests.all()[0].0[0], format!("{path} HTTP/1.1"));
        assert_eq!(requests.all()[1].0[0], format!("{path}&c=12 HTTP/1.1"));
    }

    #[tokio::test]
    async fn only_a_feed_that_shows_in_its_feed_has_its_own_stream() {
        let feeds: Vec<String> = ["important", "main", "category", "feed"]
            .iter()
            .enumerate()
            .map(|(n, priority)| {
                format!(r#"{{"id":"feed/{n}","url":"https://a.example/{n}","frss:priority":"{priority}"}}"#)
            })
            .collect();
        let (server, _) = serve(json_answer(&format!(r#"{{"subscriptions":[{}]}}"#, feeds.join(","))));

        let feeds = api().feeds(&account(&server)).await.unwrap();

        assert_eq!(feeds.iter().map(|f| f.own_stream).collect::<Vec<_>>(), [false, false, false, true]);
    }

    #[tokio::test]
    async fn a_redirected_get_keeps_the_method_the_query_and_the_header() {
        let (target, arrived) = serve(json_answer("{}"));
        let (server, _) = serve(redirect("301 Moved", &format!("{target}/moved?output=json")));

        let url = Url::parse(&format!("{server}/list?output=json")).unwrap();
        let response = api().send(url, None, Some("GoogleLogin auth=t")).await.unwrap();

        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(arrived.all()[0].0[0], "GET /moved?output=json HTTP/1.1");
        assert_eq!(arrived.header(0, "authorization").as_deref(), Some("GoogleLogin auth=t"));
    }

    #[tokio::test]
    async fn a_failed_later_page_fails_the_whole_list() {
        let (server, _) = serve_by(|line, _| match line.contains("c=12") {
            false => json_answer(r#"{"itemRefs":[{"id":"12"}],"continuation":"12"}"#),
            true => answer("500 Internal Server Error", "", ""),
        });
        let ids = api().item_ids(&account(&server), IdList::Unread, None).await;
        assert_eq!(ids, Err(FreshRssError::ServerStatus(500)));

        let (server, requests) = serve(json_answer(r#"{"itemRefs":[{"id":"12"}],"continuation":"12"}"#));
        let ids = api().item_ids(&account(&server), IdList::Unread, None).await;
        assert_eq!(ids, Err(FreshRssError::NotFreshRss));
        assert_eq!(requests.all().len(), 2);
    }

    #[tokio::test]
    async fn items_come_with_the_decimal_id_of_their_tag() {
        let body = r#"{"id":"user/-/state/com.google/reading-list","updated":1,"items":[
            {"id":"tag:google.com,2005:reader/item/0006637919202b90","title":"A","published":1798070400,
             "canonical":[{"href":"https://a.example/?a=1&b=2"}],"alternate":[{"href":"https://a.example/"}],
             "origin":{"streamId":"feed/6","title":"No folder"},"summary":{"content":"<p>Body</p>"}},
            {"id":"tag:google.com,2005:reader/item/000000000000000a","canonical":[{"href":""}],
             "origin":{"streamId":"feed/6"}}]}"#;
        let (server, requests) = serve(json_answer(body));

        let items = api().items(&account(&server), &[1_798_221_623_995_280, 10]).await.unwrap();

        assert_eq!(
            items[0],
            ServerItem {
                remote_id: 0x0006_6379_1920_2b90,
                feed_remote_id: "feed/6".into(),
                title: "A".into(),
                link: "https://a.example/?a=1&b=2".into(),
                published: Some(1_798_070_400),
                content: "<p>Body</p>".into(),
            }
        );
        assert_eq!((items[1].remote_id, items[1].link.as_str(), items[1].published), (10, "", None));
        let (head, form) = &requests.all()[0];
        assert_eq!(head[0], "POST /api/greader.php/reader/api/0/stream/items/contents HTTP/1.1");
        assert_eq!(form, "i=1798221623995280&i=10");
    }

    #[tokio::test]
    async fn items_are_asked_for_in_batches() {
        let (server, requests) = serve(json_answer(r#"{"items":[]}"#));
        let ids: Vec<i64> = (1..=251).collect();
        assert_eq!(api().items(&account(&server), &ids).await, Ok(vec![]));
        let bodies: Vec<String> = requests.all().into_iter().map(|r| r.1).collect();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[1], "i=251");
    }

    #[tokio::test]
    async fn an_edit_is_accepted_only_with_the_body_ok() {
        let (server, requests) = serve(answer("200 OK", HTML, "OK"));
        let account = account(&server);
        for mark in [Mark::Read(true), Mark::Read(false), Mark::Starred(true), Mark::Starred(false)] {
            assert_eq!(api().edit_tag(&account, "tok", &[1, 2], mark).await, Ok(()), "{mark:?}");
        }
        let bodies: Vec<String> = requests.all().into_iter().map(|r| r.1).collect();
        let read = "user%2F-%2Fstate%2Fcom.google%2Fread";
        let starred = "user%2F-%2Fstate%2Fcom.google%2Fstarred";
        assert_eq!(
            bodies,
            [("a", read), ("r", read), ("a", starred), ("r", starred)]
                .map(|(key, state)| format!("i=1&i=2&{key}={state}&T=tok"))
        );
        assert_eq!(requests.all()[0].0[0], "POST /api/greader.php/reader/api/0/edit-tag HTTP/1.1");

        let (server, _) = serve(answer("200 OK", HTML, "<!DOCTYPE html><html>OK</html>"));
        let result = api().edit_tag(&self::account(&server), "tok", &[1], Mark::Read(true)).await;
        assert_eq!(result, Err(FreshRssError::NotFreshRss));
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

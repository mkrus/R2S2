use std::collections::HashSet;
use std::io::Cursor;
use std::time::Duration;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};
use tokio::task::JoinError;
use url::Url;

use crate::feed::icon_links::{declared_icons, Declared};
use crate::feed::parser::without_user_info;
use crate::store::{IconError, IconFetcher, IconRequest};

/// The largest side of a stored icon.
const ICON_SIDE: u32 = 128;
/// The largest width or height that is decoded.
const MAX_SOURCE_SIDE: u32 = 1024;
/// The PNG and JPEG decoders may not allocate more than this.
/// The ICO decoder ignores it, so the size check bounds an ICO.
const MAX_ALLOC: u64 = 64 * 1024 * 1024;
/// The time that the parse of a home page may take.
const PARSE_LIMIT: Duration = Duration::from_secs(2);
/// The most declared links that one attempt tries.
const MAX_DECLARED: usize = 8;

#[derive(Debug, Clone)]
pub(crate) struct Limits {
    pub response_bytes: usize,
    /// The part of a home page that is read.
    pub home_bytes: usize,
    pub timeout: Duration,
    pub redirects: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            response_bytes: 256 * 1024,
            home_bytes: 1024 * 1024,
            timeout: Duration::from_secs(10),
            redirects: 5,
        }
    }
}

/// Whether a redirect to `scheme` is followed, after `previous` URLs were requested.
pub(crate) fn follows(scheme: &str, previous: usize, max_redirects: usize) -> bool {
    matches!(scheme, "http" | "https") && previous <= max_redirects
}

/// The client builder of the icon fetcher.
///
/// It follows at most `limits.redirects` redirects, and only to `http` and `https` URLs.
pub(crate) fn icon_client_builder(limits: &Limits) -> ClientBuilder {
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
        .redirect(policy)
}

/// HTTP implementation of [`IconFetcher`].
pub struct HttpIconFetcher {
    client: Client,
    limits: Limits,
}

impl HttpIconFetcher {
    pub fn new() -> anyhow::Result<Self> {
        let limits = Limits::default();
        let client = icon_client_builder(&limits).build()?;
        Ok(Self { client, limits })
    }

    #[cfg(test)]
    pub(crate) fn with_client(client: Client, limits: Limits) -> Self {
        Self { client, limits }
    }
}

impl IconFetcher for HttpIconFetcher {
    async fn fetch_icon(&self, request: IconRequest) -> Result<Vec<u8>, IconError> {
        walk(&self.client, &self.limits, &request).await
    }
}

/// A home page that was read.
pub(crate) struct Home {
    /// The URL of the page after the redirects.
    pub final_url: Url,
    /// The part of the page that was read.
    pub html: String,
}

fn usable(text: &str) -> Option<Url> {
    Url::parse(text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

/// The URL at `path` on the origin of `url`.
/// An origin is the scheme, the host and the port, with no user info.
fn on_origin(url: &Url, path: &str) -> Url {
    let mut url = without_user_info(url);
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    url
}

/// The home page: the site link, else the root of the origin of the feed URL.
fn home_url(request: &IconRequest) -> Option<Url> {
    request
        .site_url
        .as_deref()
        .and_then(usable)
        .or_else(|| usable(&request.feed_url).map(|url| on_origin(&url, "/")))
}

/// `/favicon.ico` at the origin of the home page after redirects.
/// Without a readable home page, it is the origin of the site link, else of the feed URL.
fn favicon_url(request: &IconRequest, home: Option<&Home>) -> Option<Url> {
    let base = match home {
        Some(home) => home.final_url.clone(),
        None => request.site_url.as_deref().and_then(usable).or_else(|| usable(&request.feed_url))?,
    };
    Some(on_origin(&base, "/favicon.ico"))
}

/// The URLs to try, in order: the declared links, `/favicon.ico` and the images of the feed.
/// A URL can come twice, and the walk skips the second one.
/// The feed images are absolute: the feed fetch resolved them against the final feed URL.
fn candidates(request: &IconRequest, home: Option<&Home>, declared: Declared) -> Vec<Url> {
    let mut urls: Vec<Url> = declared.touch.into_iter().chain(declared.icon).take(MAX_DECLARED).collect();
    urls.extend(favicon_url(request, home));
    for image in &request.feed_images {
        urls.extend(usable(image.trim()).map(|mut url| {
            url.set_fragment(None);
            url
        }));
    }
    urls
}

fn without_fragment(url: &Url) -> Url {
    let mut url = url.clone();
    url.set_fragment(None);
    url
}

/// A URL for the log, with no user name or password.
fn shown(url: &Url) -> Url {
    without_user_info(url)
}

/// One icon attempt: the home page, then each candidate in turn.
/// The first candidate that gives an icon ends it.
async fn walk(client: &Client, limits: &Limits, request: &IconRequest) -> Result<Vec<u8>, IconError> {
    let mut tried = HashSet::new();
    let mut home: Option<Home> = None;
    if let Some(url) = home_url(request) {
        tried.insert(without_fragment(&url));
        match fetch_home(client, &url, limits).await {
            Ok(page) => {
                tried.insert(without_fragment(&page.final_url));
                home = Some(page);
            }
            Err(error) => log::debug!("icon: home page {}: {error}", shown(&url)),
        }
    }
    let declared = match home.as_mut() {
        Some(page) => {
            let html = std::mem::take(&mut page.html);
            let page_url = page.final_url.clone();
            match run_blocking(move || Ok(declared_icons(&html, &page_url, PARSE_LIMIT))).await {
                Ok(declared) => declared,
                Err(error) => {
                    log::debug!("icon: home page {}: {error}", shown(&page.final_url));
                    Declared::default()
                }
            }
        }
        None => Declared::default(),
    };
    let mut last = IconError::Fetch;
    for url in candidates(request, home.as_ref(), declared) {
        if !tried.insert(url.clone()) {
            continue;
        }
        let result = match fetch_candidate(client, url.as_str(), limits).await {
            Ok(bytes) => run_blocking(move || normalize(&bytes)).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(png) => return Ok(png),
            Err(error) => {
                log::debug!("icon: {}: {error}", shown(&url));
                last = error;
            }
        }
    }
    Err(last)
}

/// Reads the start of a home page.
/// A cap, a timeout or an error after some bytes ends the read, and the bytes are used.
/// A read of no bytes fails, whatever the status.
async fn fetch_home(client: &Client, url: &Url, limits: &Limits) -> Result<Home, IconError> {
    let mut final_url = url.clone();
    let mut body = Vec::new();
    let read = read_home(client, url, limits.home_bytes, &mut final_url, &mut body);
    let result = tokio::time::timeout(limits.timeout, read)
        .await
        .unwrap_or(Err(IconError::Timeout));
    if body.is_empty() {
        return Err(result.err().unwrap_or(IconError::Fetch));
    }
    if let Err(error) = result {
        log::debug!("icon: home page {}: {error}, after {} bytes", shown(url), body.len());
    }
    Ok(Home { final_url, html: String::from_utf8_lossy(&body).into_owned() })
}

async fn read_home(
    client: &Client,
    url: &Url,
    cap: usize,
    final_url: &mut Url,
    body: &mut Vec<u8>,
) -> Result<(), IconError> {
    let mut response = client.get(url.clone()).send().await.map_err(|_| IconError::Fetch)?;
    *final_url = response.url().clone();
    if !response.status().is_success() {
        return Err(IconError::Status(response.status().as_u16()));
    }
    while body.len() < cap {
        let Some(chunk) = response.chunk().await.map_err(|_| IconError::Fetch)? else {
            break;
        };
        let room = cap - body.len();
        body.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }
    Ok(())
}

fn task_error(_: JoinError) -> IconError {
    IconError::Task
}

/// Runs CPU work off the async threads.
/// A panic or a cancel is a task failure.
async fn run_blocking<T, F>(work: F) -> Result<T, IconError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, IconError> + Send + 'static,
{
    tokio::task::spawn_blocking(work).await.map_err(task_error)?
}

/// One request, with a time limit for the request and the body together.
async fn fetch_candidate(client: &Client, url: &str, limits: &Limits) -> Result<Vec<u8>, IconError> {
    let request = async {
        let mut response = client.get(url).send().await.map_err(|_| IconError::Fetch)?;
        if !response.status().is_success() {
            return Err(IconError::Status(response.status().as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| IconError::Fetch)? {
            if body.len() + chunk.len() > limits.response_bytes {
                return Err(IconError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    };
    tokio::time::timeout(limits.timeout, request)
        .await
        .map_err(|_| IconError::Timeout)?
}

/// Turns an accepted image into one PNG of at most 128 by 128 pixels.
fn normalize(bytes: &[u8]) -> Result<Vec<u8>, IconError> {
    let format = image::guess_format(bytes).map_err(|_| IconError::Format)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Ico) {
        return Err(IconError::Format);
    }
    let ico;
    let bytes = if format == ImageFormat::Ico {
        ico = largest_ico_entry(bytes)?;
        &ico
    } else {
        bytes
    };

    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .map_err(|_| IconError::Decode)?;
    let (width, height) = decoder.dimensions();
    if width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return Err(IconError::Dimensions);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    decoder.set_limits(limits).map_err(|_| IconError::Decode)?;
    let icon = DynamicImage::from_decoder(decoder).map_err(|_| IconError::Decode)?;
    let mut icon = icon.to_rgba8();
    if icon.width() > ICON_SIDE || icon.height() > ICON_SIDE {
        icon = fit(icon, ICON_SIDE);
    }

    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(icon)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| IconError::Decode)?;
    Ok(png.into_inner())
}

/// Scales up or down to fit `side` by `side`, keeping the aspect.
/// The filter runs on premultiplied colors, so transparent pixels leave no dark rim.
fn fit(mut icon: image::RgbaImage, side: u32) -> image::RgbaImage {
    for pixel in icon.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    let mut small = DynamicImage::ImageRgba8(icon)
        .resize(side, side, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    for pixel in small.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            let scaled = u16::from(*channel) * 255 + alpha / 2;
            *channel = scaled.checked_div(alpha).unwrap_or(0).min(255) as u8;
        }
    }
    small
}

/// Scales straight RGBA pixels, up or down, to fit `side` by `side` with the aspect kept.
/// Returns the new width, the new height and the new pixels.
/// Returns `None` for an empty image, a zero side, or a buffer of the wrong length.
pub fn fit_rgba(rgba: &[u8], width: u32, height: u32, side: u32) -> Option<(u32, u32, Vec<u8>)> {
    let expected = u64::from(width) * u64::from(height) * 4;
    if side == 0 || width == 0 || height == 0 || expected != rgba.len() as u64 {
        return None;
    }
    let scaled = fit(image::RgbaImage::from_raw(width, height, rgba.to_vec())?, side);
    Some((scaled.width(), scaled.height(), scaled.into_raw()))
}

/// Builds an ICO file that holds only the largest entry of `ico`.
///
/// The decoder of `image` ranks by bits per pixel first, and the icon needs the largest size.
/// A width or height of 0 means 256.
fn largest_ico_entry(ico: &[u8]) -> Result<Vec<u8>, IconError> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let count = ico.get(4..HEADER).ok_or(IconError::Decode)?;
    let count = usize::from(u16::from_le_bytes([count[0], count[1]]));
    let directory = ico
        .get(HEADER..HEADER + ENTRY * count)
        .ok_or(IconError::Decode)?;
    let side = |value: u8| if value == 0 { 256_u32 } else { u32::from(value) };
    let mut best: Option<(&[u8], (u32, u16))> = None;
    for entry in directory.as_chunks::<ENTRY>().0 {
        let score = (
            side(entry[0]) * side(entry[1]),
            u16::from_le_bytes([entry[6], entry[7]]),
        );
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((entry, score));
        }
    }
    let (entry, _) = best.ok_or(IconError::Decode)?;
    let word = |at: usize| {
        usize::try_from(u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]))
            .unwrap_or(usize::MAX)
    };
    let (length, offset) = (word(8), word(12));
    let end = offset.checked_add(length).ok_or(IconError::Decode)?;
    let data = ico.get(offset..end).ok_or(IconError::Decode)?;

    let data_offset = u32::try_from(HEADER + ENTRY).map_err(|_| IconError::Decode)?;
    let mut out = Vec::with_capacity(HEADER + ENTRY + data.len());
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    out.extend_from_slice(&entry[..12]);
    out.extend_from_slice(&data_offset.to_le_bytes());
    out.extend_from_slice(data);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone)]
    pub(crate) struct Reply {
        status: &'static str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        /// Declares 10 bytes more than the body.
        short: bool,
        /// Keeps the connection open after the body.
        stall: bool,
    }

    impl Reply {
        pub(crate) fn ok(body: Vec<u8>) -> Self {
            Self {
                status: "200 OK",
                headers: vec![("content-type".into(), "image/png".into())],
                body,
                short: false,
                stall: false,
            }
        }

        pub(crate) fn html(page: &str) -> Self {
            let mut reply = Self::ok(page.as_bytes().to_vec());
            reply.headers = vec![("content-type".into(), "text/html".into())];
            reply
        }

        pub(crate) fn status(status: &'static str) -> Self {
            Self { status, headers: vec![], body: vec![], short: false, stall: false }
        }

        pub(crate) fn redirect(to: &str) -> Self {
            Self {
                status: "302 Found",
                headers: vec![("location".into(), to.into())],
                body: vec![],
                short: false,
                stall: false,
            }
        }

        pub(crate) fn with_header(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.into(), value.into()));
            self
        }

        /// Sends the body, then keeps the connection open.
        pub(crate) fn stall(body: Vec<u8>) -> Self {
            Self { short: true, stall: true, ..Self::ok(body) }
        }

        /// Sends the body, then closes the connection before the declared end.
        fn cut(body: Vec<u8>) -> Self {
            Self { short: true, ..Self::ok(body) }
        }
    }

    /// Serves scripted answers on a free local port, and records the paths it got.
    pub(crate) struct TestServer {
        base: String,
        seen: Arc<Mutex<Vec<String>>>,
        heads: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
    }

    impl TestServer {
        pub(crate) fn start(routes: Vec<(&str, Reply)>) -> Self {
            let routes: Arc<HashMap<String, Reply>> =
                Arc::new(routes.into_iter().map(|(path, reply)| (path.to_string(), reply)).collect());
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let heads = Arc::new(Mutex::new(Vec::new()));
            let (seen_in, heads_in, stop_in) = (seen.clone(), heads.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop_in.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (routes, stop) = (routes.clone(), stop_in.clone());
                            let (seen, heads) = (seen_in.clone(), heads_in.clone());
                            std::thread::spawn(move || serve(stream, &routes, &seen, &heads, &stop));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(2)),
                    }
                }
            });
            Self { base, seen, heads, stop }
        }

        pub(crate) fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base)
        }

        pub(crate) fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }

        /// The request line and the header lines of each request.
        pub(crate) fn heads(&self) -> Vec<String> {
            self.heads.lock().unwrap().clone()
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    fn serve(
        mut stream: std::net::TcpStream,
        routes: &HashMap<String, Reply>,
        seen: &Mutex<Vec<String>>,
        heads: &Mutex<Vec<String>>,
        stop: &AtomicBool,
    ) {
        stream.set_nonblocking(false).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let path = request_line.split_whitespace().nth(1).unwrap_or("").to_string();
        let mut head_read = request_line.clone();
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
            head_read.push_str(&line);
            line.clear();
        }
        heads.lock().unwrap().push(head_read);
        seen.lock().unwrap().push(path.clone());
        let missing = Reply::status("404 Not Found");
        let reply = routes.get(&path).unwrap_or(&missing);
        let declared = reply.body.len() + if reply.short { 10 } else { 0 };
        let mut head = format!("HTTP/1.1 {}\r\ncontent-length: {declared}\r\nconnection: close\r\n", reply.status);
        for (name, value) in &reply.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&reply.body);
        let _ = stream.flush();
        while reply.stall && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(crate) fn fast_limits() -> Limits {
        Limits { timeout: Duration::from_secs(5), ..Limits::default() }
    }

    pub(crate) fn fetcher(limits: Limits) -> HttpIconFetcher {
        let client = icon_client_builder(&limits).no_proxy().build().unwrap();
        HttpIconFetcher::with_client(client, limits)
    }

    fn request(server: &TestServer) -> IconRequest {
        IconRequest { feed_url: server.url("/feed.xml"), site_url: None, feed_images: vec![] }
    }

    fn rgba(width: u32, height: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 255]))
    }

    fn encode(image: &image::RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        encode(&rgba(width, height), ImageFormat::Png)
    }

    fn jpeg() -> Vec<u8> {
        include_bytes!("../../testdata/8x8.jpg").to_vec()
    }

    /// An ICO file whose entries are PNG images: (side, directory size byte, bits per pixel).
    fn ico(entries: &[(u32, u8, u16)]) -> Vec<u8> {
        let images: Vec<Vec<u8>> = entries.iter().map(|(side, _, _)| png(*side, *side)).collect();
        let mut out = vec![0, 0, 1, 0];
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * entries.len();
        for ((_, size, bits), image) in entries.iter().zip(&images) {
            out.extend_from_slice(&[*size, *size, 0, 0, 1, 0]);
            out.extend_from_slice(&bits.to_le_bytes());
            out.extend_from_slice(&(image.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += image.len();
        }
        images.iter().for_each(|image| out.extend_from_slice(image));
        out
    }

    /// An ICO file whose entries are 32 bit BMP images: (side, bits per pixel in the directory).
    fn bmp_ico(entries: &[(u32, u8)]) -> Vec<u8> {
        let images: Vec<Vec<u8>> = entries
            .iter()
            .map(|&(side, _)| {
                let mut dib = Vec::new();
                for value in [40_u32, side, side * 2] {
                    dib.extend_from_slice(&value.to_le_bytes());
                }
                dib.extend_from_slice(&1_u16.to_le_bytes());
                dib.extend_from_slice(&32_u16.to_le_bytes());
                dib.extend_from_slice(&[0; 24]);
                dib.extend((0..side * side).flat_map(|_| [30, 30, 200, 255]));
                dib.extend(std::iter::repeat_n(0, (side.div_ceil(32) * 4 * side) as usize));
                dib
            })
            .collect();
        let mut out = vec![0, 0, 1, 0];
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * entries.len();
        for ((side, bits), image) in entries.iter().zip(&images) {
            out.extend_from_slice(&[*side as u8, *side as u8, 0, 0, 1, 0, *bits, 0]);
            out.extend_from_slice(&(image.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += image.len();
        }
        images.iter().for_each(|image| out.extend_from_slice(image));
        out
    }

    #[test]
    fn an_ico_of_bmp_entries_uses_its_largest_entry() {
        assert_eq!(size_of(&normalize(&bmp_ico(&[(16, 32)])).unwrap()), (16, 16));
        assert_eq!(size_of(&normalize(&bmp_ico(&[(16, 32), (32, 8)])).unwrap()), (32, 32));
        assert_eq!(size_of(&normalize(&bmp_ico(&[(32, 8), (16, 32)])).unwrap()), (32, 32));
    }

    fn size_of(png: &[u8]) -> (u32, u32) {
        assert_eq!(image::guess_format(png).unwrap(), ImageFormat::Png);
        let image = image::load_from_memory(png).unwrap();
        (image.width(), image.height())
    }

    async fn fetch_favicon(reply: Reply) -> Result<Vec<u8>, IconError> {
        let server = TestServer::start(vec![("/favicon.ico", reply)]);
        fetcher(fast_limits()).fetch_icon(request(&server)).await
    }

    #[tokio::test]
    async fn png_jpeg_and_ico_each_give_one_png() {
        let png = fetch_favicon(Reply::ok(png(20, 20))).await.unwrap();
        assert_eq!(size_of(&png), (20, 20));
        let jpeg = fetch_favicon(Reply::ok(jpeg())).await.unwrap();
        assert_eq!(size_of(&jpeg), (8, 8));
        let ico = fetch_favicon(Reply::ok(ico(&[(16, 16, 32)]))).await.unwrap();
        assert_eq!(size_of(&ico), (16, 16));
    }

    #[test]
    fn a_big_icon_shrinks_to_fit_with_its_aspect_and_a_small_one_stays() {
        assert_eq!(size_of(&normalize(&png(300, 300)).unwrap()), (128, 128));
        assert_eq!(size_of(&normalize(&png(200, 100)).unwrap()), (128, 64));
        assert_eq!(size_of(&normalize(&png(100, 200)).unwrap()), (64, 128));
        assert_eq!(size_of(&normalize(&png(16, 16)).unwrap()), (16, 16));
        assert_eq!(size_of(&normalize(&png(128, 128)).unwrap()), (128, 128));
    }

    #[test]
    fn shrinking_leaves_no_dark_rim_at_a_transparent_edge() {
        let image = image::RgbaImage::from_fn(256, 256, |x, _| {
            if x < 128 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 0]) }
        });
        let out = normalize(&encode(&image, ImageFormat::Png)).unwrap();
        let out = image::load_from_memory(&out).unwrap().to_rgba8();
        assert_eq!(out.dimensions(), (128, 128));
        let mut seen_edge = false;
        for pixel in out.pixels().filter(|p| p[3] > 0) {
            seen_edge |= pixel[3] < 255;
            assert!(pixel.0[..3].iter().all(|&c| c >= 250), "{pixel:?}");
        }
        assert!(seen_edge);
    }

    #[test]
    fn fit_rgba_gives_the_longest_side_up_or_down_with_the_aspect() {
        let pixels = |w: u32, h: u32| rgba(w, h).into_raw();
        let size = |w, h| fit_rgba(&pixels(w, h), w, h, 32).map(|(w, h, p)| (w, h, p.len()));
        assert_eq!(size(128, 128), Some((32, 32, 32 * 32 * 4)));
        assert_eq!(size(16, 16), Some((32, 32, 32 * 32 * 4)));
        assert_eq!(size(128, 64), Some((32, 16, 32 * 16 * 4)));
        assert_eq!(size(40, 80), Some((16, 32, 16 * 32 * 4)));
    }

    #[test]
    fn fit_rgba_refuses_an_empty_image_a_zero_side_and_a_wrong_length() {
        assert_eq!(fit_rgba(&[], 0, 0, 32), None);
        assert_eq!(fit_rgba(&[0; 4], 1, 1, 0), None);
        assert_eq!(fit_rgba(&[0; 7], 1, 2, 32), None);
        assert_eq!(fit_rgba(&[0; 9], 1, 2, 32), None);
    }

    #[test]
    fn fitting_to_32_leaves_no_dark_rim_at_a_transparent_edge() {
        let image = image::RgbaImage::from_fn(128, 128, |x, _| {
            if x < 64 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 0]) }
        });
        let (width, height, out) = fit_rgba(image.as_raw(), 128, 128, 32).unwrap();
        assert_eq!((width, height), (32, 32));
        let mut seen_edge = false;
        for pixel in out.as_chunks::<4>().0.iter().filter(|p| p[3] > 0) {
            seen_edge |= pixel[3] < 255;
            assert!(pixel[..3].iter().all(|&c| c >= 250), "{pixel:?}");
        }
        assert!(seen_edge);
    }

    #[test]
    fn an_ico_uses_its_largest_entry_not_its_deepest() {
        let file = ico(&[(16, 16, 32), (48, 48, 8)]);
        assert_eq!(size_of(&normalize(&file).unwrap()), (48, 48));
    }

    #[test]
    fn an_ico_entry_of_size_zero_counts_as_256() {
        let file = ico(&[(48, 48, 32), (256, 0, 32)]);
        assert_eq!(size_of(&normalize(&file).unwrap()), (128, 128));
    }

    #[test]
    fn an_ico_with_a_broken_directory_fails_to_decode() {
        let mut file = ico(&[(16, 16, 32)]);
        file.truncate(30);
        assert_eq!(normalize(&file), Err(IconError::Decode));
        assert_eq!(normalize(&[0, 0, 1, 0, 0, 0]), Err(IconError::Decode));
    }

    #[test]
    fn a_bmp_is_refused() {
        let bmp = encode(&rgba(16, 16), ImageFormat::Bmp);
        assert!(image::load_from_memory(&bmp).is_ok());
        assert_eq!(normalize(&bmp), Err(IconError::Format));
    }

    #[tokio::test]
    async fn other_formats_fail_whatever_the_content_type_says() {
        let samples: Vec<Vec<u8>> = vec![
            b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec(),
            b"RIFF\x1a\x00\x00\x00WEBPVP8L\x0d\x00\x00\x00".to_vec(),
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>"#.to_vec(),
            b"<html><body>Not found</body></html>".to_vec(),
            (0..200_u32).map(|i| (i * 37 % 251) as u8).collect(),
        ];
        for sample in samples {
            let mut reply = Reply::ok(sample.clone());
            reply.headers = vec![("content-type".into(), "image/png".into())];
            assert_eq!(fetch_favicon(reply).await, Err(IconError::Format), "{sample:?}");
        }
    }

    #[tokio::test]
    async fn a_png_with_a_wrong_content_type_works() {
        let mut reply = Reply::ok(png(16, 16));
        reply.headers = vec![("content-type".into(), "text/html".into())];
        assert!(fetch_favicon(reply).await.is_ok());
    }

    #[test]
    fn an_image_over_1024_pixels_is_refused_before_it_is_decoded() {
        for (width, height) in [(1025, 1), (1, 1025)] {
            let full = png(width, height);
            assert_eq!(size_of(&full), (width, height));
            let idat = full.windows(4).position(|w| w == b"IDAT").unwrap();
            let header_only = &full[..idat + 4];
            assert_eq!(normalize(header_only), Err(IconError::Dimensions), "{width}x{height}");
        }
        assert!(normalize(&png(1024, 1)).is_ok());
        let big_in_ico = ico(&[(2000, 0, 32)]);
        assert_eq!(normalize(&big_in_ico), Err(IconError::Dimensions));
    }

    #[tokio::test]
    async fn a_response_over_the_cap_fails_and_one_at_the_cap_works() {
        let limits = Limits { response_bytes: 1000, ..fast_limits() };
        let padded = |len: usize| {
            let mut bytes = png(16, 16);
            assert!(bytes.len() <= len);
            bytes.resize(len, 0);
            bytes
        };
        let server = TestServer::start(vec![
            ("/at", Reply::ok(padded(1000))),
            ("/over", Reply::ok(padded(1001))),
        ]);
        let client = icon_client_builder(&limits).no_proxy().build().unwrap();
        let at = fetch_candidate(&client, &server.url("/at"), &limits).await.unwrap();
        assert_eq!(at.len(), 1000);
        assert_eq!(normalize(&at).map(|p| size_of(&p)), Ok((16, 16)));
        let over = fetch_candidate(&client, &server.url("/over"), &limits).await;
        assert_eq!(over, Err(IconError::TooLarge));
        let defaults = Limits::default();
        assert_eq!(defaults.response_bytes, 256 * 1024);
        assert_eq!(defaults.timeout, Duration::from_secs(10));
        assert_eq!(defaults.redirects, 5);
    }

    #[tokio::test]
    async fn a_response_that_stalls_fails_at_the_limit() {
        let limits = Limits { timeout: Duration::from_secs(3), ..fast_limits() };
        let server = TestServer::start(vec![("/favicon.ico", Reply::stall(png(16, 16)))]);
        let started = std::time::Instant::now();
        let result = fetcher(limits).fetch_icon(request(&server)).await;
        assert_eq!(result, Err(IconError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(8));
    }

    #[tokio::test]
    async fn a_failed_status_names_the_status() {
        let result = fetch_favicon(Reply::status("500 Internal Server Error")).await;
        assert_eq!(result, Err(IconError::Status(500)));
        let server = TestServer::start(vec![]);
        let result = fetcher(fast_limits()).fetch_icon(request(&server)).await;
        assert_eq!(result, Err(IconError::Status(404)));
    }

    /// Redirects `/r0` to `/r1` and so on, and serves the image at `/r{hops}`.
    fn chain(hops: usize) -> TestServer {
        let mut routes: Vec<(String, Reply)> = (0..hops)
            .map(|i| (format!("/r{i}"), Reply::redirect(&format!("/r{}", i + 1))))
            .collect();
        routes.push((format!("/r{hops}"), Reply::ok(png(16, 16))));
        TestServer::start(routes.iter().map(|(path, reply)| (path.as_str(), reply.clone())).collect())
    }

    #[tokio::test]
    async fn five_redirects_are_followed_and_six_fail() {
        let limits = fast_limits();
        let client = icon_client_builder(&limits).no_proxy().build().unwrap();
        let five = chain(5);
        let body = fetch_candidate(&client, &five.url("/r0"), &limits).await;
        assert!(body.is_ok());
        let six = chain(6);
        let body = fetch_candidate(&client, &six.url("/r0"), &limits).await;
        assert_eq!(body, Err(IconError::Fetch));
        assert_eq!(six.seen().len(), 6);
    }

    #[tokio::test]
    async fn a_smaller_redirect_limit_takes_effect() {
        let limits = Limits { redirects: 2, ..fast_limits() };
        let client = icon_client_builder(&limits).no_proxy().build().unwrap();
        let two = chain(2);
        assert!(fetch_candidate(&client, &two.url("/r0"), &limits).await.is_ok());
        let three = chain(3);
        assert_eq!(
            fetch_candidate(&client, &three.url("/r0"), &limits).await,
            Err(IconError::Fetch)
        );
    }

    #[tokio::test]
    async fn a_redirect_to_a_file_or_ftp_url_fails_with_no_second_request() {
        for target in ["file:///etc/hosts", "ftp://127.0.0.1/icon.ico"] {
            let server = TestServer::start(vec![("/favicon.ico", Reply::redirect(target))]);
            let result = fetcher(fast_limits()).fetch_icon(request(&server)).await;
            assert!(result.is_err(), "{target}");
            assert_eq!(server.seen(), ["/", "/favicon.ico"]);
        }
    }

    #[tokio::test]
    async fn a_redirect_loop_fails() {
        let server = TestServer::start(vec![("/favicon.ico", Reply::redirect("/favicon.ico"))]);
        let result = fetcher(fast_limits()).fetch_icon(request(&server)).await;
        assert_eq!(result, Err(IconError::Fetch));
        assert_eq!(server.seen().len(), 7);
    }

    #[tokio::test]
    async fn a_loopback_address_works() {
        let server = TestServer::start(vec![("/favicon.ico", Reply::ok(png(16, 16)))]);
        assert!(server.base.starts_with("http://127.0.0.1:"));
        assert!(fetcher(fast_limits()).fetch_icon(request(&server)).await.is_ok());
    }

    #[test]
    fn the_favicon_is_at_the_origin_of_the_site_link_or_the_feed_url() {
        let url = |feed: &str, site: Option<&str>| {
            let request = IconRequest { feed_url: feed.into(), site_url: site.map(Into::into), feed_images: vec![] };
            favicon_url(&request, None).map(|u| u.to_string())
        };
        assert_eq!(
            url("http://u:p@h:8080/f.xml?x=1#y", None).as_deref(),
            Some("http://h:8080/favicon.ico")
        );
        assert_eq!(
            url("https://feeds.example/f.xml", Some("https://www.example.com/blog/?a=b")).as_deref(),
            Some("https://www.example.com/favicon.ico")
        );
        for site in ["", "/relative", "mailto:a@b.c"] {
            assert_eq!(
                url("https://example.com/f.xml", Some(site)).as_deref(),
                Some("https://example.com/favicon.ico"),
                "{site:?}"
            );
        }
        assert_eq!(url("not a url", None), None);
    }

    #[tokio::test]
    async fn the_favicon_request_goes_to_the_site_link_origin() {
        let server = TestServer::start(vec![("/favicon.ico", Reply::ok(png(16, 16)))]);
        let request = IconRequest {
            feed_url: "http://127.0.0.1:1/feed.xml".into(),
            site_url: Some(server.url("/blog/")),
            feed_images: vec![],
        };
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/blog/", "/favicon.ico"]);
    }

    #[tokio::test]
    async fn a_panic_in_the_blocking_task_is_a_task_failure() {
        let result = run_blocking(|| -> Result<Vec<u8>, IconError> { panic!("boom") }).await;
        assert_eq!(result, Err(IconError::Task));
        assert_eq!(run_blocking(|| Ok(1)).await, Ok(1));
    }

    #[test]
    fn a_redirect_follows_only_http_and_https_within_the_limit() {
        for scheme in ["http", "https"] {
            assert!(follows(scheme, 5, 5), "{scheme}");
            assert!(!follows(scheme, 6, 5), "{scheme}");
        }
        for scheme in ["file", "ftp", "data", "javascript"] {
            assert!(!follows(scheme, 1, 5), "{scheme}");
        }
    }

    // ── The home page and the candidates ──────────────────────────────────────

    fn page(links: &str) -> Reply {
        Reply::html(&format!("<html><head><title>T</title>{links}</head><body></body></html>"))
    }

    fn icon_link(path: &str) -> String {
        format!(r#"<link rel="icon" href="{path}">"#)
    }

    fn with_images(server: &TestServer, site: Option<&str>, images: &[&str]) -> IconRequest {
        IconRequest {
            feed_url: server.url("/feed.xml"),
            site_url: site.map(|path| server.url(path)),
            feed_images: images
                .iter()
                .map(|image| if image.starts_with('/') { server.url(image) } else { image.to_string() })
                .collect(),
        }
    }

    fn client(limits: &Limits) -> Client {
        icon_client_builder(limits).no_proxy().build().unwrap()
    }

    #[test]
    fn the_home_page_is_the_site_link_or_the_origin_of_the_feed_url() {
        let home = |feed: &str, site: Option<&str>| {
            let request = IconRequest { feed_url: feed.into(), site_url: site.map(Into::into), feed_images: vec![] };
            home_url(&request).map(|url| url.to_string())
        };
        assert_eq!(home("http://u:p@h:8080/f.xml?x=1#y", None).as_deref(), Some("http://h:8080/"));
        assert_eq!(home("https://example.com/feed.xml", None).as_deref(), Some("https://example.com/"));
        assert_eq!(
            home("https://feeds.example/f.xml", Some("https://www.example.com/blog/?a=b")).as_deref(),
            Some("https://www.example.com/blog/?a=b")
        );
        for site in ["", "/relative", "mailto:a@b.c", "ftp://a.example/"] {
            assert_eq!(
                home("https://example.com/f.xml", Some(site)).as_deref(),
                Some("https://example.com/"),
                "{site:?}"
            );
        }
        assert_eq!(home("not a url", None), None);
    }

    #[tokio::test]
    async fn a_request_with_no_site_link_reads_the_root_of_the_feed_origin() {
        let server = TestServer::start(vec![("/", page(&icon_link("/i.png"))), ("/i.png", Reply::ok(png(16, 16)))]);
        let icon = fetcher(fast_limits()).fetch_icon(request(&server)).await.unwrap();
        assert_eq!(size_of(&icon), (16, 16));
        assert_eq!(server.seen(), ["/", "/i.png"]);
    }

    #[tokio::test]
    async fn the_site_link_is_the_home_page() {
        let server = TestServer::start(vec![("/blog/", page(&icon_link("i.png"))), ("/blog/i.png", Reply::ok(png(16, 16)))]);
        let request = with_images(&server, Some("/blog/"), &[]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/blog/", "/blog/i.png"]);
    }

    fn walk_order_server() -> TestServer {
        let html = r#"<link rel="icon" href="/i.png"><link rel="apple-touch-icon" href="/t.png">"#;
        TestServer::start(vec![
            ("/", page(html)),
            ("/t.png", Reply::status("404 Not Found")),
            ("/i.png", Reply::status("404 Not Found")),
            ("/favicon.ico", Reply::status("404 Not Found")),
            ("/f.png", Reply::ok(png(16, 16))),
        ])
    }

    #[tokio::test]
    async fn the_walk_goes_touch_then_icon_then_favicon_then_feed_images() {
        let server = walk_order_server();
        let request = with_images(&server, None, &["/f.png"]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/", "/t.png", "/i.png", "/favicon.ico", "/f.png"]);
    }

    #[tokio::test]
    async fn the_first_candidate_that_works_ends_the_walk() {
        let html = r#"<link rel="icon" href="/i.png"><link rel="apple-touch-icon" href="/t.png">"#;
        let routes = |touch: Reply, icon: Reply| {
            TestServer::start(vec![
                ("/", page(html)),
                ("/t.png", touch),
                ("/i.png", icon),
                ("/favicon.ico", Reply::ok(png(16, 16))),
                ("/f.png", Reply::ok(png(16, 16))),
            ])
        };
        let server = routes(Reply::ok(png(20, 20)), Reply::ok(png(16, 16)));
        let icon = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &["/f.png"])).await.unwrap();
        assert_eq!(size_of(&icon), (20, 20));
        assert_eq!(server.seen(), ["/", "/t.png"]);

        let server = routes(Reply::status("404 Not Found"), Reply::ok(png(18, 18)));
        let icon = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &["/f.png"])).await.unwrap();
        assert_eq!(size_of(&icon), (18, 18));
        assert_eq!(server.seen(), ["/", "/t.png", "/i.png"]);
    }

    #[tokio::test]
    async fn the_favicon_comes_before_the_feed_images() {
        let server = TestServer::start(vec![
            ("/", Reply::status("404 Not Found")),
            ("/favicon.ico", Reply::ok(png(16, 16))),
            ("/f.png", Reply::ok(png(20, 20))),
        ]);
        let icon = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &["/f.png"])).await.unwrap();
        assert_eq!(size_of(&icon), (16, 16));
        assert_eq!(server.seen(), ["/", "/favicon.ico"]);
    }

    #[tokio::test]
    async fn one_attempt_tries_the_8_best_declared_links_then_the_favicon_and_the_feed_image() {
        let links: String = (0..12).map(|i| format!(r#"<link rel="icon" href="/l{i}.png" sizes="{}x{0}">"#, 10 + i)).collect();
        let server = TestServer::start(vec![("/", page(&links))]);
        let result = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &["/f.png"])).await;
        assert_eq!(result, Err(IconError::Status(404)));
        let mut expected: Vec<String> = vec!["/".into()];
        expected.extend((4..12).rev().map(|i| format!("/l{i}.png")));
        expected.extend(["/favicon.ico".into(), "/f.png".into()]);
        assert_eq!(server.seen(), expected);
    }

    #[tokio::test]
    async fn dropped_links_do_not_count_toward_the_8() {
        let mut links = String::from(
            r#"<link rel="icon" href=""><link rel="icon" href="data:image/png;base64,AAAA"><link rel="icon" href="http://[bad"><link rel="icon" href="/good0.png"><link rel="icon" href="/good0.png">"#,
        );
        links.extend((1..9).map(|i| icon_link(&format!("/good{i}.png"))));
        let server = TestServer::start(vec![("/", page(&links))]);
        let result = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &[])).await;
        assert!(result.is_err());
        let mut expected: Vec<String> = vec!["/".into()];
        expected.extend((0..8).map(|i| format!("/good{i}.png")));
        expected.push("/favicon.ico".into());
        assert_eq!(server.seen(), expected);
    }

    #[tokio::test]
    async fn a_url_counts_once_in_the_whole_walk() {
        let html = format!("{}{}", icon_link("/favicon.ico"), icon_link("/i.png"));
        let server = TestServer::start(vec![("/", page(&html)), ("/f.png", Reply::ok(png(16, 16)))]);
        let request = with_images(&server, None, &["/i.png", "/f.png"]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/", "/favicon.ico", "/i.png", "/f.png"]);
    }

    #[tokio::test]
    async fn a_failed_candidate_moves_to_the_next_one() {
        let limits = Limits { response_bytes: 1000, timeout: Duration::from_secs(3), ..fast_limits() };
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"/>"#.to_vec();
        let garbage: Vec<u8> = (0..200_u32).map(|i| (i * 37 % 251) as u8).collect();
        let mut over_cap = png(16, 16);
        over_cap.resize(1001, 0);
        let html: String = ["/404", "/svg", "/wide", "/garbage", "/stall", "/over", "/good"].iter().map(|p| icon_link(p)).collect();
        let server = TestServer::start(vec![
            ("/", page(&html)),
            ("/svg", Reply::ok(svg)),
            ("/wide", Reply::ok(png(1025, 1))),
            ("/garbage", Reply::ok(garbage)),
            ("/stall", Reply::stall(png(16, 16))),
            ("/over", Reply::ok(over_cap)),
            ("/good", Reply::ok(png(16, 16))),
        ]);
        let icon = fetcher(limits).fetch_icon(with_images(&server, None, &[])).await.unwrap();
        assert_eq!(size_of(&icon), (16, 16));
        assert_eq!(server.seen(), ["/", "/404", "/svg", "/wide", "/garbage", "/stall", "/over", "/good"]);
    }

    #[tokio::test]
    async fn when_every_candidate_fails_the_result_is_the_last_error() {
        let server = TestServer::start(vec![
            ("/", page(&icon_link("/i.png"))),
            ("/i.png", Reply::ok(png(16, 16)[..20].to_vec())),
            ("/favicon.ico", Reply::ok(b"GIF89a....".to_vec())),
        ]);
        let result = fetcher(fast_limits()).fetch_icon(with_images(&server, None, &["/missing.png"])).await;
        assert_eq!(result, Err(IconError::Status(404)));
        let server = TestServer::start(vec![("/", page(&icon_link("/i.png"))), ("/i.png", Reply::ok(png(1025, 1)))]);
        let request = with_images(&server, None, &[]);
        assert_eq!(fetcher(fast_limits()).fetch_icon(request).await, Err(IconError::Status(404)));
    }

    #[tokio::test]
    async fn a_relative_link_resolves_against_the_final_home_page_and_the_favicon_uses_the_final_origin() {
        let target = TestServer::start(vec![("/blog/", page(&icon_link("x.png")))]);
        let start = TestServer::start(vec![("/", Reply::redirect(&target.url("/blog/")))]);
        let request = with_images(&start, None, &[]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_err());
        assert_eq!(start.seen(), ["/"]);
        assert_eq!(target.seen(), ["/blog/", "/blog/x.png", "/favicon.ico"]);
    }

    #[tokio::test]
    async fn a_feed_image_that_is_not_http_is_not_requested() {
        let server = TestServer::start(vec![]);
        let mut request = with_images(&server, None, &["data:image/png;base64,AAAA", "", "ftp://127.0.0.1/a.png", "img/logo.png"]);
        request.feed_images.push("   ".into());
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_err());
        assert_eq!(server.seen(), ["/", "/favicon.ico"]);
    }

    #[tokio::test]
    async fn the_home_page_is_read_to_1_mb_and_a_cap_hit_is_not_a_failure() {
        let mut html = icon_link("/before.png");
        html.push_str(&" ".repeat(1024 * 1024 - html.len()));
        html.push_str(&icon_link("/after.png"));
        let server = TestServer::start(vec![("/", Reply::html(&html))]);
        let limits = Limits::default();
        assert_eq!(limits.home_bytes, 1024 * 1024);
        let url = Url::parse(&server.url("/")).unwrap();
        let home = fetch_home(&client(&limits), &url, &limits).await.unwrap();
        assert_eq!(home.html.len(), 1024 * 1024);
        let declared = declared_icons(&home.html, &home.final_url, PARSE_LIMIT);
        let found = candidates(&with_images(&server, None, &[]), Some(&home), declared);
        let paths: Vec<_> = found.iter().map(|url| url.path().to_string()).collect();
        assert_eq!(paths, ["/before.png", "/favicon.ico"]);
    }

    #[tokio::test]
    async fn a_home_page_that_stalls_or_fails_after_some_bytes_is_used_as_read() {
        let limits = Limits { timeout: Duration::from_secs(3), ..fast_limits() };
        let html = icon_link("/i.png");
        let server = TestServer::start(vec![("/stall", Reply::stall(html.clone().into_bytes())), ("/cut", {
            let mut reply = Reply::cut(html.clone().into_bytes());
            reply.headers = vec![("content-type".into(), "text/html".into())];
            reply
        })]);
        for path in ["/stall", "/cut"] {
            let url = Url::parse(&server.url(path)).unwrap();
            let home = fetch_home(&client(&limits), &url, &limits).await.unwrap_or_else(|e| panic!("{path}: {e}"));
            assert_eq!(home.html, html, "{path}");
            assert_eq!(home.final_url, url);
        }
    }

    #[tokio::test]
    async fn an_unreadable_home_page_leads_to_the_favicon_at_the_site_link_and_the_feed_image() {
        let limits = Limits { timeout: Duration::from_secs(3), ..fast_limits() };
        let site = TestServer::start(vec![("/home/", Reply::stall(vec![]))]);
        let feed = TestServer::start(vec![("/f.png", Reply::ok(png(16, 16)))]);
        let request = IconRequest {
            feed_url: feed.url("/feed.xml"),
            site_url: Some(site.url("/home/")),
            feed_images: vec![feed.url("/f.png")],
        };
        assert!(fetcher(limits).fetch_icon(request).await.is_ok());
        assert_eq!(site.seen(), ["/home/", "/favicon.ico"]);
        assert_eq!(feed.seen(), ["/f.png"]);
    }

    #[tokio::test]
    async fn a_home_page_answer_that_is_not_a_success_is_a_fetch_error() {
        let server = TestServer::start(vec![("/gone", Reply::status("404 Not Found")), ("/boom", Reply::status("500 Internal Server Error"))]);
        let limits = fast_limits();
        for (path, status) in [("/gone", 404), ("/boom", 500)] {
            let url = Url::parse(&server.url(path)).unwrap();
            let result = fetch_home(&client(&limits), &url, &limits).await;
            assert_eq!(result.err(), Some(IconError::Status(status)), "{path}");
        }
    }

    #[tokio::test]
    async fn the_home_page_follows_5_redirects_and_refuses_6_and_another_scheme() {
        let limits = fast_limits();
        let five = chain(5);
        let url = Url::parse(&five.url("/r0")).unwrap();
        let home = fetch_home(&client(&limits), &url, &limits).await.unwrap();
        assert_eq!(home.final_url.path(), "/r5");
        let six = chain(6);
        let url = Url::parse(&six.url("/r0")).unwrap();
        assert_eq!(fetch_home(&client(&limits), &url, &limits).await.err(), Some(IconError::Fetch));

        let server = TestServer::start(vec![("/", Reply::redirect("ftp://127.0.0.1/index.html"))]);
        let url = Url::parse(&server.url("/")).unwrap();
        assert_eq!(fetch_home(&client(&limits), &url, &limits).await.err(), Some(IconError::Fetch));
        assert_eq!(server.seen(), ["/"]);
    }

    #[tokio::test]
    async fn a_200_home_page_with_no_bytes_is_unreadable() {
        let limits = fast_limits();
        let server = TestServer::start(vec![("/empty", Reply::ok(vec![]))]);
        let url = Url::parse(&server.url("/empty")).unwrap();
        assert_eq!(fetch_home(&client(&limits), &url, &limits).await.err(), Some(IconError::Fetch));
    }

    #[tokio::test]
    async fn an_empty_home_page_after_a_redirect_leaves_the_favicon_at_the_site_link_origin() {
        let target = TestServer::start(vec![("/blog/", Reply::ok(vec![]))]);
        let site = TestServer::start(vec![("/", Reply::redirect(&target.url("/blog/")))]);
        let request = with_images(&site, Some("/"), &[]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_err());
        assert_eq!(target.seen(), ["/blog/"]);
        assert_eq!(site.seen(), ["/", "/favicon.ico"]);
    }

    #[test]
    fn the_favicon_of_a_home_page_with_user_info_is_at_the_origin_with_none() {
        let request = IconRequest { feed_url: "https://f.example/f.xml".into(), site_url: None, feed_images: vec![] };
        let home = Home { final_url: Url::parse("https://u:p@h.example:8080/blog/?a=1#x").unwrap(), html: String::new() };
        assert_eq!(favicon_url(&request, Some(&home)).unwrap().as_str(), "https://h.example:8080/favicon.ico");
    }

    #[test]
    fn a_logged_url_has_no_user_info() {
        let url = Url::parse("https://u:secret@h.example/a?b=1").unwrap();
        assert_eq!(shown(&url).as_str(), "https://h.example/a?b=1");
    }

    #[tokio::test]
    async fn a_url_that_differs_only_in_its_fragment_counts_once() {
        let html = icon_link("/i.png#1");
        let server = TestServer::start(vec![("/", page(&html)), ("/f.png", Reply::ok(png(16, 16)))]);
        let image = |path: &str| server.url(path);
        let request = with_images(&server, None, &[&image("/i.png#2"), "/f.png"]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/", "/i.png", "/favicon.ico", "/f.png"]);
    }

    #[tokio::test]
    async fn a_declared_link_to_the_home_page_url_counts_as_tried_whatever_its_fragment() {
        let server = TestServer::start(vec![
            ("/", Reply::redirect("/blog/")),
            ("/blog/", page(&icon_link("/"))),
        ]);
        let request = with_images(&server, Some("/#x"), &[]);
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_err());
        assert_eq!(server.seen(), ["/", "/blog/", "/favicon.ico"]);
    }
}

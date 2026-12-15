use std::io::Cursor;
use std::time::Duration;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};
use tokio::task::JoinError;
use url::Url;

use crate::store::{IconError, IconFetcher, IconRequest};

/// The largest side of a stored icon.
const ICON_SIDE: u32 = 128;
/// The largest width or height that is decoded.
const MAX_SOURCE_SIDE: u32 = 1024;
/// The PNG and JPEG decoders may not allocate more than this.
/// The ICO decoder ignores it, so the size check bounds an ICO.
const MAX_ALLOC: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct Limits {
    pub response_bytes: usize,
    pub timeout: Duration,
    pub redirects: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            response_bytes: 256 * 1024,
            timeout: Duration::from_secs(10),
            redirects: 5,
        }
    }
}

/// Whether a redirect to `scheme` is followed, after `previous` URLs were requested.
fn follows(scheme: &str, previous: usize, max_redirects: usize) -> bool {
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
        let url = favicon_url(&request).ok_or(IconError::Fetch)?;
        let bytes = fetch_candidate(&self.client, url.as_str(), &self.limits).await?;
        run_blocking(move || normalize(&bytes)).await
    }
}

/// `/favicon.ico` at the origin of the site link, or of the feed URL when there is no usable site link.
fn favicon_url(request: &IconRequest) -> Option<Url> {
    let usable = |text: &str| {
        Url::parse(text)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
    };
    let mut url = request
        .site_url
        .as_deref()
        .and_then(usable)
        .or_else(|| usable(&request.feed_url))?;
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_path("/favicon.ico");
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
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
        icon = shrink(icon);
    }

    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(icon)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| IconError::Decode)?;
    Ok(png.into_inner())
}

/// Scales down to fit 128 by 128, keeping the aspect.
/// The filter runs on premultiplied colors, so transparent pixels leave no dark rim.
fn shrink(mut icon: image::RgbaImage) -> image::RgbaImage {
    for pixel in icon.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    let mut small = DynamicImage::ImageRgba8(icon)
        .resize(ICON_SIDE, ICON_SIDE, image::imageops::FilterType::Lanczos3)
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
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone)]
    struct Reply {
        status: &'static str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        stall: bool,
    }

    impl Reply {
        fn ok(body: Vec<u8>) -> Self {
            Self {
                status: "200 OK",
                headers: vec![("content-type".into(), "image/png".into())],
                body,
                stall: false,
            }
        }

        fn status(status: &'static str) -> Self {
            Self { status, headers: vec![], body: vec![], stall: false }
        }

        fn redirect(to: &str) -> Self {
            Self {
                status: "302 Found",
                headers: vec![("location".into(), to.into())],
                body: vec![],
                stall: false,
            }
        }

        fn stall(body: Vec<u8>) -> Self {
            Self { stall: true, ..Self::ok(body) }
        }
    }

    /// Serves scripted answers on a free local port, and records the paths it got.
    struct TestServer {
        base: String,
        seen: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
    }

    impl TestServer {
        fn start(routes: Vec<(&str, Reply)>) -> Self {
            let routes: Arc<HashMap<String, Reply>> =
                Arc::new(routes.into_iter().map(|(path, reply)| (path.to_string(), reply)).collect());
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let (seen_in, stop_in) = (seen.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop_in.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (routes, seen, stop) = (routes.clone(), seen_in.clone(), stop_in.clone());
                            std::thread::spawn(move || serve(stream, &routes, &seen, &stop));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(2)),
                    }
                }
            });
            Self { base, seen, stop }
        }

        fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base)
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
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
        stop: &AtomicBool,
    ) {
        stream.set_nonblocking(false).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let path = request_line.split_whitespace().nth(1).unwrap_or("").to_string();
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
            line.clear();
        }
        seen.lock().unwrap().push(path.clone());
        let missing = Reply::status("404 Not Found");
        let reply = routes.get(&path).unwrap_or(&missing);
        let declared = reply.body.len() + if reply.stall { 10 } else { 0 };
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

    fn fast_limits() -> Limits {
        Limits { response_bytes: 256 * 1024, timeout: Duration::from_secs(5), redirects: 5 }
    }

    fn fetcher(limits: Limits) -> HttpIconFetcher {
        let client = icon_client_builder(&limits).no_proxy().build().unwrap();
        HttpIconFetcher::with_client(client, limits)
    }

    fn request(server: &TestServer) -> IconRequest {
        IconRequest { feed_url: server.url("/feed.xml"), site_url: None }
    }

    fn rgba(width: u32, height: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 255]))
    }

    fn encode(image: &image::RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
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
        let limits = Limits { timeout: Duration::from_millis(300), ..fast_limits() };
        let server = TestServer::start(vec![("/favicon.ico", Reply::stall(png(16, 16)))]);
        let started = std::time::Instant::now();
        let result = fetcher(limits).fetch_icon(request(&server)).await;
        assert_eq!(result, Err(IconError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(3));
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
            assert_eq!(server.seen(), ["/favicon.ico"]);
        }
    }

    #[tokio::test]
    async fn a_redirect_loop_fails() {
        let server = TestServer::start(vec![("/favicon.ico", Reply::redirect("/favicon.ico"))]);
        let result = fetcher(fast_limits()).fetch_icon(request(&server)).await;
        assert_eq!(result, Err(IconError::Fetch));
        assert_eq!(server.seen().len(), 6);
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
            favicon_url(&IconRequest { feed_url: feed.into(), site_url: site.map(Into::into) })
                .map(|u| u.to_string())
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
        };
        assert!(fetcher(fast_limits()).fetch_icon(request).await.is_ok());
        assert_eq!(server.seen(), ["/favicon.ico"]);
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
}

//! The images of article bodies: the download, the conversion and the cache.

mod cache;
mod convert;
mod fetch;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::sync::mpsc as tmpsc;
use tokio::task::{Id, JoinSet};
use url::Url;

pub use cache::{CachedImage, ImageCache};
pub use fetch::{HttpImageFetcher, ImageFetcher};

use crate::feed::parser::{redacted, without_user_info};

/// The most image downloads that run at once, and the most conversions.
const PARALLEL_IMAGES: usize = 4;

/// Why an image was not stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    Fetch,
    Status(u16),
    Timeout,
    TooLarge,
    Format,
    Dimensions,
    Memory,
    Decode,
    Task,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fetch => f.write_str("the request failed"),
            Self::Status(code) => write!(f, "status {code}"),
            Self::Timeout => f.write_str("timed out"),
            Self::TooLarge => f.write_str("the download is too large"),
            Self::Format => f.write_str("the format is not accepted"),
            Self::Dimensions => f.write_str("a side is too long"),
            Self::Memory => f.write_str("the decode needs too much memory"),
            Self::Decode => f.write_str("the image does not decode"),
            Self::Task => f.write_str("the task failed"),
        }
    }
}

impl std::error::Error for ImageError {}

/// The address that is downloaded for `url`: with no user name, password or fragment.
/// The cache names an image by it.
pub fn download_address(url: &Url) -> Url {
    let mut url = without_user_info(url);
    url.set_fragment(None);
    url
}

/// What the app asks the image loader to do.
#[derive(Debug)]
pub enum ImageCommand {
    /// The images of the article that opened, which replace the ones that wait.
    /// Empty when no article is open.
    Open(Vec<Url>),
    /// Drop the waiting downloads, and stop the running ones.
    Stop,
}

/// What the image loader tells the app.
#[derive(Debug, PartialEq, Eq)]
pub enum ImageEvent {
    /// A download of this address is now in the cache.
    Arrived(Url),
}

/// Spawn the image loader on a dedicated thread.
/// It ends when the command channel closes.
pub fn spawn_image_loader<F: ImageFetcher>(
    fetcher: Arc<F>,
    cache: ImageCache,
    rx_cmd: tmpsc::UnboundedReceiver<ImageCommand>,
) -> tmpsc::UnboundedReceiver<ImageEvent> {
    let (tx_event, rx_event) = tmpsc::unbounded_channel();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .inspect_err(|e| log::error!("images: failed to build tokio runtime: {e}"))
        else {
            return;
        };
        rt.block_on(run_loader(fetcher, cache, rx_cmd, tx_event));
    });
    rx_event
}

async fn run_loader<F: ImageFetcher>(
    fetcher: Arc<F>,
    cache: ImageCache,
    mut rx_cmd: tmpsc::UnboundedReceiver<ImageCommand>,
    tx_event: tmpsc::UnboundedSender<ImageEvent>,
) {
    cache.prune();
    let conversions = Conversions::new();
    let mut waiting = VecDeque::<Url>::new();
    let mut running = JoinSet::new();
    let mut in_flight = HashMap::<Id, Url>::new();
    loop {
        while running.len() < PARALLEL_IMAGES {
            let Some(url) = waiting.pop_front() else { break };
            let task = download(fetcher.clone(), cache.clone(), conversions.clone(), url.clone());
            in_flight.insert(running.spawn(task).id(), url);
        }
        tokio::select! {
            command = rx_cmd.recv() => match command {
                Some(ImageCommand::Open(urls)) => {
                    waiting = urls
                        .into_iter()
                        .filter(|url| !in_flight.values().any(|other| other == url))
                        .filter(|url| cache.lookup(url).is_none())
                        .collect();
                }
                Some(ImageCommand::Stop) => {
                    waiting.clear();
                    // A drop of the set aborts its tasks.
                    running = JoinSet::new();
                    in_flight.clear();
                }
                None => break,
            },
            Some(done) = running.join_next_with_id() => {
                let (id, result) = match done {
                    Ok((id, result)) => (id, result),
                    Err(error) => (error.id(), Err(ImageError::Task.to_string())),
                };
                let Some(url) = in_flight.remove(&id) else { continue };
                match result {
                    Ok(()) => {
                        if tx_event.send(ImageEvent::Arrived(url)).is_err() {
                            break;
                        }
                    }
                    Err(error) => log::warn!("image: {}: {error}", redacted(url.as_str())),
                }
            }
        }
    }
}

/// Downloads one image, converts it and stores it.
/// The error is the line for the log.
async fn download<F: ImageFetcher>(
    fetcher: Arc<F>,
    cache: ImageCache,
    conversions: Conversions,
    url: Url,
) -> Result<(), String> {
    let bytes = fetcher.fetch_image(url.clone()).await.map_err(|e| e.to_string())?;
    let png = conversions
        .run(bytes, convert::convert)
        .await?
        .map_err(|e| e.to_string())?;
    cache.store(&url, &png).map_err(|e| format!("cache: {e}"))
}

/// What bounds the conversions of the whole app.
#[derive(Clone)]
struct Conversions {
    slots: Arc<Semaphore>,
    /// One WebP at a time: a crafted one can take about 1 GB.
    webp: Arc<Semaphore>,
}

impl Conversions {
    fn new() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(PARALLEL_IMAGES)),
            webp: Arc::new(Semaphore::new(1)),
        }
    }

    /// Runs `work` on `bytes` in a slot.
    /// A WebP first waits for its turn, so it holds no slot while it waits.
    async fn run<T: Send + 'static>(
        &self,
        bytes: Vec<u8>,
        work: impl FnOnce(&[u8]) -> T + Send + 'static,
    ) -> Result<T, String> {
        let turn = if convert::is_webp(&bytes) {
            Some(self.webp.clone().acquire_owned().await.map_err(|e| e.to_string())?)
        } else {
            None
        };
        in_slot(self.slots.clone(), move || {
            // As the slot, the turn lasts until the work ends.
            let _turn = turn;
            work(&bytes)
        })
        .await
    }
}

/// Runs `work` off the async threads, once one of `slots` is free.
/// The slot stays taken until `work` ends, even when the caller is aborted.
async fn in_slot<T: Send + 'static>(
    slots: Arc<Semaphore>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let slot = slots.acquire_owned().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        // The permit moves into the closure, which an abort does not stop.
        let _slot = slot;
        work()
    })
    .await
    .map_err(|_| ImageError::Task.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::pin::{Pin, pin};
    use std::sync::{Mutex, mpsc};
    use std::task::{Context, Waker};
    use std::time::Duration;

    use tokio::sync::oneshot;

    use super::*;
    use crate::feed::icon::tests::png;

    type Reply = Result<Vec<u8>, ImageError>;

    /// Answers a request only when the test says so.
    #[derive(Default)]
    struct FakeFetcher {
        requested: Mutex<Vec<Url>>,
        open: Mutex<HashMap<Url, oneshot::Sender<Reply>>>,
    }

    impl ImageFetcher for FakeFetcher {
        async fn fetch_image(&self, url: Url) -> Reply {
            let (tx, rx) = oneshot::channel();
            self.requested.lock().unwrap().push(url.clone());
            self.open.lock().unwrap().insert(url, tx);
            rx.await.unwrap_or(Err(ImageError::Fetch))
        }
    }

    impl FakeFetcher {
        fn requested(&self) -> Vec<Url> {
            self.requested.lock().unwrap().clone()
        }

        /// The addresses whose request still waits for its answer.
        fn running(&self) -> Vec<Url> {
            let open = self.open.lock().unwrap();
            let mut urls: Vec<Url> =
                open.iter().filter(|(_, tx)| !tx.is_closed()).map(|(url, _)| url.clone()).collect();
            urls.sort();
            urls
        }

        fn answer(&self, url: &Url, reply: Reply) {
            let tx = self.open.lock().unwrap().remove(url).expect("the request is open");
            tx.send(reply).expect("the request still waits");
        }

        fn finish(&self, url: &Url) {
            self.answer(url, Ok(png(3, 3)));
        }
    }

    struct Loader {
        fetcher: Arc<FakeFetcher>,
        cache: ImageCache,
        tx: tmpsc::UnboundedSender<ImageCommand>,
        rx: tmpsc::UnboundedReceiver<ImageEvent>,
        _dir: tempfile::TempDir,
    }

    impl Loader {
        fn start() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let cache = ImageCache::new(dir.path().join("images"));
            let fetcher = Arc::new(FakeFetcher::default());
            let (tx, rx_cmd) = tmpsc::unbounded_channel();
            let (tx_event, rx) = tmpsc::unbounded_channel();
            tokio::spawn(run_loader(fetcher.clone(), cache.clone(), rx_cmd, tx_event));
            Self { fetcher, cache, tx, rx, _dir: dir }
        }

        async fn send(&self, command: ImageCommand) {
            self.tx.send(command).unwrap();
            settle().await;
        }

        async fn open(&self, urls: &[Url]) {
            self.send(ImageCommand::Open(urls.to_vec())).await;
        }

        async fn finish(&self, url: &Url) {
            self.fetcher.finish(url);
            settle().await;
        }

        fn arrived(&mut self) -> Vec<Url> {
            std::iter::from_fn(|| self.rx.try_recv().ok())
                .map(|ImageEvent::Arrived(url)| url)
                .collect()
        }
    }

    /// Lets every task run until it waits.
    /// The paused clock does not advance while a conversion runs.
    async fn settle() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    fn url(name: &str) -> Url {
        Url::parse(&format!("https://img.example/{name}")).unwrap()
    }

    fn urls(prefix: &str, count: usize) -> Vec<Url> {
        (0..count).map(|i| url(&format!("{prefix}{i}"))).collect()
    }

    #[test]
    fn four_downloads_run_at_once() {
        assert_eq!(PARALLEL_IMAGES, 4);
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_4_downloads_run() {
        let loader = Loader::start();
        let all = urls("a", 6);
        loader.open(&all).await;
        assert_eq!(loader.fetcher.running(), all[..4]);

        loader.finish(&all[1]).await;

        assert_eq!(loader.fetcher.requested(), all[..5]);
        assert_eq!(loader.fetcher.running().len(), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_open_drops_the_waiting_downloads_and_keeps_the_running_ones() {
        let mut loader = Loader::start();
        let (old, new) = (urls("old", 6), urls("new", 2));
        loader.open(&old).await;

        loader.open(&new).await;
        assert_eq!(loader.fetcher.running(), old[..4]);
        loader.finish(&old[0]).await;

        assert_eq!(loader.arrived(), old[..1]);
        assert!(loader.cache.lookup(&old[0]).is_some(), "the old one is stored");
        assert_eq!(loader.fetcher.requested()[4..], new[..1]);
        for url in &old[1..4] {
            loader.finish(url).await;
        }
        assert_eq!(loader.fetcher.requested()[4..], new[..]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_in_flight_is_not_requested_twice_and_still_arrives() {
        let mut loader = Loader::start();
        let shared = url("shared");
        loader.open(std::slice::from_ref(&shared)).await;

        loader.open(std::slice::from_ref(&shared)).await;
        assert_eq!(loader.fetcher.requested().len(), 1);
        loader.finish(&shared).await;

        assert_eq!(loader.arrived(), [shared]);
        assert_eq!(loader.fetcher.requested().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn stop_aborts_the_running_downloads_and_drops_the_waiting_ones() {
        let mut loader = Loader::start();
        let all = urls("a", 6);
        loader.open(&all).await;

        loader.send(ImageCommand::Stop).await;

        assert_eq!(loader.fetcher.running(), []);
        assert_eq!(loader.fetcher.requested().len(), 4);
        assert_eq!(loader.arrived(), []);
        assert!(all.iter().all(|url| loader.cache.lookup(url).is_none()));
    }

    #[tokio::test(start_paused = true)]
    async fn an_open_after_stop_requests_an_aborted_address_again() {
        let mut loader = Loader::start();
        let one = url("one");
        loader.open(std::slice::from_ref(&one)).await;
        loader.send(ImageCommand::Stop).await;

        loader.open(std::slice::from_ref(&one)).await;

        assert_eq!(loader.fetcher.requested(), [one.clone(), one.clone()]);
        loader.finish(&one).await;
        assert_eq!(loader.arrived(), [one]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_cached_address_is_not_requested_and_sends_no_event() {
        let mut loader = Loader::start();
        let cached = url("cached");
        loader.cache.store(&cached, &png(3, 3)).unwrap();

        loader.open(std::slice::from_ref(&cached)).await;

        assert_eq!(loader.fetcher.requested(), []);
        assert_eq!(loader.arrived(), []);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_sends_no_event_and_the_next_open_tries_again() {
        let mut loader = Loader::start();
        let (refused, broken) = (url("refused"), url("broken"));
        let both = [refused.clone(), broken.clone()];
        loader.open(&both).await;

        loader.fetcher.answer(&refused, Err(ImageError::Status(404)));
        loader.fetcher.answer(&broken, Ok(b"no image".to_vec()));
        settle().await;

        assert_eq!(loader.arrived(), []);
        assert_eq!(loader.fetcher.requested().len(), 2, "no retry by itself");
        loader.open(&both).await;
        assert_eq!(loader.fetcher.requested()[2..], both);
    }

    #[tokio::test(start_paused = true)]
    async fn a_conversion_that_panics_fails_and_frees_its_slot() {
        let bad = convert::tests::panicking_webp();
        assert!(std::panic::catch_unwind(|| convert::convert(&bad)).is_err(), "it panics");
        let mut loader = Loader::start();
        let all = urls("a", PARALLEL_IMAGES + 1);
        loader.open(&all).await;

        // One panic for each slot.
        for url in &all[..PARALLEL_IMAGES] {
            loader.fetcher.answer(url, Ok(bad.clone()));
            settle().await;
        }
        assert_eq!(loader.arrived(), []);
        loader.finish(&all[PARALLEL_IMAGES]).await;

        assert_eq!(loader.arrived(), all[PARALLEL_IMAGES..]);
    }

    #[tokio::test]
    async fn an_aborted_conversion_keeps_its_slot_until_it_ends() {
        let slots = Arc::new(Semaphore::new(1));
        let (started, has_started) = oneshot::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let task = tokio::spawn(in_slot(slots.clone(), move || {
            let _ = started.send(());
            // Also ends when the test fails and drops the sender.
            let _ = released.recv();
        }));
        has_started.await.unwrap();

        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        assert_eq!(slots.available_permits(), 0, "the conversion still runs");
        release.send(()).unwrap();
        let _free = slots.acquire().await.unwrap();
    }

    /// Bytes that the content check takes for a WebP.
    const WEBP: &[u8] = b"RIFF\0\0\0\0WEBP";

    /// One poll, which takes every permit that is free for `future`.
    fn poll_once(future: Pin<&mut impl Future>) {
        let poll = future.poll(&mut Context::from_waker(Waker::noop()));
        assert!(poll.is_pending());
    }

    /// Work that says when it starts, and runs until the test releases it.
    fn held() -> (impl FnOnce(&[u8]) + Send, oneshot::Receiver<()>, mpsc::Sender<()>) {
        let (started, has_started) = oneshot::channel();
        let (release, released) = mpsc::channel::<()>();
        let work = move |_: &[u8]| {
            let _ = started.send(());
            // Also ends when the test fails and drops the sender.
            let _ = released.recv();
        };
        (work, has_started, release)
    }

    #[tokio::test]
    async fn two_webp_conversions_never_run_together() {
        let conversions = Conversions::new();
        let (first, first_started, release) = held();
        let mut first = pin!(conversions.run(WEBP.to_vec(), first));
        poll_once(first.as_mut());
        first_started.await.unwrap();

        let (second, mut second_started, release_second) = held();
        let mut second = pin!(conversions.run(WEBP.to_vec(), second));
        poll_once(second.as_mut());

        // A conversion that has its turn takes a slot in the same poll.
        assert_eq!(conversions.slots.available_permits(), PARALLEL_IMAGES - 1);
        assert!(second_started.try_recv().is_err());
        release.send(()).unwrap();
        first.await.unwrap();
        release_second.send(()).unwrap();
        second.await.unwrap();
        second_started.await.unwrap();
    }

    #[tokio::test]
    async fn waiting_webps_hold_no_slot_so_a_png_goes_on() {
        let conversions = Conversions::new();
        let (first, _started, release) = held();
        let mut first = pin!(conversions.run(WEBP.to_vec(), first));
        poll_once(first.as_mut());
        let mut waiting: Vec<_> = (0..PARALLEL_IMAGES)
            .map(|_| Box::pin(conversions.run(WEBP.to_vec(), |_| ())))
            .collect();
        waiting.iter_mut().for_each(|webp| poll_once(webp.as_mut()));

        assert_eq!(conversions.slots.available_permits(), PARALLEL_IMAGES - 1);
        let (work, png_started, release_png) = held();
        let mut small = pin!(conversions.run(png(3, 3), work));
        poll_once(small.as_mut());
        assert_eq!(conversions.slots.available_permits(), PARALLEL_IMAGES - 2, "the PNG has a slot");
        png_started.await.unwrap();
        release_png.send(()).unwrap();
        small.await.unwrap();
        release.send(()).unwrap();
        first.await.unwrap();
        for webp in waiting {
            webp.await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_aborted_webp_conversion_keeps_its_turn_until_it_ends() {
        let conversions = Conversions::new();
        let (work, has_started, release) = held();
        let own = conversions.clone();
        let task = tokio::spawn(async move { own.run(WEBP.to_vec(), work).await });
        has_started.await.unwrap();

        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());

        assert_eq!(conversions.webp.available_permits(), 0, "the conversion still runs");
        release.send(()).unwrap();
        let _free = conversions.webp.acquire().await.unwrap();
    }

    #[tokio::test]
    async fn a_webp_conversion_that_panics_frees_its_turn() {
        let conversions = Conversions::new();

        let got = conversions.run(WEBP.to_vec(), |_| panic!("a panic in a conversion")).await;

        assert_eq!(got, Err::<(), _>(ImageError::Task.to_string()));
        assert_eq!(conversions.webp.available_permits(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_loader_prunes_the_cache_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let stale = dir.path().join(format!("{}.1-0.tmp", "a".repeat(64)));
        let file = std::fs::File::create(&stale).unwrap();
        let two_hours = Duration::from_secs(2 * 3600);
        file.set_modified(std::time::SystemTime::now() - two_hours).unwrap();
        let cache = ImageCache::new(dir.path().to_owned());
        let (_tx, rx_cmd) = tmpsc::unbounded_channel();
        let (tx_event, _rx) = tmpsc::unbounded_channel();

        tokio::spawn(run_loader(Arc::new(FakeFetcher::default()), cache, rx_cmd, tx_event));
        settle().await;

        assert!(!stale.exists());
    }

    #[test]
    fn the_spawned_loader_stores_an_image_and_tells_the_app() {
        /// Answers at once.
        struct Ready;
        impl ImageFetcher for Ready {
            async fn fetch_image(&self, _: Url) -> Reply {
                Ok(png(3, 3))
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let cache = ImageCache::new(dir.path().join("images"));
        let (tx, rx_cmd) = tmpsc::unbounded_channel();
        let mut rx = spawn_image_loader(Arc::new(Ready), cache.clone(), rx_cmd);

        tx.send(ImageCommand::Open(vec![url("a")])).unwrap();

        assert_eq!(rx.blocking_recv(), Some(ImageEvent::Arrived(url("a"))));
        assert!(cache.lookup(&url("a")).is_some());
    }
}

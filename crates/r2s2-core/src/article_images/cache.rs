//! The image files on disk, one PNG for each address.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use url::Url;

use super::download_address;

/// The most bytes that the images take.
const SIZE_LIMIT: u64 = 200_000_000;
/// A temporary file of this age was left by an app that stopped.
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);
/// The length of the hex part of a file name.
const HASH_LENGTH: usize = 64;

/// A stored image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    /// The file name inside the cache folder.
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// The image files of one folder.
/// Two instances of the app can use the folder at once.
#[derive(Debug, Clone)]
pub struct ImageCache {
    dir: PathBuf,
    limit: u64,
}

/// The file name of an address.
/// A feed picks the address, so the hash must resist a chosen collision.
fn file_name(url: &Url) -> String {
    let digest = Sha256::digest(download_address(url).as_str().as_bytes());
    let mut name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    name.push_str(".png");
    name
}

/// The rest of a name after its hash, when the app made the name.
fn suffix(name: &str) -> Option<&str> {
    let (hash, rest) = name.split_at_checked(HASH_LENGTH)?;
    hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')).then_some(rest)
}

impl ImageCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, limit: SIZE_LIMIT }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The stored image of `url`, with its size from the PNG header.
    pub fn lookup(&self, url: &Url) -> Option<CachedImage> {
        let name = file_name(url);
        let mut header = [0; 24];
        File::open(self.dir.join(&name)).ok()?.read_exact(&mut header).ok()?;
        if !header.starts_with(b"\x89PNG\r\n\x1a\n") || &header[12..16] != b"IHDR" {
            return None;
        }
        let number = |at: usize| {
            u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        Some(CachedImage { name, width: number(16), height: number(20) })
    }

    /// Stores `png` as the image of `url`.
    /// A reader sees the whole file or no file.
    pub fn store(&self, url: &Url, png: &[u8]) -> io::Result<()> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        // The system can empty a cache folder at any time.
        fs::create_dir_all(&self.dir)?;
        let name = file_name(url);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stem = &name[..HASH_LENGTH];
        let temporary = self.dir.join(format!("{stem}.{}-{count}.tmp", std::process::id()));
        let stored = fs::write(&temporary, png).and_then(|()| {
            self.prune_to(self.limit.saturating_sub(png.len() as u64));
            fs::rename(&temporary, self.dir.join(&name))
        });
        if stored.is_err()
            && let Err(e) = fs::remove_file(&temporary)
        {
            log::debug!("image cache: {}: {e}", temporary.display());
        }
        stored
    }

    /// Removes the files with the oldest download time until the rest fit the limit,
    /// and the stale temporary files.
    pub(super) fn prune(&self) {
        self.prune_to(self.limit);
    }

    fn prune_to(&self, budget: u64) {
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        let mut images = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(rest) = name.to_str().and_then(suffix) else { continue };
            // Another instance can remove a file at any time.
            let Ok(metadata) = entry.metadata() else { continue };
            let Ok(modified) = metadata.modified() else { continue };
            if rest == ".png" {
                images.push((modified, metadata.len(), entry.path()));
            } else if rest.starts_with('.')
                && rest.ends_with(".tmp")
                && SystemTime::now().duration_since(modified).is_ok_and(|age| age > STALE_AFTER)
            {
                remove(&entry.path());
            }
        }
        // A read does not change the modification time, so it is the download time.
        images.sort();
        let mut total: u64 = images.iter().map(|(_, length, _)| length).sum();
        for (_, length, path) in images {
            if total <= budget {
                break;
            }
            remove(&path);
            total -= length;
        }
    }
}

fn remove(path: &Path) {
    if let Err(e) = fs::remove_file(path)
        && e.kind() != io::ErrorKind::NotFound
    {
        log::warn!("image cache: {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::feed::icon::tests::png;

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    fn cache() -> (tempfile::TempDir, ImageCache) {
        let dir = tempfile::tempdir().unwrap();
        let cache = ImageCache::new(dir.path().join("images"));
        (dir, cache)
    }

    fn files(cache: &ImageCache) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(cache.dir())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn set_age(path: &Path, seconds: u64) {
        let time = SystemTime::now() - Duration::from_secs(seconds);
        File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn the_size_limit_is_200_million_bytes() {
        assert_eq!(ImageCache::new(PathBuf::new()).limit, 200_000_000);
    }

    #[test]
    fn a_stored_file_loads_back_with_its_size() {
        let (_dir, cache) = cache();
        let address = url("https://a.example/x.jpg");
        assert_eq!(cache.lookup(&address), None);

        cache.store(&address, &png(30, 20)).unwrap();

        let found = cache.lookup(&address).unwrap();
        assert_eq!((found.width, found.height), (30, 20));
        assert_eq!(files(&cache), std::slice::from_ref(&found.name));
        assert_eq!(fs::read(cache.dir().join(found.name)).unwrap(), png(30, 20));
    }

    #[test]
    fn the_name_follows_the_address_without_its_user_info_and_fragment() {
        let name = |address| file_name(&url(address));
        let plain = name("https://a.example/x.png?s=1");
        assert_eq!(plain.len(), 68);
        assert!(plain.ends_with(".png"));
        assert_eq!(name("https://a.example/x.png?s=1"), plain);
        assert_eq!(name("https://me:secret@a.example/x.png?s=1#top"), plain);
        assert_ne!(name("https://a.example/x.png?s=2"), plain);
        // The SHA-256 of the address.
        assert_eq!(
            name("https://a.example/"),
            "befde498a45b6c82084a07709548fe6ff7cad85ae6f76a971ad9afaa83f20595.png"
        );
    }

    #[test]
    fn store_works_after_the_folder_was_removed() {
        let (_dir, cache) = cache();
        let address = url("https://a.example/x");
        cache.store(&address, &png(3, 3)).unwrap();
        fs::remove_dir_all(cache.dir()).unwrap();

        cache.store(&address, &png(3, 3)).unwrap();

        assert!(cache.lookup(&address).is_some());
    }

    #[test]
    fn a_temporary_file_is_no_image_and_only_an_old_one_is_pruned() {
        let (_dir, cache) = cache();
        fs::create_dir_all(cache.dir()).unwrap();
        let address = url("https://a.example/x");
        let stem = file_name(&address)[..HASH_LENGTH].to_owned();
        let (old, new) = (format!("{stem}.1-0.tmp"), format!("{stem}.1-1.tmp"));
        for name in [&old, &new] {
            fs::write(cache.dir().join(name), &png(3, 3)[..30]).unwrap();
        }
        set_age(&cache.dir().join(&old), 2 * 3600);
        set_age(&cache.dir().join(&new), 60);
        assert_eq!(cache.lookup(&address), None);

        cache.prune();

        assert_eq!(files(&cache), [new]);
    }

    #[test]
    fn prune_removes_the_oldest_images_first_and_leaves_other_files() {
        let (_dir, mut cache) = cache();
        let addresses: Vec<Url> =
            (0..4).map(|i| url(&format!("https://a.example/{i}"))).collect();
        let size = png(3, 3).len() as u64;
        for (i, address) in addresses.iter().enumerate().take(3) {
            cache.store(address, &png(3, 3)).unwrap();
            set_age(&cache.dir().join(file_name(address)), 100 - i as u64 * 10);
        }
        let foreign = cache.dir().join("notes.txt");
        fs::write(&foreign, vec![0; 10_000]).unwrap();
        set_age(&foreign, 10_000);
        cache.limit = 2 * size;

        cache.prune();

        let kept = |cache: &ImageCache| -> Vec<bool> {
            addresses.iter().map(|a| cache.lookup(a).is_some()).collect()
        };
        assert_eq!(kept(&cache), [false, true, true, false]);

        cache.store(&addresses[3], &png(3, 3)).unwrap();

        assert_eq!(kept(&cache), [false, false, true, true], "a new file makes room");
        assert!(foreign.is_file());
    }

    #[test]
    fn two_caches_on_one_folder_store_one_address_at_once() {
        let (_dir, cache) = cache();
        let address = url("https://a.example/x");
        let images = [png(300, 300), png(900, 900)];
        cache.store(&address, &images[0]).unwrap();
        let path = cache.dir().join(file_name(&address));
        let done = AtomicBool::new(false);

        std::thread::scope(|scope| {
            let writers: Vec<_> = images
                .iter()
                .map(|image| {
                    let (cache, address) = (cache.clone(), address.clone());
                    scope.spawn(move || {
                        for _ in 0..200 {
                            cache.store(&address, image).unwrap();
                        }
                    })
                })
                .collect();
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let read = fs::read(&path).unwrap();
                    assert!(images.contains(&read), "a part of a file: {} bytes", read.len());
                }
            });
            let results: Vec<_> = writers.into_iter().map(|writer| writer.join()).collect();
            done.store(true, Ordering::Relaxed);
            assert!(results.iter().all(Result::is_ok));
        });

        assert_eq!(files(&cache).len(), 1);
    }
}

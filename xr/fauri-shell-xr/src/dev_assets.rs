//! `devassets`: a folder of asset files read before the application's own (on Quest, the APK's)
//! and watched, so changed scenes, meshes and materials show without building the app again.
//! `engine/tools/quest/push-assets.ps1` copies the changed files there; the scenes on screen are
//! spawned again as their files change (`fauri-scene`).
//!
//! The folder is `devassets=<path>`, else on Android `assets` in the app's external files
//! (`/sdcard/Android/data/<package>/files/assets`, which `adb push` can write). Android has no
//! file watcher in Bevy: the folder is polled twice a second.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

use bevy::{
    asset::io::{
        AssetReader, AssetReaderError, AssetSource, AssetSourceBuilder, AssetSourceEvent, AssetSourceId, AssetWatcher, ErasedAssetReader, PathStream, Reader,
        file::FileAssetReader,
    },
    prelude::*,
};

/// How often the folder is looked at.
const POLL: Duration = Duration::from_millis(500);

/// The folder of the `devassets` flag, created if missing; `None` without the flag.
pub(crate) fn folder(flags: &crate::Flags) -> Option<PathBuf> {
    if !flags.has("devassets") {
        return None;
    }
    let dir = flags.value::<String>("devassets").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(default_folder)?;
    std::fs::create_dir_all(&dir).ok()?;
    info!("devassets: files in {} come before the application's", dir.display());
    Some(dir)
}

#[cfg(target_os = "android")]
fn default_folder() -> Option<PathBuf> {
    Some(bevy::android::ANDROID_APP.get()?.external_data_path()?.join("assets"))
}

#[cfg(not(target_os = "android"))]
fn default_folder() -> Option<PathBuf> {
    None
}

/// Makes the default asset source read `dir` first, then `asset_dir` as usual, and watch `dir`.
/// Before the asset plugin is added.
pub(crate) fn register(app: &mut App, dir: PathBuf, asset_dir: String) {
    let mut base = AssetSource::get_default_reader(asset_dir);
    let top = dir.clone();
    let source = AssetSourceBuilder::new(move || Box::new(Overlay { top: FileAssetReader::new(&top), base: base() }))
        .with_watcher(move |sender| Some(Box::new(Poller::start(dir.clone(), sender)) as Box<dyn AssetWatcher>));
    app.register_asset_source(AssetSourceId::Default, source);
}

/// `top`'s files, and `base`'s where `top` has none.
struct Overlay {
    top: FileAssetReader,
    base: Box<dyn ErasedAssetReader>,
}

impl AssetReader for Overlay {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        match AssetReader::read(&self.top, path).await {
            Ok(reader) => Ok(Box::new(reader) as Box<dyn Reader + 'a>),
            Err(AssetReaderError::NotFound(_)) => self.base.read(path).await,
            Err(error) => Err(error),
        }
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        match AssetReader::read_meta(&self.top, path).await {
            Ok(reader) => Ok(Box::new(reader) as Box<dyn Reader + 'a>),
            Err(AssetReaderError::NotFound(_)) => self.base.read_meta(path).await,
            Err(error) => Err(error),
        }
    }

    async fn read_directory<'a>(&'a self, path: &'a Path) -> Result<Box<PathStream>, AssetReaderError> {
        match AssetReader::read_directory(&self.top, path).await {
            Ok(stream) => Ok(stream),
            Err(_) => self.base.read_directory(path).await,
        }
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        if AssetReader::is_directory(&self.top, path).await.unwrap_or(false) {
            return Ok(true);
        }
        self.base.is_directory(path).await
    }
}

/// Polls a folder and tells the asset server which files appeared, changed or went.
struct Poller {
    stop: Arc<AtomicBool>,
}

impl AssetWatcher for Poller {}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Poller {
    fn start(dir: PathBuf, sender: async_channel::Sender<AssetSourceEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("devassets".into())
            .spawn(move || {
                let mut seen = scan(&dir);
                while !stopped.load(Ordering::Relaxed) {
                    std::thread::sleep(POLL);
                    let now = scan(&dir);
                    for event in changes(&seen, &now) {
                        info!("devassets: {event:?}");
                        if sender.send_blocking(event).is_err() {
                            return;
                        }
                    }
                    seen = now;
                }
            })
            .expect("devassets thread");
        Self { stop }
    }
}

/// Every file under `dir` (relative path) with its time and size.
fn scan(dir: &Path) -> HashMap<PathBuf, (SystemTime, u64)> {
    let mut files = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if let Ok(relative) = path.strip_prefix(dir) {
                files.insert(relative.to_path_buf(), (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()));
            }
        }
    }
    files
}

fn changes(before: &HashMap<PathBuf, (SystemTime, u64)>, now: &HashMap<PathBuf, (SystemTime, u64)>) -> Vec<AssetSourceEvent> {
    let mut events = Vec::new();
    for (path, stamp) in now {
        match before.get(path) {
            None => events.push(AssetSourceEvent::AddedAsset(path.clone())),
            Some(old) if old != stamp => events.push(AssetSourceEvent::ModifiedAsset(path.clone())),
            _ => {}
        }
    }
    events.extend(before.keys().filter(|path| !now.contains_key(*path)).map(|path| AssetSourceEvent::RemovedAsset(path.clone())));
    events
}

#[cfg(test)]
mod tests {
    use bevy::tasks::{block_on, futures_lite::AsyncReadExt};

    use super::*;

    fn read(overlay: &Overlay, path: &str) -> String {
        block_on(async {
            let mut reader = AssetReader::read(overlay, Path::new(path)).await.unwrap();
            let mut text = String::new();
            reader.read_to_string(&mut text).await.unwrap();
            text
        })
    }

    #[test]
    fn the_top_folder_comes_first_and_changes_are_seen() {
        let root = std::env::temp_dir().join(format!("fauri-devassets-{}", std::process::id()));
        let (top, base) = (root.join("top"), root.join("base"));
        std::fs::create_dir_all(top.join("scenes")).unwrap();
        std::fs::create_dir_all(base.join("scenes")).unwrap();
        std::fs::write(base.join("scenes/a.bsn"), "base a").unwrap();
        std::fs::write(base.join("scenes/b.bsn"), "base b").unwrap();
        std::fs::write(top.join("scenes/a.bsn"), "top a").unwrap();
        let overlay = Overlay { top: FileAssetReader::new(&top), base: Box::new(FileAssetReader::new(&base)) };
        assert_eq!(read(&overlay, "scenes/a.bsn"), "top a");
        assert_eq!(read(&overlay, "scenes/b.bsn"), "base b");
        assert!(matches!(block_on(AssetReader::read(&overlay, Path::new("scenes/c.bsn"))), Err(AssetReaderError::NotFound(_))));

        let before = scan(&top);
        std::fs::write(top.join("scenes/b.bsn"), "top b").unwrap();
        std::fs::write(top.join("scenes/a.bsn"), "top a, longer").unwrap();
        let events = changes(&before, &scan(&top));
        assert!(events.contains(&AssetSourceEvent::AddedAsset(PathBuf::from("scenes").join("b.bsn"))), "{events:?}");
        assert!(events.contains(&AssetSourceEvent::ModifiedAsset(PathBuf::from("scenes").join("a.bsn"))), "{events:?}");
        assert_eq!(read(&overlay, "scenes/b.bsn"), "top b");
        std::fs::remove_dir_all(&root).ok();
    }
}

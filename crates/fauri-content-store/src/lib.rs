//! Content packs inside a running application: which one is active, getting a newer one from
//! a server (or from the LAN host being joined), serving ours to a LAN guest, switching the
//! [`Content`] resource to a fetched pack and setting aside a pack that failed at run time.
//!
//! A pack is a signed directory (`fauri-content-packs`): tables, art and code such as a wasm
//! module. Only packs signed with the key in [`StoreConfig`] are ever opened, so a server
//! cannot make the application run code or show content that did not come from its publisher.
//!
//! The store only does what it is told: *when* to fetch, serve or switch, and what to show the
//! player meanwhile, is the application's decision. A typical flow:
//!
//! * start-up: [`ContentStore::open`] -> insert the store and the returned [`Content`];
//! * a content server is configured: [`ContentStore::fetch_from`], then [`ContentStore::poll`]
//!   every frame and [`ContentStore::activate`] a pack worth switching to;
//! * hosting a LAN game: [`ContentStore::serve`]; joining one whose content differs:
//!   [`ContentStore::fetch_from_host`];
//! * the active pack's code failed: [`ContentStore::report_broken`], and once switching content
//!   is safe, [`ContentStore::leave_broken`].

mod fetch;
mod log;

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use bevy::prelude::*;
use fauri_assets_core::Content;
use fauri_content_packs::{Cache, Pack, PackId, Progress, PublicKey, Server};

pub use fetch::Fetched;

/// What the application tells the store about itself.
#[derive(Clone, Debug)]
pub struct StoreConfig {
    /// The publisher's public key as hex text (the secret half signs packs).
    pub public_key: String,
    /// What this client can show and run: packs that require a higher level are refused.
    pub level: u32,
    /// The content compiled into the application. Its version is what a downloaded pack must
    /// exceed to be preferred; its tables stand in for those a pack does not carry.
    pub builtin: fn() -> Content,
    /// Files of a pack read into memory when it is opened (see [`Content::file`]).
    pub keep_in_memory: &'static [&'static str],
    /// How long one download may stall before it is given up.
    pub fetch_timeout: Duration,
    /// Downloaded packs kept besides the active one; older ones are deleted.
    pub keep_packs: usize,
    /// TCP port of the pack server a LAN host runs next to its game.
    pub lan_port: u16,
}

#[derive(Resource)]
pub struct ContentStore {
    config: StoreConfig,
    /// Where downloaded packs are kept (`None`: this run keeps none and stays built-in).
    cache: Option<PathBuf>,
    key: PublicKey,
    active: Option<Pack>,
    /// Our pack, offered to LAN guests while we host.
    server: Option<Mutex<Server>>,
    fetch: Option<Mutex<mpsc::Receiver<Fetched>>>,
    progress: Arc<Progress>,
    /// The active pack was set aside: go back to the built-in content when that is safe.
    leave_active: bool,
}

impl ContentStore {
    /// Opens the cache and picks the content to start with: the newest downloaded pack this
    /// client can use, if it is newer than the built-in content, else the built-in content.
    /// Old packs beyond the newest few are deleted.
    ///
    /// Panics when `config.public_key` is not a public key (a build mistake).
    pub fn open(config: StoreConfig, cache: Option<PathBuf>) -> (Self, Content) {
        let started = Instant::now();
        let key = PublicKey::from_hex(config.public_key.trim()).expect("the content public key is a public key");
        let builtin = (config.builtin)();
        let active = cache
            .as_ref()
            .and_then(|root| Cache::new(root.clone()).newest_usable(&key, config.level))
            .filter(|pack| pack.manifest().version > builtin.version());
        let content = match &active {
            Some(pack) => content_of(&config, pack),
            None => builtin,
        };
        info!("content: {:?} v{}", content.name(), content.version());
        let store = Self { config, cache, key, active, server: None, fetch: None, progress: Arc::default(), leave_active: false };
        store.prune();
        info!("content: cache opened in {} ms", started.elapsed().as_millis());
        (store, content)
    }

    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    /// The pack in use (`None`: the built-in content).
    pub fn active(&self) -> Option<&Pack> {
        self.active.as_ref()
    }

    fn prune(&self) {
        if let Some(root) = &self.cache {
            let removed = Cache::new(root.clone()).prune(&self.key, self.config.keep_packs, self.active.as_ref().map(Pack::id));
            if removed > 0 {
                info!("content: removed {removed} old pack(s) from the cache");
            }
        }
    }

    /// Makes a fetched pack the active one and returns its content, to be written into the
    /// [`Content`] resource (which reloads everything built from it). Stops serving the old pack.
    pub fn activate(&mut self, pack: Pack) -> Content {
        let content = content_of(&self.config, &pack);
        info!("content: switching to {:?} v{}", content.name(), content.version());
        self.active = Some(pack);
        self.server = None;
        self.prune();
        content
    }

    /// Goes back to the built-in content and returns it, for the [`Content`] resource.
    pub fn use_builtin(&mut self) -> Content {
        info!("content: switching to the built-in content");
        self.active = None;
        self.server = None;
        (self.config.builtin)()
    }

    /// While hosting a LAN game: offer our pack on [`StoreConfig::lan_port`], so a guest with
    /// other content can get it from us. Nothing to do with the built-in content or when
    /// already serving.
    pub fn serve(&mut self) {
        let (None, Some(pack)) = (&self.server, &self.active) else {
            return;
        };
        let addr = SocketAddr::from(([0, 0, 0, 0], self.config.lan_port));
        match Server::start_with_log(addr, pack.dir(), log::served) {
            Ok(server) => self.server = Some(Mutex::new(server)),
            Err(error) => warn!("cannot offer the content pack to guests: {error}"),
        }
    }

    /// Sets the pack in directory `dir` (its short id) aside for good: it is deleted and never
    /// used or downloaded again on this device. True when it was the active one.
    pub fn set_aside(&mut self, dir: &str, reason: &str) -> bool {
        let Some(root) = &self.cache else {
            return false;
        };
        let cache = Cache::new(root.clone());
        let id = self.active.as_ref().map(Pack::id).filter(|id| id.short() == dir).or_else(|| find_by_dir(&cache, &self.key, dir));
        let Some(id) = id else {
            return false;
        };
        warn!("content: setting pack {dir} aside: {reason}");
        if let Err(error) = cache.mark_broken(&id, reason) {
            warn!("content: could not record the broken pack: {error}");
        }
        self.active.as_ref().is_some_and(|pack| pack.id() == id)
    }

    /// Something of pack `dir` failed at run time (e.g. its code module): the pack is set aside,
    /// and when the content in use came from it, the store waits to go back to the built-in
    /// content (see [`Self::must_leave`] / [`Self::leave_broken`]).
    pub fn report_broken(&mut self, dir: &str, reason: &str, in_use: &Content) {
        if self.set_aside(dir, reason) || in_use.pack_dir() == Some(dir) {
            self.leave_active = true;
        }
    }

    /// The content in use came from a pack set aside and should be left once that is safe.
    pub fn must_leave(&self) -> bool {
        self.leave_active
    }

    /// Leaves a pack set aside: the built-in content, for the [`Content`] resource.
    pub fn leave_broken(&mut self) -> Content {
        self.leave_active = false;
        self.use_builtin()
    }
}

/// The content of a verified pack: tables it does not carry stay as built in, and the files
/// of [`StoreConfig::keep_in_memory`] are read right away.
fn content_of(config: &StoreConfig, pack: &Pack) -> Content {
    let manifest = pack.manifest();
    let files: Vec<String> = manifest.files.iter().map(|file| file.path.clone()).collect();
    let base = (config.builtin)();
    let dir = pack.id().short();
    Content::from_pack(&base, &manifest.name, manifest.version, &dir, &files, config.keep_in_memory, |path| pack.read(path).ok())
}

fn find_by_dir(cache: &Cache, key: &PublicKey, dir: &str) -> Option<PackId> {
    cache.installed(key).into_iter().map(|pack| pack.id()).find(|id| id.short() == dir)
}

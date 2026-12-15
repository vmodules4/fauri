//! Downloads in the background: one at a time, progress readable every frame, the outcome
//! handed out once by [`ContentStore::poll`].

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

use fauri_content_packs::{Cache, Fetch, Pack, Source};

use crate::{ContentStore, log};

/// A pack arrived (`Some`), the server has nothing newer (`None`), or why it failed.
pub type Fetched = Result<Option<Pack>, fauri_content_packs::Error>;

impl ContentStore {
    /// A download is running.
    pub fn fetching(&self) -> bool {
        self.fetch.is_some()
    }

    /// How far the running download got (0..=1); `None` before the size is known or when
    /// nothing is being downloaded.
    pub fn progress(&self) -> Option<f32> {
        self.fetch.as_ref().and(self.progress.fraction())
    }

    /// Asks `source` for its pack, in the background; the answer comes out of [`Self::poll`].
    /// Does nothing when this run keeps no cache.
    pub fn fetch_from(&mut self, source: Source) {
        let Some(root) = self.cache.clone() else {
            return;
        };
        let (key, have) = (self.key.clone(), self.active.as_ref().map(Pack::id));
        let (level, timeout) = (self.config.level, self.config.fetch_timeout);
        let (sender, receiver) = mpsc::channel();
        self.progress = Arc::default();
        let progress = self.progress.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let request = Fetch { key: &key, have, level, timeout, progress: Some(&*progress) };
            let result = fauri_content_packs::fetch_from(&source, &Cache::new(root), &request);
            log::fetched(&source, &result, &progress, started.elapsed());
            let _ = sender.send(result);
        });
        self.fetch = Some(Mutex::new(receiver));
    }

    /// The pack server of a LAN host lives next to its game, on [`crate::StoreConfig::lan_port`].
    pub fn fetch_from_host(&mut self, host: SocketAddr) {
        self.fetch_from(Source::Tcp(SocketAddr::new(host.ip(), self.config.lan_port)));
    }

    /// The outcome of the running fetch, once.
    pub fn poll(&mut self) -> Option<Fetched> {
        let result = self.fetch.as_ref()?.lock().ok()?.try_recv();
        match result {
            Ok(fetched) => {
                self.fetch = None;
                Some(fetched)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.fetch = None;
                Some(Err(fauri_content_packs::Error::Protocol("the download stopped".into())))
            }
        }
    }
}

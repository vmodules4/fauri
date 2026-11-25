//! How far a download got, readable from another thread (a loading bar).

use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};

/// Bytes of pack files received so far and how many are coming. Files already in the cache
/// are copied locally and count for neither.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    /// 0 until the pack's manifest has arrived and the missing files are known.
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// 0.0 ..= 1.0; `None` while the total is not known yet (or nothing has to be downloaded).
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total();
        (total > 0).then(|| (self.done() as f64 / total as f64).min(1.0) as f32)
    }

    pub(crate) fn start(&self, total: u64) {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }
}

/// A reader that adds what passes through it to a [`Progress`].
pub(crate) struct Counted<'a, R> {
    pub inner: R,
    pub progress: Option<&'a Progress>,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let got = self.inner.read(buffer)?;
        if let Some(progress) = self.progress {
            progress.done.fetch_add(got as u64, Ordering::Relaxed);
        }
        Ok(got)
    }
}

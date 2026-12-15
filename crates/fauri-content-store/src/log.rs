//! One log line per download and per guest served.

use std::time::Duration;

use bevy::prelude::*;
use fauri_content_packs::{ClientLog, Pack, Progress, Served, Source};

/// From where, what came, how much of it travelled and how long it took.
pub(crate) fn fetched(source: &Source, result: &Result<Option<Pack>, fauri_content_packs::Error>, progress: &Progress, took: Duration) {
    let ms = took.as_millis();
    match result {
        Ok(Some(pack)) => {
            let manifest = pack.manifest();
            let size: u64 = manifest.files.iter().map(|file| file.size).sum();
            info!(
                "content: got {:?} v{} from {source}: {} files, {} KB, {} KB of it downloaded (the rest was cached), signature checked, in {ms} ms",
                manifest.name,
                manifest.version,
                manifest.files.len(),
                size.div_ceil(1024),
                progress.done().div_ceil(1024),
            );
        }
        Ok(None) => info!("content: {source} has nothing newer ({ms} ms)"),
        Err(error) => warn!("content: download from {source} failed after {ms} ms: {error}"),
    }
}

/// The host's side of a guest's download.
pub(crate) fn served(client: &ClientLog) {
    match &client.result {
        Ok(Served::Sent { files, bytes }) => info!(
            "content: sent our pack to {}: manifest + {files} files, {} KB (it had the rest)",
            client.peer,
            bytes.div_ceil(1024)
        ),
        Ok(Served::UpToDate) => info!("content: {} already has our pack", client.peer),
        Err(error) => warn!("content: sending our pack to {} failed: {error}", client.peer),
    }
}

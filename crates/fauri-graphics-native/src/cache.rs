//! Pipelines compiled on an earlier run, kept in a file the platform chooses
//! (`NativeRenderSettings::pipeline_cache`): creating the pass's pipelines from scratch costs
//! ~180 ms on the Quest, ~85 ms on a desktop GPU, spread over the first frames.
//! The driver checks the data's header and starts empty if it came from another driver.

use std::path::PathBuf;

use ash::vk;
use bevy::log::{info, warn};

pub struct PipelineCache {
    pub raw: vk::PipelineCache,
    path: Option<PathBuf>,
    /// Bytes last written: saved again only when it grew.
    saved: usize,
}

impl PipelineCache {
    pub fn new(device: &ash::Device, path: Option<PathBuf>) -> Self {
        let data = path.as_ref().and_then(|path| std::fs::read(path).ok()).unwrap_or_default();
        let info = vk::PipelineCacheCreateInfo::default().initial_data(&data);
        let raw = unsafe { device.create_pipeline_cache(&info, None) }
            .or_else(|_| unsafe { device.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None) })
            .expect("pipeline cache");
        if !data.is_empty() {
            info!("native renderer: pipeline cache loaded ({} KB)", data.len() / 1024);
        }
        Self { raw, path, saved: data.len() }
    }

    /// Writes the cache if pipelines were added since the last save.
    pub fn save(&mut self, device: &ash::Device) {
        let Some(path) = &self.path else { return };
        let Ok(data) = (unsafe { device.get_pipeline_cache_data(self.raw) }) else { return };
        if data.len() <= self.saved {
            return;
        }
        match std::fs::write(path, &data) {
            Ok(()) => {
                info!("native renderer: pipeline cache saved ({} KB)", data.len() / 1024);
                self.saved = data.len();
            }
            Err(error) => warn!("native renderer: pipeline cache not saved: {error}"),
        }
    }
}

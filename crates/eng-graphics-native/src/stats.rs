//! What the renderer reports about itself: start-up costs and GPU memory once the first
//! pipelines exist (frame 300), its CPU time per frame (`log_cpu_time`), and when the pipeline
//! cache is saved.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bevy::log::info;
use bevy::render::renderer::RenderDevice;

use crate::cache::PipelineCache;
use crate::gpu::Gpu;
use crate::spirv::{COMPILE_MICROS, PIPELINE_MICROS};

/// Frames per CPU-time report (5 seconds at 72 Hz).
const REPORT_FRAMES: u64 = 360;
/// Start-up is over: the pipelines of the first screens exist.
const STARTUP_FRAMES: u64 = 300;
/// Pipelines made later are saved once a minute.
const SAVE_FRAMES: u64 = 4320;

#[derive(Default)]
pub struct Stats {
    frames: u64,
    /// CPU time of the frames since the last report.
    cpu: Duration,
}

impl Stats {
    pub fn end_frame(&mut self, started: Instant, log_cpu_time: bool, gpu: &Gpu, device: &RenderDevice, cache: &mut PipelineCache) {
        self.frames += 1;
        self.cpu += started.elapsed();
        if self.frames.is_multiple_of(REPORT_FRAMES) {
            if log_cpu_time {
                info!("cputime: native renderer {:.2} ms per frame", self.cpu.as_secs_f64() * 1000.0 / REPORT_FRAMES as f64);
            }
            self.cpu = Duration::ZERO;
        }
        if self.frames == STARTUP_FRAMES {
            startup(gpu, device);
        }
        if self.frames == STARTUP_FRAMES || self.frames.is_multiple_of(SAVE_FRAMES) {
            cache.save(&gpu.device);
        }
    }
}

fn startup(gpu: &Gpu, device: &RenderDevice) {
    let ms = |counter: &AtomicU64| counter.load(Ordering::Relaxed) as f64 / 1000.0;
    info!("native renderer: shaders compiled in {:.1} ms, pipelines created in {:.1} ms", ms(&COMPILE_MICROS), ms(&PIPELINE_MICROS));
    let mb = |bytes: u64| bytes as f64 / 1048576.0;
    let report = gpu.allocator.generate_report();
    info!(
        "native renderer: GPU memory {:.1} MB used of {:.1} MB reserved in {} blocks",
        mb(report.total_allocated_bytes),
        mb(report.total_capacity_bytes),
        report.blocks.len()
    );
    if let Some(report) = device.wgpu_device().generate_allocator_report() {
        info!(
            "wgpu GPU memory: {:.1} MB used of {:.1} MB reserved in {} blocks",
            mb(report.total_allocated_bytes),
            mb(report.total_reserved_bytes),
            report.blocks.len()
        );
    }
}

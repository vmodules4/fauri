//! `--perf`: measurements printed to the log.
//!
//! * `startup:` lines - milliseconds from `main` to each milestone;
//! * `switch:` lines - a screen change: request -> entered, then the next frames (hitches);
//! * `perf` lines - once a second: frame times, allocations per frame, live heap.

use std::{marker::PhantomData, sync::atomic::Ordering::Relaxed, time::Instant};

use bevy::prelude::*;
use fauri_app_screens::{ScreenState, ScreenSwitch};
use fauri_assets_core::AssetSetsStatus;

use crate::alloc::{ALLOCATED_BYTES, ALLOCATIONS, live_mb, since_start_ms};

/// The measurements, for an app whose screens are the state `S`.
pub struct PerfPlugin<S>(PhantomData<S>);

impl<S> Default for PerfPlugin<S> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<S: ScreenState> Plugin for PerfPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_resource::<Perf<S>>().add_systems(Last, measure::<S>);
        // Where the first frames spend their time: a stamp at the start of each schedule.
        app.init_resource::<Stamps>();
        let stamp = |name: &'static str| {
            move |mut stamps: ResMut<Stamps>| {
                if stamps.frames < 6 {
                    stamps.line.push_str(&format!(" {name} {:.0}", since_start_ms()));
                }
            }
        };
        app.add_systems(First, stamp("first"))
            .add_systems(PreUpdate, stamp("pre"))
            .add_systems(StateTransition, stamp("state"))
            .add_systems(Update, stamp("update"))
            .add_systems(PostUpdate, stamp("post"))
            .add_systems(Last, (stamp("last"), flush_stamps).chain());
    }
}

#[derive(Resource)]
struct Perf<S: ScreenState> {
    frame: u64,
    assets_loaded_at: Option<u64>,
    switch: Option<(S, Instant, u64, f32)>,
    entered: Option<(S, Vec<f32>)>,
    window_time: f32,
    window_frames: u32,
    window_max: f32,
    window_allocations: u64,
    window_bytes: u64,
}

impl<S: ScreenState> Default for Perf<S> {
    fn default() -> Self {
        Self { frame: 0, assets_loaded_at: None, switch: None, entered: None, window_time: 0.0, window_frames: 0, window_max: 0.0, window_allocations: 0, window_bytes: 0 }
    }
}

fn measure<S: ScreenState>(
    time: Res<Time<Real>>,
    screen: Res<State<S>>,
    switch: Res<ScreenSwitch<S>>,
    status: Option<Res<AssetSetsStatus>>,
    mut perf: ResMut<Perf<S>>,
) {
    let perf = &mut *perf;
    perf.frame += 1;
    let frame_ms = time.delta_secs() * 1000.0;
    let allocations = ALLOCATIONS.load(Relaxed);
    let bytes = ALLOCATED_BYTES.load(Relaxed);

    // --- startup ---------------------------------------------------------------------------
    if perf.frame == 1 {
        info!("startup: first frame at {:.0} ms, heap {:.1} MB, {allocations} allocations so far", since_start_ms(), live_mb());
        perf.window_allocations = allocations;
        perf.window_bytes = bytes;
    }
    if perf.assets_loaded_at.is_none() && status.is_some_and(|status| status.pending == 0) {
        perf.assets_loaded_at = Some(perf.frame);
        info!("startup: menu assets loaded at {:.0} ms (frame {}), heap {:.1} MB", since_start_ms(), perf.frame, live_mb());
    }
    // Two more frames: the GPU upload and the first draw with everything in place.
    if perf.assets_loaded_at.is_some_and(|at| perf.frame == at + 2) {
        info!("startup: menu fully on screen at {:.0} ms", since_start_ms());
    }

    // --- screen switches -------------------------------------------------------------------
    if let (Some(target), None) = (switch.target(), &perf.switch) {
        perf.switch = Some((target, Instant::now(), allocations, live_mb()));
    }
    if screen.is_changed()
        && let Some((target, at, allocations_before, heap_before)) = perf.switch.take()
    {
        info!(
            "switch: -> {target:?} entered {:.0} ms after the request; {} allocations, heap {heap_before:.1} -> {:.1} MB",
            at.elapsed().as_secs_f32() * 1000.0,
            allocations - allocations_before,
            live_mb(),
        );
        perf.entered = Some((target, Vec::new()));
    } else if let Some((target, frames)) = &mut perf.entered {
        frames.push(frame_ms);
        if frames.len() == 6 {
            info!("switch: first frames on {target:?}: {frames:.1?} ms, heap {:.1} MB", live_mb());
            perf.entered = None;
        }
    }

    // --- steady state ----------------------------------------------------------------------
    perf.window_time += time.delta_secs();
    perf.window_frames += 1;
    perf.window_max = perf.window_max.max(frame_ms);
    if perf.window_time >= 1.0 {
        let frames = perf.window_frames as f32;
        info!(
            "perf {:?}: {:.0} fps, frame avg {:.2} / max {:.1} ms, {:.0} allocations and {:.1} KB per frame, heap {:.1} MB",
            screen.get(),
            frames / perf.window_time,
            perf.window_time * 1000.0 / frames,
            perf.window_max,
            (allocations - perf.window_allocations) as f32 / frames,
            (bytes - perf.window_bytes) as f32 / frames / 1024.0,
            live_mb(),
        );
        perf.window_time = 0.0;
        perf.window_frames = 0;
        perf.window_max = 0.0;
        perf.window_allocations = allocations;
        perf.window_bytes = bytes;
    }
}

#[derive(Resource, Default)]
struct Stamps {
    frames: u32,
    line: String,
}

fn flush_stamps(mut stamps: ResMut<Stamps>) {
    if stamps.frames < 6 {
        stamps.frames += 1;
        info!("startup: frame {} schedules at ms:{}", stamps.frames, stamps.line);
        stamps.line.clear();
    }
}

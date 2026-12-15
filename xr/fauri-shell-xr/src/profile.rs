//! `cputime`: where the CPU time of a frame goes. A marker at the end of the main world and one
//! in each of Bevy's render sets (they run in this order) stamp the time; the gaps between them
//! are averaged and logged every 5 seconds. A set's gap is approximate: its marker runs
//! somewhere among the set's systems.

use std::sync::Mutex;
use std::time::Instant;

use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSystems};

const FRAMES: u32 = 360;

struct Profile {
    last: Option<Instant>,
    /// Seconds per gap, summed over the frames since the last report.
    sums: Vec<f64>,
    frames: u32,
}

static PROFILE: Mutex<Profile> = Mutex::new(Profile { last: None, sums: Vec::new(), frames: 0 });

/// (name of the gap that ends at this marker, the set the marker runs in).
fn sets() -> Vec<(&'static str, RenderSystems)> {
    use RenderSystems as S;
    vec![
        ("extract", S::ExtractCommands),
        ("prepare assets", S::PrepareAssets),
        ("prepare meshes", S::PrepareMeshes),
        ("create views", S::CreateViews),
        ("specialize", S::Specialize),
        ("prepare views", S::PrepareViews),
        ("queue", S::Queue),
        ("phase sort", S::PhaseSort),
        ("prepare", S::Prepare),
        ("render (graph, XR, native)", S::Render),
        ("cleanup", S::Cleanup),
    ]
}

fn mark(index: usize, report: bool) {
    let now = Instant::now();
    let mut profile = PROFILE.lock().unwrap();
    let count = sets().len();
    if profile.sums.len() != count {
        profile.sums = vec![0.0; count];
    }
    if index == usize::MAX {
        // The main world's end: the extract gap starts here.
        profile.last = Some(now);
        return;
    }
    if let Some(last) = profile.last {
        profile.sums[index] += (now - last).as_secs_f64();
    }
    profile.last = Some(now);
    if report {
        profile.frames += 1;
        if profile.frames == FRAMES {
            let lines: Vec<String> = sets()
                .iter()
                .zip(&profile.sums)
                .map(|((name, _), sum)| format!("{name} {:.2}", sum * 1000.0 / FRAMES as f64))
                .collect();
            info!("cputime: render world ms per frame: {}", lines.join(", "));
            profile.sums = vec![0.0; count];
            profile.frames = 0;
        }
    }
}

pub fn add(app: &mut App) {
    app.add_systems(Last, || mark(usize::MAX, false));
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    let sets = sets();
    let last = sets.len() - 1;
    for (index, (_, set)) in sets.into_iter().enumerate() {
        render.add_systems(Render, (move || mark(index, index == last)).in_set(set));
    }
}

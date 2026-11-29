//! `--profile`: where a frame's CPU time goes, per stage of Bevy's main schedule and the render
//! world's `Render` schedule, averaged and logged every 2 s.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use bevy::app::MainScheduleOrder;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSystems};

/// Marks, in frame order: before `First`, after `PreUpdate`, after `Update`, after `PostUpdate`,
/// after `Last`.
const STAGES: [&str; 4] = ["First+PreUpdate", "Update", "PostUpdate", "Last"];

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Mark(usize);

struct Totals {
    last: [Option<Instant>; 5],
    stages: [Duration; 4],
    /// From the end of `Last` to the next frame's `First`: extraction, winit, waiting.
    between: Duration,
    render: Duration,
    render_start: Option<Instant>,
    frames: u32,
    renders: u32,
    since: Option<Instant>,
}

static TOTALS: Mutex<Totals> = Mutex::new(Totals {
    last: [None; 5],
    stages: [Duration::ZERO; 4],
    between: Duration::ZERO,
    render: Duration::ZERO,
    render_start: None,
    frames: 0,
    renders: 0,
    since: None,
});

fn mark(index: usize) -> impl FnMut() {
    move || {
        let now = Instant::now();
        let mut t = TOTALS.lock().unwrap();
        if index == 0 {
            if let Some(end) = t.last[4] {
                t.between += now - end;
            }
            t.frames += 1;
            report(&mut t, now);
        } else if let Some(start) = t.last[index - 1] {
            t.stages[index - 1] += now - start;
        }
        t.last[index] = Some(now);
    }
}

fn report(t: &mut Totals, now: Instant) {
    let since = *t.since.get_or_insert(now);
    if now - since < Duration::from_secs(2) || t.frames == 0 {
        return;
    }
    let ms = |total: Duration, n: u32| total.as_secs_f64() * 1000.0 / f64::from(n.max(1));
    let stages: Vec<String> = STAGES.iter().zip(t.stages).map(|(name, d)| format!("{name} {:.2}", ms(d, t.frames))).collect();
    info!("profile ms/frame: {}, between frames {:.2}, render world {:.2}", stages.join(", "), ms(t.between, t.frames), ms(t.render, t.renders));
    let last = t.last;
    *t = Totals { last, stages: [Duration::ZERO; 4], between: Duration::ZERO, render: Duration::ZERO, render_start: None, frames: 0, renders: 0, since: Some(now) };
}

pub fn plugin(app: &mut App) {
    let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
    order.insert_before(First, Mark(0));
    order.insert_after(PreUpdate, Mark(1));
    order.insert_after(Update, Mark(2));
    order.insert_after(PostUpdate, Mark(3));
    order.insert_after(Last, Mark(4));
    for index in 0..5 {
        app.add_systems(Mark(index), mark(index));
    }
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    render.add_systems(
        Render,
        (
            (|| TOTALS.lock().unwrap().render_start = Some(Instant::now())).in_set(RenderSystems::ExtractCommands),
            (|| {
                let mut t = TOTALS.lock().unwrap();
                if let Some(start) = t.render_start.take() {
                    t.render += start.elapsed();
                    t.renders += 1;
                }
            })
            .in_set(RenderSystems::PostCleanup),
        ),
    );
}

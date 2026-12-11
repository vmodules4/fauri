//! The toolbar: the open file's viewpoints (1-9), the switches (each with its key), the renderer
//! (F9 starts the editor again with the other one) and the status: what is open, how many times
//! it was reloaded, what failed to load, the camera's speed.

use bevy::prelude::*;

use super::{ACCENT, Row, Slot, fill};
use crate::{Act, EditorToggles, Native, Viewpoint, fly, open::Opened};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, (build, status));
}

/// A key as the toolbar names it: `KeyL` as `L`, `Digit1` as `1`.
fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit")).unwrap_or(&name).to_owned()
}

fn build(
    mut commands: Commands,
    toggles: Res<EditorToggles>,
    native: Res<Native>,
    points: Query<(&Viewpoint, &GlobalTransform)>,
    slots: Query<(Entity, &Slot)>,
    mut built: Local<[Option<Vec<Row>>; 2]>,
) {
    let views: Vec<Row> = fly::viewpoints(&points).into_iter().enumerate().map(|(index, (name, _))| Row::new(format!("{} {name}", index + 1), Act::View(index))).collect();
    let mut switches: Vec<Row> = toggles
        .0
        .iter()
        .enumerate()
        .map(|(index, toggle)| Row { color: if toggle.on { ACCENT } else { super::DIM }, ..Row::new(format!("{} [{}]", toggle.label, key_name(toggle.key)), Act::Toggle(index)) })
        .collect();
    switches.push(Row::new(format!("Renderer: {} [F9]", if native.0 { "native" } else { "Bevy" }), Act::Renderer));
    for (index, (slot, rows)) in [(Slot::Views, views), (Slot::Switches, switches)].into_iter().enumerate() {
        if built[index].as_ref() != Some(&rows) && fill(&mut commands, &slots, slot, &rows) {
            built[index] = Some(rows);
        }
    }
}

fn status(opened: Res<Opened>, fly: Res<fly::Fly>, mut shown: Local<String>, mut lines: Query<(&Slot, &mut Text)>) {
    let what = match (&opened.path, &opened.error, opened.spawns) {
        (None, _, _) => "Nothing open: pick a file in Project".to_owned(),
        (Some(path), Some(error), _) => format!("{path}: NOT LOADED: {error}"),
        (Some(path), None, 0) => format!("{path}: loading..."),
        (Some(path), None, 1) => path.clone(),
        (Some(path), None, spawns) => format!("{path}: reloaded {} time(s)", spawns - 1),
    };
    let line = format!("{what}   |   speed {:.2} m/s", fly.speed);
    if *shown != line {
        shown.clone_from(&line);
        for (slot, mut text) in &mut lines {
            if *slot == Slot::Status {
                text.0.clone_from(&line);
            }
        }
    }
}

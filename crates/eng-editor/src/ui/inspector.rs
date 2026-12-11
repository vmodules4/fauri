//! The Inspector panel: the selected entity as `inspect` reads it, every frame; the panel is
//! built again only when something it shows changed. Components the editor does not know are
//! marked: they come from the file and are not applied.

use bevy::prelude::*;

use super::inspect::{Inspected, inspect};
use super::{ACCENT, DIM, HEADER, Slot, TEXT, label};
use crate::Selected;

#[derive(Resource, Default)]
struct Shown(Option<Inspected>);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shown>().add_systems(Update, (read, build).chain());
}

fn read(world: &mut World) {
    let selected = world.resource::<Selected>().0;
    let inspected = selected.and_then(|entity| inspect(world, entity));
    let mut shown = world.resource_mut::<Shown>();
    if shown.0 != inspected {
        shown.0 = inspected;
    }
}

fn build(mut commands: Commands, shown: Res<Shown>, slots: Query<(Entity, &Slot)>) {
    if !shown.is_changed() {
        return;
    }
    let Some((slot, _)) = slots.iter().find(|(_, slot)| **slot == Slot::Inspector) else { return };
    commands.entity(slot).despawn_related::<Children>().with_children(|panel| {
        let Some(inspected) = &shown.0 else {
            panel.spawn(label("Nothing selected: click an object or a Hierarchy row", 12.0, DIM));
            return;
        };
        panel.spawn((label(inspected.title.clone(), 15.0, ACCENT), Node { margin: UiRect::bottom(Val::Px(6.0)), ..default() }));
        for section in &inspected.sections {
            let title = if section.unknown { format!("{}  (from the file, not applied)", section.title) } else { section.title.clone() };
            let header = Node { padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)), margin: UiRect::top(Val::Px(4.0)), ..default() };
            panel.spawn((header, BackgroundColor(HEADER))).with_child(label(title, 13.0, if section.unknown { DIM } else { TEXT }));
            for (name, value) in &section.fields {
                panel.spawn(Node { padding: UiRect::left(Val::Px(8.0)), column_gap: Val::Px(6.0), ..default() }).with_children(|line| {
                    line.spawn((label(name.clone(), 12.0, DIM), Node { width: Val::Px(110.0), flex_shrink: 0.0, ..default() }));
                    line.spawn((label(value.clone(), 12.0, TEXT), Node { flex_grow: 1.0, flex_shrink: 1.0, min_width: Val::Px(0.0), ..default() }));
                });
            }
        }
    });
}

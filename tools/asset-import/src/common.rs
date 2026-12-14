//! What both importers (Unity's `unity/`, Blender's `blender/`) share besides the writer
//! (`writer.rs`) and the files a source makes (`outputs.rs`): the report of a run, a material
//! as a scene names it, and a tree's entities in order.

use std::collections::BTreeMap;

use bevy::prelude::*;

#[derive(Default)]
pub struct Report {
    pub scenes: usize,
    pub entities: usize,
    pub materials: usize,
    pub clips: usize,
    pub skipped: Vec<String>,
    pub notes: Vec<String>,
    /// Component types left out, with how many.
    pub ignored: BTreeMap<String, usize>,
}

/// A converted material, as an entity's mesh names it.
#[derive(Clone)]
pub enum MaterialRef {
    Standard(Handle<StandardMaterial>),
    /// The game's material type and its file.
    Custom(String, String),
}

/// The entities below `root`, depth first, in their children's order.
pub fn collect_descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut stack: Vec<Entity> = world.get::<Children>(root).map(|c| c.iter().rev().collect()).unwrap_or_default();
    while let Some(entity) = stack.pop() {
        out.push(entity);
        stack.extend(world.get::<Children>(entity).map(|c| c.iter().rev().collect::<Vec<_>>()).unwrap_or_default());
    }
    out
}

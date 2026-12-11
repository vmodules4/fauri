//! The Hierarchy: the open file's entities by name, as the scene nests them. A click selects
//! one; the mark before a name folds its children. Selecting in the 3D view unfolds the way to
//! the selected entity and scrolls to it. Entities without a name (what the engine adds to
//! draw, such as outline lines) are left out, their named children shown in their place.
//!
//! What is unfolded is kept by the names' path, so a reloaded file stays unfolded as it was.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use super::{ROW, Row, Slot, fill};
use crate::{Act, Selected, open::Opened};

/// The unfolded entities' paths, and the file they were unfolded in (its top entities are
/// unfolded once it has them).
#[derive(Resource, Default)]
struct Unfolded {
    paths: HashSet<String>,
    file: Option<Entity>,
    seeded: bool,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Unfolded>().add_systems(Update, (fold, build).chain());
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Tree<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    names: Query<'w, 's, &'static Name>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl Tree<'_, '_> {
    fn has_named_below(&self, entity: Entity) -> bool {
        self.children.iter_descendants(entity).any(|below| self.names.contains(below))
    }

    /// The names from below `root` down to `entity`, joined by `/`.
    pub fn path(&self, entity: Entity, root: Entity) -> String {
        let mut names: Vec<&str> = std::iter::once(entity)
            .chain(self.parents.iter_ancestors(entity).take_while(|ancestor| *ancestor != root))
            .filter_map(|entity| self.names.get(entity).ok().map(Name::as_str))
            .collect();
        names.reverse();
        names.join("/")
    }

    /// The scene below `entity` as rows, depth first.
    fn rows(&self, entity: Entity, prefix: &str, depth: usize, unfolded: &HashSet<String>, selected: Option<Entity>, rows: &mut Vec<Row>) {
        for &child in self.children.get(entity).map(|children| &children[..]).unwrap_or_default() {
            let Ok(name) = self.names.get(child) else {
                self.rows(child, prefix, depth, unfolded, selected, rows);
                continue;
            };
            let path = if prefix.is_empty() { name.as_str().to_owned() } else { format!("{prefix}/{name}") };
            let open = unfolded.contains(&path);
            let fold = self.has_named_below(child).then_some((open, Act::Expand(child)));
            rows.push(Row { indent: depth as f32 * 12.0, selected: selected == Some(child), fold, ..Row::new(name.as_str(), Act::Select(Some(child))) });
            if open {
                self.rows(child, &path, depth + 1, unfolded, selected, rows);
            }
        }
    }
}

fn fold(mut acts: MessageReader<Act>, opened: Res<Opened>, tree: Tree, mut unfolded: ResMut<Unfolded>) {
    let Some(root) = opened.root else { return };
    for act in acts.read() {
        if let Act::Expand(entity) = act {
            let path = tree.path(*entity, root);
            if !unfolded.paths.remove(&path) {
                unfolded.paths.insert(path);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    opened: Res<Opened>,
    selected: Res<Selected>,
    mut unfolded: ResMut<Unfolded>,
    tree: Tree,
    slots: Query<(Entity, &Slot)>,
    mut lists: Query<(&Slot, &mut ScrollPosition)>,
    mut built: Local<Option<Vec<Row>>>,
) {
    let Some(root) = opened.root else { return };
    if unfolded.file != Some(root) {
        *unfolded = Unfolded { file: Some(root), ..default() };
    }
    let top: Vec<Entity> = tree.children.get(root).map(|children| children.to_vec()).unwrap_or_default();
    if !unfolded.seeded && !top.is_empty() {
        let paths: Vec<String> = top.iter().map(|entity| tree.path(*entity, root)).collect();
        unfolded.paths.extend(paths);
        unfolded.seeded = true;
    }
    let reveal = selected.is_changed().then_some(selected.0).flatten();
    if let Some(entity) = reveal {
        let ancestors: Vec<String> = tree.parents.iter_ancestors(entity).take_while(|ancestor| *ancestor != root).map(|ancestor| tree.path(ancestor, root)).collect();
        unfolded.paths.extend(ancestors);
    }
    let mut rows = Vec::new();
    tree.rows(root, "", 0, &unfolded.paths, selected.0, &mut rows);
    if built.as_ref() != Some(&rows) && fill(&mut commands, &slots, Slot::Hierarchy, &rows) {
        *built = Some(rows.clone());
    }
    let Some(entity) = reveal else { return };
    let Some(index) = rows.iter().position(|row| row.act == Act::Select(Some(entity))) else { return };
    for (slot, mut position) in &mut lists {
        if *slot == Slot::Hierarchy {
            position.0.y = (index as f32 * ROW - 6.0 * ROW).max(0.0);
        }
    }
}

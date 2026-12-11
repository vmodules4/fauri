//! The Project panel: the project's scene and prefab files by folder; a click on a folder folds
//! it, on a file opens it (highlighted while open).

use bevy::prelude::*;

use super::{DIM, Row, Slot, fill};
use crate::{Act, files::{self, ViewerFiles}, open::Opened};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, build);
}

fn build(mut commands: Commands, files: Res<ViewerFiles>, opened: Res<Opened>, slots: Query<(Entity, &Slot)>, mut built: Local<Option<Vec<Row>>>) {
    let open = opened.path.as_deref();
    let rows: Vec<Row> = files::rows(&files.entries, &files.folded)
        .into_iter()
        .map(|row| match row {
            files::Row::Folder { folder, open: unfolded, files } => Row {
                fold: Some((unfolded, Act::Fold(folder.clone()))),
                color: DIM,
                ..Row::new(format!("{folder}  ({files})"), Act::Fold(folder))
            },
            files::Row::File { path, name } => Row { indent: 14.0, selected: Some(path.as_str()) == open, ..Row::new(name, Act::Open(path)) },
        })
        .collect();
    if built.as_ref() != Some(&rows) && fill(&mut commands, &slots, Slot::Files, &rows) {
        *built = Some(rows);
    }
}

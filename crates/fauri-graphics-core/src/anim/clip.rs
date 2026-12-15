//! The clips of the active content, by name.

use std::collections::HashMap;

use bevy::prelude::*;
use fauri_assets_core::Content;

use super::track::ClipData;

/// A clip of [`Clips`].
pub type ClipId = usize;

/// The clip table of the active content (`name -> clip`).
#[derive(Resource, Default)]
pub struct Clips {
    clips: Vec<ClipData>,
    by_name: HashMap<String, ClipId>,
    /// Name of the content table the clips come from.
    table: String,
}

impl Clips {
    /// Reads the clips of content table `table`.
    pub fn of(content: &Content, table: &str) -> Self {
        let parsed: HashMap<String, ClipData> = content.parse(table);
        let mut clips = Self { table: table.to_owned(), ..default() };
        for (name, clip) in parsed {
            clips.by_name.insert(name, clips.clips.len());
            clips.clips.push(clip);
        }
        clips
    }

    /// The clip called `name`; a missing one is reported (warn).
    pub fn id(&self, name: &str) -> Option<ClipId> {
        let id = self.by_name.get(name).copied();
        if id.is_none() {
            warn!("no clip {name:?} in the clip table");
        }
        id
    }

    pub fn get(&self, id: ClipId) -> Option<&ClipData> {
        self.clips.get(id)
    }
}

/// Another content pack became active: read its clips (`PreUpdate`).
pub fn refresh_clips(content: Res<Content>, mut clips: ResMut<Clips>) {
    if content.is_changed() && !content.is_added() {
        let table = std::mem::take(&mut clips.table);
        *clips = Clips::of(&content, &table);
    }
}

/// Reads [`Clips`] from the content table `table` now (the [`Content`] resource must exist)
/// and again whenever the content changes.
pub struct ClipsPlugin {
    pub table: &'static str,
}

impl Plugin for ClipsPlugin {
    fn build(&self, app: &mut App) {
        let clips = Clips::of(app.world().resource::<Content>(), self.table);
        app.insert_resource(clips).add_systems(PreUpdate, refresh_clips);
    }
}

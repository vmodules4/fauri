//! What effects show of the things they are started for.

use std::collections::HashMap;

use bevy::prelude::*;
use fauri_graphics_core::Part;

/// The look of one code, as effects use it.
#[derive(Clone, Default)]
pub struct FxLook {
    /// Colour of its particles (`Paint::Tint`).
    pub tint: [f32; 3],
    /// Material of the fragments it breaks into (bursts with a `mesh`); none: no fragments.
    pub shard: Option<Handle<StandardMaterial>>,
    /// Its model, carried by flights with `Body::Item`.
    pub parts: Vec<Part>,
}

/// Looks by code (`FxCall::tint`, `FxCall::item`), filled by the application from its own
/// asset tables. A code it does not have is white, without fragments and without a model.
#[derive(Resource, Default)]
pub struct FxLooks(HashMap<u16, FxLook>);

impl FxLooks {
    /// Replaces every look (the application's table was loaded or reloaded).
    pub fn replace(&mut self, looks: impl IntoIterator<Item = (u16, FxLook)>) {
        self.0 = looks.into_iter().collect();
    }

    /// Forgets every look (and the handles it holds).
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, code: u16) -> Option<&FxLook> {
        self.0.get(&code)
    }

    pub(crate) fn tint(&self, code: Option<u16>) -> [f32; 3] {
        code.and_then(|code| self.get(code)).map_or([1.0; 3], |look| look.tint)
    }

    pub(crate) fn shard(&self, code: Option<u16>) -> Option<Handle<StandardMaterial>> {
        code.and_then(|code| self.get(code)).and_then(|look| look.shard.clone())
    }

    pub(crate) fn parts(&self, code: Option<u16>) -> &[Part] {
        code.and_then(|code| self.get(code)).map(|look| look.parts.as_slice()).unwrap_or_default()
    }
}

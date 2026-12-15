//! What the effect spawners need from the world: the table, cosmetic randomness, shared materials.

use std::f32::consts::TAU;

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    assets::FxAssets,
    def::{Paint, Range, Shape, rainbow},
    sprite::sprite_material,
};

/// What spawning needs from the world: the effect table and its textures, the material and
/// mesh stores, cosmetic randomness (never the simulation's PRNG).
#[derive(SystemParam)]
pub struct FxParams<'w> {
    pub(crate) fx: ResMut<'w, FxAssets>,
    pub(crate) materials: ResMut<'w, Assets<StandardMaterial>>,
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
}

impl FxParams<'_> {
    /// Uniform in 0..1.
    pub(crate) fn random(&mut self) -> f32 {
        let mut x = self.fx.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.fx.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    pub(crate) fn pick(&mut self, range: Range) -> f32 {
        if range.0 == range.1 { range.0 } else { range.0 + (range.1 - range.0) * self.random() }
    }

    /// One value per axis.
    pub(crate) fn pick3(&mut self, range: Range) -> Vec3 {
        Vec3::new(self.pick(range), self.pick(range), self.pick(range))
    }

    pub(crate) fn direction(&mut self, shape: Shape) -> Vec3 {
        match shape {
            Shape::Ring => self.ring(),
            Shape::Lifted(lift) => (self.ring() + Vec3::Z * lift).normalize(),
            Shape::Sphere(flatten) => {
                let z = self.pick(Range(-1.0, 1.0));
                let r = (1.0 - z * z).sqrt();
                let angle = self.random() * TAU;
                Vec3::new(r * angle.cos(), r * angle.sin(), z * flatten)
            }
        }
    }

    fn ring(&mut self) -> Vec3 {
        let angle = self.random() * TAU;
        Vec3::new(angle.cos(), angle.sin(), 0.0)
    }

    /// The colour of particle `index` of `count`; `tint` is the colour of the call's `tint` code.
    pub(crate) fn paint(&mut self, paint: &Paint, tint: [f32; 3], index: u32, count: u32) -> [f32; 3] {
        match *paint {
            Paint::Rgb(r, g, b) => [self.pick(r), self.pick(g), self.pick(b)],
            Paint::Tint(white) => tint.map(|channel| white + channel * (1.0 - white)),
            Paint::Rainbow(shift) => {
                let shift = if shift == 0.0 { 0.0 } else { self.random() * shift };
                rainbow(&self.fx.table.rainbow, index as f32 / count.max(1) as f32 + shift)
            }
            Paint::Ramp(from, to) => {
                let t = self.random();
                [0, 1, 2].map(|channel| from[channel] + (to[channel] - from[channel]) * t)
            }
        }
    }

    /// Shared unlit material for a textured, tinted particle.
    pub(crate) fn material(&mut self, texture: &str, color: [f32; 4], additive: bool) -> Option<Handle<StandardMaterial>> {
        let key = (color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8), additive);
        if let Some(handle) = self.fx.materials.get(texture).and_then(|cache| cache.get(&key)) {
            return Some(handle.clone());
        }
        let image = self.texture(texture)?;
        let handle = self.materials.add(sprite_material(image, color, additive));
        self.fx.materials.entry(texture.to_owned()).or_default().insert(key, handle.clone());
        Some(handle)
    }

    /// A material of its own, for things whose alpha is animated ([`Glow`](crate::glow::Glow)).
    pub(crate) fn unique(&mut self, texture: &str, color: [f32; 4]) -> Option<Handle<StandardMaterial>> {
        let texture = self.texture(texture)?;
        Some(self.materials.add(sprite_material(texture, color, true)))
    }

    pub(crate) fn mesh(&mut self, name: &str) -> Option<Handle<Mesh>> {
        let mesh = self.fx.meshes.get(name).cloned();
        if mesh.is_none() {
            self.report("mesh", name);
        }
        mesh
    }

    fn texture(&mut self, name: &str) -> Option<Handle<Image>> {
        let texture = self.fx.textures.get(name).cloned();
        if texture.is_none() {
            self.report("texture", name);
        }
        texture
    }

    /// Warns about a name the table does not have - once, effects are started all the time.
    pub(crate) fn report(&mut self, kind: &str, name: &str) {
        if !self.fx.reported.contains(name) {
            self.fx.reported.insert(name.to_owned());
            warn!("effects: unknown {kind} {name:?}");
        }
    }
}

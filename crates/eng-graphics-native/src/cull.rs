//! Which retained draws a frame shows and in what order. Each opaque group keeps its visible
//! instances (frustum-culled, nearest first) in an instance buffer of its own, rebuilt only when
//! the group changed or the eyes moved. Translucent draws are culled and sorted every frame
//! (back to front, one by one).

use ash::vk;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::math::primitives::ViewFrustum;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::assets::GpuAssets;
use crate::batch::Instances;
use crate::gpu::Gpu;
use crate::materials::Materials;
use crate::retained::{DrawKey, Retained, StoreGroup};
use crate::uniforms::FrameUniforms;

/// From this many instances to rebuild, the groups are rebuilt on several threads.
const PARALLEL_FROM: usize = 4096;

/// An opaque group as last built.
#[derive(Default)]
struct Built {
    /// `StoreGroup::version` it was built from (0: never).
    version: u64,
    buffer: vk::Buffer,
    nearest: f32,
    /// The nearest instance's bounding sphere in the world (centre, radius).
    sphere: Vec4,
    /// Indices into the group's entities / models, in drawing order.
    visible: Vec<u32>,
}

#[derive(Default)]
struct Slot {
    instances: Instances,
    built: Built,
}

/// The renderer's side of the retained groups.
#[derive(Default)]
pub struct Cache {
    slots: HashMap<DrawKey, Slot>,
    /// The eyes' view-projections the groups were culled and sorted for.
    views: [Mat4; 2],
}

/// An opaque group to draw: `count` instances from its own buffer.
pub struct Ready {
    pub key: DrawKey,
    pub buffer: vk::Buffer,
    pub count: u32,
    pub nearest: f32,
    /// The nearest instance's bounding sphere in the world (centre, radius).
    pub sphere: Vec4,
}

#[derive(Default)]
pub struct Shown {
    pub opaque: Vec<Ready>,
    /// Translucent draws: group, index in it, depth of its bounds' centre
    /// (`FrameUniforms::depth`).
    pub translucent: Vec<(DrawKey, u32, f32)>,
}

/// Bounding sphere `sphere` (local centre, radius) of a draw at `model`, in the world.
pub(crate) fn world_sphere(sphere: Vec4, model: &Mat4) -> Sphere {
    let scale = model.x_axis.truncate().length().max(model.y_axis.truncate().length()).max(model.z_axis.truncate().length());
    Sphere { center: model.transform_point3(sphere.truncate()).into(), radius: sphere.w * scale }
}

fn seen(frustums: &[Frustum; 2], sphere: &Sphere) -> bool {
    frustums.iter().any(|frustum| frustum.intersects_sphere(sphere, false))
}

/// Distances are never negative: their bits sort as the numbers do.
fn bits(distance: f32) -> u32 {
    distance.max(0.0).to_bits()
}

impl Cache {
    /// The instances `key` was drawn with (indices into its group), for motion vectors.
    pub fn visible(&self, key: &DrawKey) -> &[u32] {
        self.slots.get(key).map_or(&[], |slot| &slot.built.visible)
    }

    /// Culls and orders this frame's draws, rebuilding the opaque groups that changed.
    pub fn prepare(&mut self, gpu: &mut Gpu, retained: &Retained, assets: &GpuAssets, materials: &Materials, uniforms: &FrameUniforms) -> Shown {
        let (views, center) = (uniforms.view_projs(), uniforms.center());
        let moved = self.views != views;
        self.views = views;
        let frustums = views.map(|view| Frustum(ViewFrustum::from_clip_from_world(&view)));
        self.slots.retain(|key, slot| {
            let keep = retained.groups.contains_key(key);
            if !keep {
                std::mem::take(&mut slot.instances).free(gpu);
            }
            keep
        });
        let mut shown = Shown::default();
        let mut dirty: HashMap<DrawKey, (&StoreGroup, Vec4)> = HashMap::default();
        let mut opaque = Vec::new();
        for (key, group) in &retained.groups {
            let (Some(mesh), Some(material)) = (assets.meshes.get(&key.1), materials.data(key.0)) else { continue };
            if material.key.blend.translucent() {
                for (index, model) in group.models.iter().enumerate() {
                    let sphere = world_sphere(mesh.sphere, model);
                    if seen(&frustums, &sphere) {
                        shown.translucent.push((*key, index as u32, uniforms.depth(sphere.center.into()) - material.depth_bias));
                    }
                }
                continue;
            }
            opaque.push(*key);
            let slot = self.slots.entry(*key).or_default();
            if moved || slot.built.version != group.version {
                dirty.insert(*key, (group, mesh.sphere));
            }
        }
        let mut jobs = Vec::new();
        for (key, slot) in self.slots.iter_mut() {
            let Some(&(group, sphere)) = dirty.get(key) else { continue };
            let Slot { instances, built } = slot;
            let buffer = instances.begin(gpu, group.models.len());
            built.buffer = buffer.raw;
            built.version = group.version;
            let out: &mut [[[f32; 4]; 4]] = bytemuck::cast_slice_mut(&mut buffer.mapped()[..group.models.len() * 64]);
            jobs.push((group, sphere, out, built));
        }
        let build = |(group, sphere, out, built): (&StoreGroup, Vec4, &mut [[[f32; 4]; 4]], &mut Built)| rebuild(group, sphere, &frustums, center, out, built);
        if dirty.values().map(|(group, _)| group.models.len()).sum::<usize>() < PARALLEL_FROM {
            jobs.into_iter().for_each(build);
        } else {
            bevy::tasks::ComputeTaskPool::get().scope(|scope| {
                for job in jobs {
                    scope.spawn(async move { build(job) });
                }
            });
        }
        for key in opaque {
            let built = &self.slots[&key].built;
            if !built.visible.is_empty() {
                shown.opaque.push(Ready { key, buffer: built.buffer, count: built.visible.len() as u32, nearest: built.nearest, sphere: built.sphere });
            }
        }
        shown
    }
}

/// The group's visible instances, nearest first, into `out` (its new instance buffer).
fn rebuild(group: &StoreGroup, sphere: Vec4, frustums: &[Frustum; 2], center: Vec3, out: &mut [[[f32; 4]; 4]], built: &mut Built) {
    // Distance bits above, index below: one u64 sort.
    let mut order: Vec<u64> = Vec::with_capacity(group.models.len());
    for (index, model) in group.models.iter().enumerate() {
        if seen(frustums, &world_sphere(sphere, model)) {
            order.push((u64::from(bits(model.w_axis.truncate().distance(center))) << 32) | index as u64);
        }
    }
    order.sort_unstable();
    built.visible.clear();
    for (slot, key) in out.iter_mut().zip(&order) {
        let index = (key & 0xffff_ffff) as u32;
        *slot = group.models[index as usize].to_cols_array_2d();
        built.visible.push(index);
    }
    built.nearest = order.first().map_or(f32::INFINITY, |key| f32::from_bits((key >> 32) as u32));
    built.sphere = built.visible.first().map_or(Vec4::ZERO, |&index| {
        let world = world_sphere(sphere, &group.models[index as usize]);
        Vec3::from(world.center).extend(world.radius)
    });
}

//! Instancing: `StandardMaterial` draws of the same mesh and material are one instanced draw,
//! their model matrices in a vertex buffer (binding [`crate::pipelines::INSTANCE_BINDING`]; see
//! `cull`). Custom materials keep a draw each (their model is a push constant).

use ash::vk;
use bevy::prelude::*;
use gpu_allocator::MemoryLocation;

use crate::gpu::{Buffer, Gpu};
use crate::material::PushConstants;

/// Frames an instance buffer waits before it is written again (more than are in flight).
const RING: usize = 5;

/// What makes draws one instanced draw: pipeline, material set, vertex buffer, material values
/// and highlighted lights.
pub type Key = (vk::Pipeline, vk::DescriptorSet, vk::Buffer, [u32; 16]);

#[derive(Clone, Copy)]
pub struct Prepared {
    pub pipeline: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    pub set: vk::DescriptorSet,
    /// Custom materials: their set and dynamic offsets.
    pub custom: Option<(vk::DescriptorSet, [u32; 2])>,
    pub mesh: (vk::Buffer, Option<vk::Buffer>, vk::Buffer, u32),
    pub push: PushConstants,
    /// Distance from the eyes: opaque draws nearest first, translucent ones farthest first.
    pub sort: f32,
    /// `StandardMaterial` draws that write motion vectors: the entity.
    pub entity: Option<Entity>,
    /// `StandardMaterial` draws: what they may be instanced with.
    pub key: Option<Key>,
    /// Its pipeline in the scene's depth pass (`depth_pass`), for opaque draws that have one.
    pub depth: Option<vk::Pipeline>,
}

pub fn key(pipeline: vk::Pipeline, set: vk::DescriptorSet, vertices: vk::Buffer, push: &PushConstants) -> Key {
    let material: [u32; 12] = bytemuck::cast(push.material);
    let mut values = [0; 16];
    values[..12].copy_from_slice(&material);
    values[12..].copy_from_slice(&push.lights);
    (pipeline, set, vertices, values)
}

/// Runs of draws that are one instanced draw: (first index, count). Custom draws are runs of one.
pub fn runs(list: &[Prepared]) -> Vec<(usize, u32)> {
    let mut runs: Vec<(usize, u32)> = Vec::new();
    for (index, p) in list.iter().enumerate() {
        match runs.last_mut() {
            Some((first, count)) if p.key.is_some() && list[*first].key == p.key => *count += 1,
            _ => runs.push((index, 1)),
        }
    }
    runs
}

/// The per-frame vertex buffers of model matrices, used in turn.
#[derive(Default)]
pub struct Instances {
    ring: Vec<Option<Buffer>>,
    next: usize,
}

impl Instances {
    /// This frame's buffer, large enough for `count` matrices.
    pub fn begin(&mut self, gpu: &mut Gpu, count: usize) -> &mut Buffer {
        if self.ring.is_empty() {
            self.ring.resize_with(RING, || None);
        }
        let slot = self.next;
        self.next = (self.next + 1) % RING;
        let bytes = (count.max(64) * 64) as u64;
        let fits = self.ring[slot].as_ref().is_some_and(|buffer| buffer.size >= bytes);
        if !fits {
            if let Some(old) = self.ring[slot].take() {
                gpu.free_buffer(old);
            }
            // Room to grow without a new buffer every frame.
            self.ring[slot] = Some(gpu.buffer(bytes.next_power_of_two(), vk::BufferUsageFlags::VERTEX_BUFFER, MemoryLocation::CpuToGpu, "instances"));
        }
        self.ring[slot].as_mut().expect("instance buffer")
    }

    /// Frees the buffers (once the GPU is done with them).
    pub fn free(self, gpu: &mut Gpu) {
        for buffer in self.ring.into_iter().flatten() {
            gpu.free_buffer(buffer);
        }
    }
}

/// What is bound, so that only changes are recorded.
#[derive(Default)]
pub struct Bound {
    pub pipeline: vk::Pipeline,
    pub set: vk::DescriptorSet,
    pub vertices: (vk::Buffer, Option<vk::Buffer>),
}

/// Records `p` drawn `count` times, from instance `first` of the instance buffer.
///
/// # Safety
/// `cb` is recording inside the pass `p`'s pipeline was made for, on `device`.
pub unsafe fn draw(device: &ash::Device, cb: vk::CommandBuffer, bound: &mut Bound, p: &Prepared, count: u32, first: u32) {
    let graphics = vk::PipelineBindPoint::GRAPHICS;
    unsafe {
        if bound.pipeline != p.pipeline {
            device.cmd_bind_pipeline(cb, graphics, p.pipeline);
            bound.pipeline = p.pipeline;
        }
        if bound.set != p.set {
            device.cmd_bind_descriptor_sets(cb, graphics, p.layout, 1, &[p.set], &[]);
            bound.set = p.set;
        }
        if let Some((set, offsets)) = p.custom {
            device.cmd_bind_descriptor_sets(cb, graphics, p.layout, 2, &[set], &offsets);
        }
        let (vertices, skin, indices, index_count) = p.mesh;
        if bound.vertices != (vertices, skin) {
            device.cmd_bind_vertex_buffers(cb, 0, &[vertices], &[0]);
            if let Some(skin) = skin {
                device.cmd_bind_vertex_buffers(cb, 1, &[skin], &[0]);
            }
            device.cmd_bind_index_buffer(cb, indices, 0, vk::IndexType::UINT32);
            bound.vertices = (vertices, skin);
        }
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        device.cmd_push_constants(cb, p.layout, stages, 0, bytemuck::bytes_of(&p.push));
        device.cmd_draw_indexed(cb, index_count, count, 0, 0, first);
    }
}

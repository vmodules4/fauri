//! Custom materials on the GPU: their pipelines, and a ring of host-visible uniform memory for
//! their parameters and joint matrices (bound with dynamic offsets: nothing is allocated per
//! frame).

use bevy::platform::collections::HashMap;

use ash::vk;
use gpu_allocator::MemoryLocation;

use crate::custom::{CustomShaders, CustomState, MAX_JOINTS, MAX_UNIFORM};
use crate::gpu::{Buffer, Gpu};
use crate::material::{Blend, Cull};
use crate::pipelines::{Pipelines, State, Vertices, pipeline_layout, set_layout};
use crate::spirv::modules;
use crate::shaders::custom_source;
use crate::skinned::SkinnedPipelines;

/// Frames in flight the ring is split into, and each frame's share.
const SLOTS: u64 = 4;
const SLOT_SIZE: u64 = 256 * 1024;
/// Dynamic offsets are multiples of this (the largest alignment Vulkan allows a device to ask).
const ALIGN: u64 = 256;
const JOINTS_SIZE: u64 = (MAX_JOINTS * 64) as u64;

pub struct Customs {
    /// Sets: frame, texture, custom (uniform + joints).
    pub layout: vk::PipelineLayout,
    pub set: vk::DescriptorSet,
    ring: Buffer,
    slot: u64,
    cursor: u64,
    modules: HashMap<usize, [vk::ShaderModule; 2]>,
    pipelines: HashMap<(usize, Blend, Cull, bool, bool), vk::Pipeline>,
    /// Skinned `StandardMaterial` draws share this layout (and the joints).
    pub skinned: SkinnedPipelines,
}

impl Customs {
    pub fn new(gpu: &mut Gpu, frame_layout: vk::DescriptorSetLayout, texture_layout: vk::DescriptorSetLayout) -> Self {
        let dynamic = vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        let custom_layout = set_layout(&gpu.device, &[dynamic, dynamic]);
        let layout = pipeline_layout(&gpu.device, &[frame_layout, texture_layout, custom_layout]);
        let ring = gpu.buffer(SLOTS * SLOT_SIZE, vk::BufferUsageFlags::UNIFORM_BUFFER, MemoryLocation::CpuToGpu, "custom uniforms");
        let set = unsafe {
            let sizes = [vk::DescriptorPoolSize { ty: dynamic, descriptor_count: 2 }];
            let pool = gpu.device.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes), None).expect("custom pool");
            let layouts = [custom_layout];
            let set = gpu.device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).expect("custom set")[0];
            let uniform = [vk::DescriptorBufferInfo::default().buffer(ring.raw).range(MAX_UNIFORM as u64)];
            let joints = [vk::DescriptorBufferInfo::default().buffer(ring.raw).range(JOINTS_SIZE)];
            let write = vk::WriteDescriptorSet::default().dst_set(set).descriptor_type(dynamic);
            gpu.device.update_descriptor_sets(&[write.dst_binding(0).buffer_info(&uniform), write.dst_binding(1).buffer_info(&joints)], &[]);
            set
        };
        Self { layout, set, ring, slot: 0, cursor: 0, modules: HashMap::new(), pipelines: HashMap::new(), skinned: SkinnedPipelines::default() }
    }

    /// Moves to the next frame's share of the ring (the GPU is done with it by now).
    pub fn begin_frame(&mut self) {
        self.slot = (self.slot + 1) % SLOTS;
        self.cursor = self.slot * SLOT_SIZE;
    }

    /// Copies `bytes` into this frame's share; the dynamic offset to bind it at. `range` is how
    /// much the shader may read from there.
    pub fn push(&mut self, bytes: &[u8], range: u64) -> Option<u32> {
        let offset = self.cursor;
        if offset + range.max(bytes.len() as u64) > (self.slot + 1) * SLOT_SIZE {
            return None;
        }
        self.ring.mapped()[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
        self.cursor = (offset + range.max(bytes.len() as u64)).div_ceil(ALIGN) * ALIGN;
        Some(offset as u32)
    }

    pub fn push_uniform(&mut self, bytes: &[u8]) -> Option<u32> {
        self.push(&bytes[..bytes.len().min(MAX_UNIFORM)], MAX_UNIFORM as u64)
    }

    pub fn push_joints(&mut self, joints: &[bevy::math::Mat4]) -> Option<u32> {
        self.push(bytemuck::cast_slice(&joints.iter().map(|m| m.to_cols_array()).collect::<Vec<_>>()), JOINTS_SIZE)
    }

    /// Any valid joints offset, for draws that do not read joints.
    pub fn no_joints(&self) -> u32 {
        (self.slot * SLOT_SIZE) as u32
    }

    pub fn pipeline(&mut self, gpu: &Gpu, pipelines: &Pipelines, shaders: &CustomShaders, shader: usize, state: CustomState) -> vk::Pipeline {
        let key = (shader, state.blend, state.cull, state.depth_write, state.color_write);
        if let Some(&pipeline) = self.pipelines.get(&key) {
            return pipeline;
        }
        let (source, skinned) = shaders.0[shader];
        let modules = *self.modules.entry(shader).or_insert_with(|| unsafe { modules(&gpu.device, &custom_source(source, skinned)) });
        let vertices = if skinned { Vertices::Skinned } else { Vertices::Standard };
        let state = State { blend: state.blend, cull: state.cull, depth_write: state.depth_write, color_write: state.color_write, depth_bias: 0 };
        let pipeline = unsafe { pipelines.build(&gpu.device, self.layout, modules, crate::pipelines::ENTRY_FRAGMENT, vertices, state) };
        self.pipelines.insert(key, pipeline);
        pipeline
    }
}

//! Custom materials on the GPU: their pipelines, and a ring of host-visible uniform memory for
//! their parameters and joint matrices (bound with dynamic offsets: nothing is allocated per
//! frame).

use bevy::platform::collections::HashMap;

use ash::vk;
use gpu_allocator::MemoryLocation;

use crate::custom::{CustomShader, CustomShaders, CustomState, MAX_JOINTS, MAX_UNIFORM};
use crate::gpu::{Buffer, Gpu};
use crate::material::{Blend, Cull};
use crate::pipelines::{Pipelines, State, Vertices, pipeline_layout, set_layout};
use crate::material_shader::{ShaderVariant, compose_material_shader};
use crate::spirv::try_modules;
use crate::skinned::SkinnedPipelines;

/// Frames in flight the ring is split into, and each frame's share.
const SLOTS: u64 = 4;
const SLOT_SIZE: u64 = 256 * 1024;
/// Dynamic offsets are multiples of this (the largest alignment Vulkan allows a device to ask).
const ALIGN: u64 = 256;
const JOINTS_SIZE: u64 = (MAX_JOINTS * 64) as u64;

/// A shader's modules as compiled from one version of its text (`None`: that text did not
/// compile; the previous modules, if any, stay in use).
struct Compiled {
    version: u32,
    modules: Option<[vk::ShaderModule; 2]>,
}

pub struct Customs {
    /// Sets: frame, `StandardMaterial` textures, custom (uniform + joints): skinned
    /// `StandardMaterial` draws.
    pub layout: vk::PipelineLayout,
    /// Sets: frame, texture slots, custom: custom materials.
    pub material_layout: vk::PipelineLayout,
    pub set: vk::DescriptorSet,
    ring: Buffer,
    slot: u64,
    cursor: u64,
    modules: HashMap<usize, Compiled>,
    pipelines: HashMap<(usize, Blend, Cull, bool, bool), vk::Pipeline>,
    /// Depth-only pipelines (`depth_pass`), by shader and culling.
    depth_pipelines: HashMap<(usize, Cull), vk::Pipeline>,
    /// The shaders are compiled with the scene's depth (`FAURI_SCENE_DEPTH`).
    scene_depth: bool,
    /// Replaced pipelines and modules, with the frame they were replaced in: destroyed once no
    /// frame in flight can use them.
    retired: Vec<(u64, Retired)>,
    frame: u64,
    /// Skinned `StandardMaterial` draws share this layout (and the joints).
    pub skinned: SkinnedPipelines,
}

impl Customs {
    pub fn new(gpu: &mut Gpu, frame_layout: vk::DescriptorSetLayout, texture_layout: vk::DescriptorSetLayout, slots_layout: vk::DescriptorSetLayout) -> Self {
        let dynamic = vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC;
        // The material's uniform, the joints, the scene's depth (`depth_pass`).
        let custom_layout = set_layout(&gpu.device, &[dynamic, dynamic, vk::DescriptorType::SAMPLED_IMAGE]);
        let layout = pipeline_layout(&gpu.device, &[frame_layout, texture_layout, custom_layout]);
        let material_layout = pipeline_layout(&gpu.device, &[frame_layout, slots_layout, custom_layout]);
        let ring = gpu.buffer(SLOTS * SLOT_SIZE, vk::BufferUsageFlags::UNIFORM_BUFFER, MemoryLocation::CpuToGpu, "custom uniforms");
        let set = unsafe {
            let sizes = [vk::DescriptorPoolSize { ty: dynamic, descriptor_count: 2 }, vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: 1 }];
            let pool = gpu.device.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes), None).expect("custom pool");
            let layouts = [custom_layout];
            let set = gpu.device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).expect("custom set")[0];
            let uniform = [vk::DescriptorBufferInfo::default().buffer(ring.raw).range(MAX_UNIFORM as u64)];
            let joints = [vk::DescriptorBufferInfo::default().buffer(ring.raw).range(JOINTS_SIZE)];
            let write = vk::WriteDescriptorSet::default().dst_set(set).descriptor_type(dynamic);
            gpu.device.update_descriptor_sets(&[write.dst_binding(0).buffer_info(&uniform), write.dst_binding(1).buffer_info(&joints)], &[]);
            set
        };
        Self {
            layout,
            material_layout,
            set,
            ring,
            slot: 0,
            cursor: 0,
            modules: HashMap::new(),
            pipelines: HashMap::new(),
            depth_pipelines: HashMap::new(),
            scene_depth: false,
            retired: Vec::new(),
            frame: 0,
            skinned: SkinnedPipelines::default(),
        }
    }

    /// Moves to the next frame's share of the ring (the GPU is done with it by now), and
    /// destroys what was replaced that long ago.
    pub fn begin_frame(&mut self, gpu: &Gpu) {
        self.slot = (self.slot + 1) % SLOTS;
        self.cursor = self.slot * SLOT_SIZE;
        self.frame += 1;
        let frame = self.frame;
        let (old, keep): (Vec<_>, Vec<_>) = self.retired.drain(..).partition(|(at, _)| frame - at > SLOTS);
        self.retired = keep;
        for (_, retired) in old {
            unsafe {
                match retired {
                    Retired::Pipeline(pipeline) => gpu.device.destroy_pipeline(pipeline, None),
                    Retired::Modules(modules) => modules.iter().for_each(|&module| gpu.device.destroy_shader_module(module, None)),
                }
            }
        }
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

    /// The scene's depth (`depth_pass`) for the shaders that read it.
    pub fn bind_scene_depth(&self, gpu: &Gpu, view: vk::ImageView) {
        let image = [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let write = vk::WriteDescriptorSet::default().dst_set(self.set).dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&image);
        unsafe { gpu.device.update_descriptor_sets(&[write], &[]) };
    }

    /// Whether the shaders get the scene's depth: when it changes, every shader is compiled
    /// again (with or without `FAURI_SCENE_DEPTH`).
    pub fn set_scene_depth(&mut self, on: bool) {
        if self.scene_depth == on {
            return;
        }
        self.scene_depth = on;
        let shaders: Vec<usize> = self.modules.keys().copied().collect();
        for shader in shaders {
            self.retire_pipelines(shader);
            if let Some(Compiled { modules: Some(modules), .. }) = self.modules.remove(&shader) {
                self.retired.push((self.frame, Retired::Modules(modules)));
            }
        }
    }

    /// The depth-only pipeline of `shader` (for skinned meshes if `skinned`) culled `cull`, for
    /// `depth`'s pass; `None` until the shader compiles.
    pub fn depth_pipeline(&mut self, gpu: &Gpu, pipelines: &Pipelines, depth: vk::RenderPass, shader: usize, skinned: bool, cull: Cull) -> Option<vk::Pipeline> {
        if let Some(&pipeline) = self.depth_pipelines.get(&(shader, cull)) {
            return Some(pipeline);
        }
        let vertex = self.modules.get(&shader)?.modules?[0];
        let vertices = if skinned { Vertices::Skinned } else { Vertices::Standard };
        let pipeline = unsafe { pipelines.build_depth(&gpu.device, depth, self.material_layout, vertex, vertices, cull) };
        self.depth_pipelines.insert((shader, cull), pipeline);
        Some(pipeline)
    }

    fn retire_pipelines(&mut self, shader: usize) {
        let stale: Vec<_> = self.pipelines.keys().filter(|key| key.0 == shader).copied().collect();
        for key in stale {
            let pipeline = self.pipelines.remove(&key).expect("listed");
            self.retired.push((self.frame, Retired::Pipeline(pipeline)));
        }
        let stale: Vec<_> = self.depth_pipelines.keys().filter(|key| key.0 == shader).copied().collect();
        for key in stale {
            let pipeline = self.depth_pipelines.remove(&key).expect("listed");
            self.retired.push((self.frame, Retired::Pipeline(pipeline)));
        }
    }

    /// The pipeline of `shader` in `state`; `None` while its text is loading or until it first
    /// compiles. New text is compiled when it arrives; if it fails, the message goes to the log
    /// and the previous pipelines keep drawing.
    pub fn pipeline(&mut self, gpu: &Gpu, pipelines: &Pipelines, shaders: &CustomShaders, shader: usize, state: CustomState) -> Option<vk::Pipeline> {
        let entry = &shaders.0[shader];
        let source = entry.source.as_deref()?;
        if self.modules.get(&shader).is_none_or(|compiled| compiled.version != entry.version) {
            self.compile(gpu, shader, source, entry);
        }
        let modules = self.modules.get(&shader)?.modules?;
        let key = (shader, state.blend, state.cull, state.depth_write, state.color_write);
        if let Some(&pipeline) = self.pipelines.get(&key) {
            return Some(pipeline);
        }
        let vertices = if entry.skinned { Vertices::Skinned } else { Vertices::Standard };
        let state = State { blend: state.blend, cull: state.cull, depth_write: state.depth_write, color_write: state.color_write, depth_bias: 0 };
        let pipeline = unsafe { pipelines.build(&gpu.device, self.material_layout, modules, crate::pipelines::ENTRY_FRAGMENT, vertices, state) };
        self.pipelines.insert(key, pipeline);
        Some(pipeline)
    }

    fn compile(&mut self, gpu: &Gpu, shader: usize, source: &str, entry: &CustomShader) {
        let (name, version) = (&entry.name, entry.version);
        let variant = ShaderVariant { skinned: entry.skinned, scene_depth: self.scene_depth };
        let compiled = compose_material_shader(source, name, variant).and_then(|module| unsafe { try_modules(&gpu.device, &module) });
        let previous = self.modules.get(&shader).and_then(|compiled| compiled.modules);
        let modules = match compiled {
            Ok(modules) => {
                // Pipelines of the old text go; they are built again from the new.
                self.retire_pipelines(shader);
                self.retired.extend(previous.map(|old| (self.frame, Retired::Modules(old))));
                if version > 1 {
                    bevy::log::info!("{name}: changed, compiled again");
                }
                Some(modules)
            }
            Err(error) => {
                bevy::log::error!("{name} does not compile, the previous version stays: {error}");
                previous
            }
        };
        self.modules.insert(shader, Compiled { version, modules });
    }
}

enum Retired {
    Pipeline(vk::Pipeline),
    Modules([vk::ShaderModule; 2]),
}

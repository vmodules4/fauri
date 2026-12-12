//! Shaders (WGSL compiled to SPIR-V with naga at start-up), descriptor layouts and the
//! pipelines of the native pass.

use bevy::platform::collections::HashMap;
use std::ffi::CStr;

use ash::vk;

use crate::convert::{SkinVertex, Vertex};
use crate::material::{Blend, Cull, PipelineKey, PushConstants};
use crate::shaders::{SKY, standard};
use crate::spirv::{modules, modules_with};

pub(crate) const ENTRY_VERTEX: &CStr = c"vertex";
pub const ENTRY_FRAGMENT: &CStr = c"fragment";
/// `standard.wgsl`'s variant with `discard`, for `AlphaMode::Mask`.
const ENTRY_MASKED: &CStr = c"fragment_masked";
/// Its variant with alpha 1, for opaque materials (the image's alpha is its coverage).
const ENTRY_OPAQUE: &CStr = c"fragment_opaque";

/// What a pipeline reads per vertex.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Vertices {
    /// No buffers (the sky's full-screen triangle).
    None,
    Standard,
    /// Plus joint indices and weights in buffer 1.
    Skinned,
    /// Standard, plus the model matrix per instance in buffer 2 (`StandardMaterial` draws).
    Instanced,
}

/// Binding of the per-instance model matrices.
pub const INSTANCE_BINDING: u32 = 2;

#[derive(Clone, Copy)]
pub struct State {
    pub blend: Blend,
    pub cull: Cull,
    pub depth_write: bool,
    pub color_write: bool,
    /// Units of the depth buffer, positive nearer.
    pub depth_bias: i32,
}

impl State {
    /// A standard material's.
    pub fn of(key: PipelineKey) -> Self {
        Self { blend: key.blend, cull: key.cull, depth_write: !key.blend.translucent(), color_write: true, depth_bias: key.depth_bias }
    }
}

pub struct Pipelines {
    pub frame_layout: vk::DescriptorSetLayout,
    pub material_layout: vk::DescriptorSetLayout,
    /// Custom materials' texture slots (`custom::TEXTURE_SLOTS` of texture + sampler).
    pub textures_layout: vk::DescriptorSetLayout,
    pub layout: vk::PipelineLayout,
    pub(crate) standard: [vk::ShaderModule; 2],
    masked: [vk::ShaderModule; 2],
    opaque: [vk::ShaderModule; 2],
    pub sky: vk::Pipeline,
    by_key: HashMap<PipelineKey, vk::Pipeline>,
    pub render_pass: vk::RenderPass,
    pub samples: vk::SampleCountFlags,
    pub(crate) cache: vk::PipelineCache,
    /// What the standard shaders were made with (for their skinned variant).
    pub f16: bool,
    pub lighting: u32,
    /// The depth buffer is 32-bit float: a depth bias is relative to the depth (on a 16-bit
    /// buffer, whose unit is a fixed step, more than the gaps it is meant to close, none applies).
    float_depth: bool,
}

pub fn set_layout(device: &ash::Device, bindings: &[vk::DescriptorType]) -> vk::DescriptorSetLayout {
    let all = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
    let bindings: Vec<_> = bindings
        .iter()
        .enumerate()
        .map(|(i, &kind)| vk::DescriptorSetLayoutBinding::default().binding(i as u32).descriptor_type(kind).descriptor_count(1).stage_flags(all))
        .collect();
    unsafe { device.create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings), None).expect("set layout") }
}

pub fn pipeline_layout(device: &ash::Device, sets: &[vk::DescriptorSetLayout]) -> vk::PipelineLayout {
    let push = vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .size(size_of::<PushConstants>() as u32);
    let info = vk::PipelineLayoutCreateInfo::default().set_layouts(sets).push_constant_ranges(std::slice::from_ref(&push));
    unsafe { device.create_pipeline_layout(&info, None).expect("pipeline layout") }
}

impl Pipelines {
    /// # Safety
    /// `render_pass` must outlive the pipelines. `f16`: the device has `SHADER_F16`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn new(device: &ash::Device, render_pass: vk::RenderPass, samples: vk::SampleCountFlags, f16: bool, lighting: u32, cache: vk::PipelineCache, float_depth: bool) -> Self {
        use vk::DescriptorType as D;
        let frame_layout = set_layout(device, &[D::UNIFORM_BUFFER]);
        let material_layout = set_layout(device, &[D::SAMPLED_IMAGE, D::SAMPLED_IMAGE, D::SAMPLER]);
        let layout = pipeline_layout(device, &[frame_layout, material_layout]);
        let textures_layout = set_layout(device, &[[D::SAMPLED_IMAGE, D::SAMPLER]; crate::custom::TEXTURE_SLOTS].concat());
        let mut pipelines = Self {
            frame_layout,
            material_layout,
            textures_layout,
            layout,
            standard: unsafe { modules(device, &standard(f16, lighting)) },
            masked: unsafe { modules_with(device, &standard(f16, lighting), ENTRY_MASKED) },
            opaque: unsafe { modules_with(device, &standard(f16, lighting), ENTRY_OPAQUE) },
            sky: vk::Pipeline::null(),
            by_key: HashMap::new(),
            render_pass,
            samples,
            cache,
            f16,
            lighting,
            float_depth,
        };
        let sky = unsafe { modules(device, SKY) };
        let state = State { blend: Blend::Opaque, cull: Cull::None, depth_write: false, color_write: true, depth_bias: 0 };
        pipelines.sky = unsafe { pipelines.build(device, layout, sky, ENTRY_FRAGMENT, Vertices::None, state) };
        pipelines
    }

    pub fn get(&mut self, device: &ash::Device, key: PipelineKey) -> vk::Pipeline {
        if let Some(&pipeline) = self.by_key.get(&key) {
            return pipeline;
        }
        let (fragment, entry) = self.fragment(key.blend);
        let pipeline = unsafe { self.build(device, self.layout, [self.standard[0], fragment], entry, Vertices::Instanced, State::of(key)) };
        self.by_key.insert(key, pipeline);
        pipeline
    }

    /// The standard fragment shader for `blend` and its entry point.
    pub fn fragment(&self, blend: Blend) -> (vk::ShaderModule, &'static CStr) {
        match blend {
            Blend::Mask => (self.masked[1], ENTRY_MASKED),
            Blend::Opaque => (self.opaque[1], ENTRY_OPAQUE),
            _ => (self.standard[1], ENTRY_FRAGMENT),
        }
    }

    /// A pipeline of this pass from `modules`.
    ///
    /// # Safety
    /// `layout` and `modules` belong to `device`; `layout` matches what the shaders read.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn build(
        &self,
        device: &ash::Device,
        layout: vk::PipelineLayout,
        modules: [vk::ShaderModule; 2],
        fragment: &CStr,
        vertices: Vertices,
        state: State,
    ) -> vk::Pipeline {
        let stages = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(modules[0]).name(ENTRY_VERTEX),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(modules[1]).name(fragment),
        ];
        let (buffers, attributes) = vertex_input(vertices);
        let input = vk::PipelineVertexInputStateCreateInfo::default().vertex_binding_descriptions(&buffers).vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let mut raster = vk::PipelineRasterizationStateCreateInfo::default().cull_mode(cull_mode(state.cull)).front_face(vk::FrontFace::COUNTER_CLOCKWISE).line_width(1.0);
        if state.depth_bias != 0 && self.float_depth {
            raster = raster.depth_bias_enable(true).depth_bias_constant_factor(state.depth_bias as f32);
        }
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(self.samples)
            .alpha_to_coverage_enable(state.blend == Blend::AlphaToCoverage && self.samples != vk::SampleCountFlags::TYPE_1);
        // Reversed depth: nearer is greater. The sky passes only where depth is still at far.
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(state.depth_write)
            .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
        let mut attachment = color_blend(state.blend);
        if !state.color_write {
            attachment = attachment.color_write_mask(vk::ColorComponentFlags::empty());
        }
        let blending = vk::PipelineColorBlendStateCreateInfo::default().attachments(std::slice::from_ref(&attachment));
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blending)
            .dynamic_state(&dynamic)
            .layout(layout)
            .render_pass(self.render_pass);
        let started = std::time::Instant::now();
        let pipeline = unsafe { device.create_graphics_pipelines(self.cache, &[info], None).expect("pipeline")[0] };
        crate::spirv::PIPELINE_MICROS.fetch_add(started.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
        pipeline
    }
}

pub(crate) fn cull_mode(cull: Cull) -> vk::CullModeFlags {
    match cull {
        Cull::Back => vk::CullModeFlags::BACK,
        Cull::Front => vk::CullModeFlags::FRONT,
        Cull::None => vk::CullModeFlags::NONE,
    }
}

/// The vertex buffers and attributes `vertices` reads.
pub(crate) fn vertex_input(vertices: Vertices) -> (Vec<vk::VertexInputBindingDescription>, Vec<vk::VertexInputAttributeDescription>) {
    let standard = vk::VertexInputBindingDescription::default().binding(0).stride(size_of::<Vertex>() as u32);
    let skin = vk::VertexInputBindingDescription::default().binding(1).stride(size_of::<SkinVertex>() as u32);
    let instance = vk::VertexInputBindingDescription::default().binding(INSTANCE_BINDING).stride(64).input_rate(vk::VertexInputRate::INSTANCE);
    let attribute = |location: u32, binding: u32, format: vk::Format, offset: u32| vk::VertexInputAttributeDescription::default().location(location).binding(binding).format(format).offset(offset);
    let base = vec![
        attribute(0, 0, vk::Format::R32G32B32_SFLOAT, 0),
        attribute(1, 0, vk::Format::R32G32B32_SFLOAT, 12),
        attribute(2, 0, vk::Format::R32G32_SFLOAT, 24),
    ];
    match vertices {
        Vertices::None => (Vec::new(), Vec::new()),
        Vertices::Standard => (vec![standard], base),
        Vertices::Skinned => {
            let mut attributes = base;
            attributes.extend([attribute(3, 1, vk::Format::R16G16B16A16_UINT, 0), attribute(4, 1, vk::Format::R32G32B32A32_SFLOAT, 8)]);
            (vec![standard, skin], attributes)
        }
        Vertices::Instanced => {
            let mut attributes = base;
            attributes.extend((0..4).map(|column| attribute(5 + column, INSTANCE_BINDING, vk::Format::R32G32B32A32_SFLOAT, column * 16)));
            (vec![standard, instance], attributes)
        }
    }
}

fn color_blend(blend: Blend) -> vk::PipelineColorBlendAttachmentState {
    use vk::BlendFactor as F;
    let state = vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA);
    let (src, dst, src_alpha, dst_alpha) = match blend {
        Blend::Opaque | Blend::Mask | Blend::AlphaToCoverage => return state,
        Blend::Blend => (F::SRC_ALPHA, F::ONE_MINUS_SRC_ALPHA, F::ONE, F::ONE_MINUS_SRC_ALPHA),
        Blend::Premultiplied => (F::ONE, F::ONE_MINUS_SRC_ALPHA, F::ONE, F::ONE_MINUS_SRC_ALPHA),
        Blend::Add => (F::SRC_ALPHA, F::ONE, F::ZERO, F::ONE),
        Blend::Multiply => (F::DST_COLOR, F::ONE_MINUS_SRC_ALPHA, F::ZERO, F::ONE),
    };
    state
        .blend_enable(true)
        .src_color_blend_factor(src)
        .dst_color_blend_factor(dst)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(src_alpha)
        .dst_alpha_blend_factor(dst_alpha)
        .alpha_blend_op(vk::BlendOp::ADD)
}

//! The pipelines of the SpaceWarp motion vector pass (`motion.rs`, `shaders/motion.wgsl`).

use ash::vk;

use fauri_graphics_native::convert::Vertex;
/// The motion vector shaders (SpaceWarp).
const MOTION: &str = include_str!("shaders/motion.wgsl");
use fauri_graphics_native::spirv::spirv;

/// `sky`: the background's pipeline (its own entry points, no vertices, depth only tested).
pub unsafe fn pipeline(device: &ash::Device, render_pass: vk::RenderPass, layout: vk::PipelineLayout, cache: vk::PipelineCache, sky: bool) -> vk::Pipeline {
    let (vertex, fragment) = if sky { (c"vertex_sky", c"fragment_sky") } else { (c"vertex", c"fragment") };
    let module = |stage: naga::ShaderStage, entry: &std::ffi::CStr| {
        let code = spirv(MOTION, stage, entry.to_str().expect("entry name"));
        unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None).expect("shader") }
    };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(module(naga::ShaderStage::Vertex, vertex)).name(vertex),
        vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(module(naga::ShaderStage::Fragment, fragment)).name(fragment),
    ];
    let buffers = [vk::VertexInputBindingDescription::default().binding(0).stride(size_of::<Vertex>() as u32)];
    let attributes = [vk::VertexInputAttributeDescription::default().location(0).binding(0).format(vk::Format::R32G32B32_SFLOAT)];
    let input = match sky {
        true => vk::PipelineVertexInputStateCreateInfo::default(),
        false => vk::PipelineVertexInputStateCreateInfo::default().vertex_binding_descriptions(&buffers).vertex_attribute_descriptions(&attributes),
    };
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    // No culling: the depth test sorts out what is in front, whatever the material's sides.
    let raster = vk::PipelineRasterizationStateCreateInfo::default().cull_mode(vk::CullModeFlags::NONE).line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default().depth_test_enable(true).depth_write_enable(!sky).depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let attachment = vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA);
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
        .render_pass(render_pass);
    unsafe { device.create_graphics_pipelines(cache, &[info], None).expect("motion pipeline")[0] }
}

#[cfg(test)]
mod tests {
    use fauri_graphics_native::spirv::spirv;

    /// Compiled at start-up on the headset; this catches its errors on the PC.
    #[test]
    fn motion_shaders_compile() {
        for (stage, entry) in [(naga::ShaderStage::Vertex, "vertex"), (naga::ShaderStage::Fragment, "fragment"), (naga::ShaderStage::Vertex, "vertex_sky"), (naga::ShaderStage::Fragment, "fragment_sky")] {
            spirv(super::MOTION, stage, entry);
        }
    }
}

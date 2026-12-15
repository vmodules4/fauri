//! Texture upload: level 0 from a staging buffer, the rest of the mip chain blitted down from it.

use ash::vk;

use crate::convert::ImageData;
use crate::gpu::Gpu;

fn range(level: u32, levels: u32, layers: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .base_mip_level(level)
        .level_count(levels)
        .layer_count(layers)
}

#[allow(clippy::too_many_arguments)]
fn barrier(
    gpu: &Gpu,
    cb: vk::CommandBuffer,
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    (from, from_access): (vk::ImageLayout, vk::AccessFlags),
    (to, to_access): (vk::ImageLayout, vk::AccessFlags),
    stages: (vk::PipelineStageFlags, vk::PipelineStageFlags),
) {
    let barrier = vk::ImageMemoryBarrier::default()
        .image(image)
        .subresource_range(range)
        .old_layout(from)
        .new_layout(to)
        .src_access_mask(from_access)
        .dst_access_mask(to_access)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
    unsafe { gpu.device.cmd_pipeline_barrier(cb, stages.0, stages.1, vk::DependencyFlags::empty(), &[], &[], &[barrier]) };
}

pub fn upload(gpu: &Gpu, cb: vk::CommandBuffer, source: vk::Buffer, image: vk::Image, data: &ImageData, mips: u32) {
    use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
    let layers = data.layers;
    barrier(gpu, cb, image, range(0, mips, layers), (L::UNDEFINED, A::empty()), (L::TRANSFER_DST_OPTIMAL, A::TRANSFER_WRITE), (S::TOP_OF_PIPE, S::TRANSFER));
    let subresource = |level: u32| vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).mip_level(level).layer_count(layers);
    let copy = vk::BufferImageCopy::default()
        .image_subresource(subresource(0))
        .image_extent(vk::Extent3D { width: data.size.x, height: data.size.y, depth: 1 });
    unsafe { gpu.device.cmd_copy_buffer_to_image(cb, source, image, L::TRANSFER_DST_OPTIMAL, &[copy]) };

    let size = |level: u32| vk::Offset3D { x: (data.size.x >> level).max(1) as i32, y: (data.size.y >> level).max(1) as i32, z: 1 };
    for level in 1..mips {
        // The level above is complete: read it, write this one.
        barrier(gpu, cb, image, range(level - 1, 1, layers), (L::TRANSFER_DST_OPTIMAL, A::TRANSFER_WRITE), (L::TRANSFER_SRC_OPTIMAL, A::TRANSFER_READ), (S::TRANSFER, S::TRANSFER));
        let blit = vk::ImageBlit::default()
            .src_subresource(subresource(level - 1))
            .src_offsets([vk::Offset3D::default(), size(level - 1)])
            .dst_subresource(subresource(level))
            .dst_offsets([vk::Offset3D::default(), size(level)]);
        unsafe {
            gpu.device.cmd_blit_image(cb, image, L::TRANSFER_SRC_OPTIMAL, image, L::TRANSFER_DST_OPTIMAL, &[blit], vk::Filter::LINEAR);
        }
    }
    let read = (L::SHADER_READ_ONLY_OPTIMAL, A::SHADER_READ);
    if mips > 1 {
        barrier(gpu, cb, image, range(0, mips - 1, layers), (L::TRANSFER_SRC_OPTIMAL, A::TRANSFER_READ), read, (S::TRANSFER, S::FRAGMENT_SHADER));
    }
    barrier(gpu, cb, image, range(mips - 1, 1, layers), (L::TRANSFER_DST_OPTIMAL, A::TRANSFER_WRITE), read, (S::TRANSFER, S::FRAGMENT_SHADER));
}

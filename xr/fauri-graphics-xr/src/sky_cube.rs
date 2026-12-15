//! The sky handed to the compositor as a layer of its own (`OxrSkyCube`): it is copied once into
//! the cube map OpenXR made for it, and from then on this renderer leaves it out of its image.
//! The compositor draws it at the display's rate, so it stays smooth when the renderer draws
//! every other frame (SpaceWarp), and its pixels are no longer shaded here.

use ash::vk;
use ash::vk::Handle as _;
use bevy::prelude::*;
use bevy_mod_openxr::sky_layer::OxrSkyCube;

use fauri_graphics_native::assets::GpuAssets;
use fauri_graphics_native::gpu::Gpu;

fn barrier(gpu: &Gpu, cb: vk::CommandBuffer, image: vk::Image, from: vk::ImageLayout, to: vk::ImageLayout) {
    let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(6);
    let all = vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::TRANSFER_WRITE | vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE;
    let barrier = vk::ImageMemoryBarrier::default()
        .image(image)
        .subresource_range(range)
        .old_layout(from)
        .new_layout(to)
        .src_access_mask(all)
        .dst_access_mask(all)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
    let stages = vk::PipelineStageFlags::ALL_COMMANDS;
    unsafe { gpu.device.cmd_pipeline_barrier(cb, stages, stages, vk::DependencyFlags::empty(), &[], &[], &[barrier]) };
}

/// Keeps the layer up to date with the frame's sky; true once the compositor shows it (the pass
/// then has a transparent background instead of the sky). `root`: the tracking space's rotation.
pub fn update(cube: &mut OxrSkyCube, gpu: &Gpu, assets: &GpuAssets, cb: vk::CommandBuffer, sky: Option<(AssetId<Image>, f32)>, root: Quat) -> bool {
    let Some((texture, brightness)) = sky.and_then(|(id, brightness)| Some((assets.textures.get(&id)?, brightness))) else {
        cube.request = None;
        return false;
    };
    let Some(size) = texture.cube else { return false };
    cube.request = Some(size);
    cube.scale = brightness;
    // The cube is fixed in the world; the layer wants it in the tracking space.
    let rotation = root.inverse();
    cube.orientation = openxr::Quaternionf { x: rotation.x, y: rotation.y, z: rotation.z, w: rotation.w };
    if let Some(index) = cube.acquired.filter(|_| !cube.filled && cube.size == size) {
        use vk::ImageLayout as L;
        let (source, target) = (texture.image.raw, vk::Image::from_raw(cube.images[index as usize]));
        // The renderer's sky (as Bevy's) looks the cube map up with z negated; the compositor
        // does not. So the copy is the cube mirrored in z: the side faces flipped left to
        // right, top and bottom flipped top to bottom, front and back swapped and flipped.
        let n = size as i32;
        let face = |layer: u32| vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).base_array_layer(layer).layer_count(1);
        let corners = |flip_x: bool, flip_y: bool| {
            let (x0, x1) = if flip_x { (n, 0) } else { (0, n) };
            let (y0, y1) = if flip_y { (n, 0) } else { (0, n) };
            [vk::Offset3D { x: x0, y: y0, z: 0 }, vk::Offset3D { x: x1, y: y1, z: 1 }]
        };
        // Target face <- (source face, flipped in x, flipped in y); faces: +X -X +Y -Y +Z -Z.
        let blits: Vec<vk::ImageBlit> = [(0, true, false), (1, true, false), (2, false, true), (3, false, true), (5, true, false), (4, true, false)]
            .into_iter()
            .enumerate()
            .map(|(target, (source, flip_x, flip_y))| {
                vk::ImageBlit::default()
                    .src_subresource(face(source))
                    .src_offsets(corners(flip_x, flip_y))
                    .dst_subresource(face(target as u32))
                    .dst_offsets(corners(false, false))
            })
            .collect();
        barrier(gpu, cb, source, L::SHADER_READ_ONLY_OPTIMAL, L::TRANSFER_SRC_OPTIMAL);
        barrier(gpu, cb, target, L::UNDEFINED, L::TRANSFER_DST_OPTIMAL);
        unsafe { gpu.device.cmd_blit_image(cb, source, L::TRANSFER_SRC_OPTIMAL, target, L::TRANSFER_DST_OPTIMAL, &blits, vk::Filter::NEAREST) };
        barrier(gpu, cb, source, L::TRANSFER_SRC_OPTIMAL, L::SHADER_READ_ONLY_OPTIMAL);
        barrier(gpu, cb, target, L::TRANSFER_DST_OPTIMAL, L::COLOR_ATTACHMENT_OPTIMAL);
        cube.filled = true;
    }
    cube.ready
}

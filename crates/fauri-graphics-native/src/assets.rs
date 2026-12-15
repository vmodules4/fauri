//! Meshes and textures of the native renderer on the GPU, uploaded from what `extract` captured.

use bevy::platform::collections::HashMap;

use ash::vk;
use bevy::prelude::*;
use gpu_allocator::MemoryLocation;

use crate::convert::{ImageData, MeshData};
use crate::extract::Captured;
use crate::gpu::{Buffer, Gpu, GpuImage};
use crate::materials::Materials;

pub struct GpuMesh {
    pub vertices: Buffer,
    /// Joint indices and weights (vertex buffer 1), skinned meshes only.
    pub skin: Option<Buffer>,
    pub indices: Buffer,
    pub count: u32,
    /// Bounding sphere: centre (xyz) and radius (w), local space.
    pub sphere: Vec4,
}

pub struct GpuTexture {
    pub image: GpuImage,
    /// Cube maps: the size of a face.
    pub cube: Option<u32>,
}

#[derive(Default)]
pub struct GpuAssets {
    pub meshes: HashMap<AssetId<Mesh>, GpuMesh>,
    pub textures: HashMap<AssetId<Image>, GpuTexture>,
    /// Upload sources, freed with the frame.
    staging: Vec<Buffer>,
}

impl GpuAssets {
    /// Records the uploads of everything captured this frame into `cb` (before the pass).
    pub fn apply(&mut self, gpu: &mut Gpu, cb: vk::CommandBuffer, captured: Captured, materials: &mut Materials) {
        for (id, data) in captured.meshes {
            if let Some(old) = self.meshes.remove(&id) {
                gpu.free_buffer(old.vertices);
                if let Some(skin) = old.skin {
                    gpu.free_buffer(skin);
                }
                gpu.free_buffer(old.indices);
            }
            if let Some(data) = data {
                let mesh = self.upload_mesh(gpu, cb, &data);
                self.meshes.insert(id, mesh);
            }
        }
        for (id, data) in captured.images {
            if let Some(old) = self.textures.remove(&id) {
                gpu.free_image(old.image);
            }
            if let Some(data) = data {
                let texture = self.upload_image(gpu, cb, &data);
                self.textures.insert(id, texture);
            }
            materials.texture_changed(id);
        }
        // Vertex / index data and textures are read by the pass after this.
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::VERTEX_ATTRIBUTE_READ | vk::AccessFlags::INDEX_READ);
        unsafe {
            gpu.device.cmd_pipeline_barrier(
                cb,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::VERTEX_INPUT,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
        for (id, data) in captured.materials {
            materials.set(id, data);
        }
    }

    /// Call after the frame's commands are submitted.
    pub fn end_frame(&mut self, gpu: &mut Gpu) {
        for buffer in self.staging.drain(..) {
            gpu.free_buffer(buffer);
        }
    }

    fn stage(&mut self, gpu: &mut Gpu, bytes: &[u8]) -> vk::Buffer {
        let mut staging = gpu.buffer(bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC, MemoryLocation::CpuToGpu, "staging");
        staging.mapped()[..bytes.len()].copy_from_slice(bytes);
        let raw = staging.raw;
        self.staging.push(staging);
        raw
    }

    fn upload_mesh(&mut self, gpu: &mut Gpu, cb: vk::CommandBuffer, data: &MeshData) -> GpuMesh {
        let vertex_bytes: &[u8] = bytemuck::cast_slice(&data.vertices);
        let index_bytes: &[u8] = bytemuck::cast_slice(&data.indices);
        let mut buffer = |bytes: &[u8], usage: vk::BufferUsageFlags| {
            let source = self.stage(gpu, bytes);
            let target = gpu.buffer(bytes.len() as u64, usage | vk::BufferUsageFlags::TRANSFER_DST, MemoryLocation::GpuOnly, "mesh");
            let region = vk::BufferCopy::default().size(bytes.len() as u64);
            unsafe { gpu.device.cmd_copy_buffer(cb, source, target.raw, &[region]) };
            target
        };
        let vertices = buffer(vertex_bytes, vk::BufferUsageFlags::VERTEX_BUFFER);
        let indices = buffer(index_bytes, vk::BufferUsageFlags::INDEX_BUFFER);
        let skin = data.skin.as_ref().map(|skin| buffer(bytemuck::cast_slice(skin), vk::BufferUsageFlags::VERTEX_BUFFER));
        GpuMesh { vertices, skin, indices, count: data.indices.len() as u32, sphere: data.sphere }
    }

    /// A texture the caller owns (not an asset).
    pub fn upload_standalone(&mut self, gpu: &mut Gpu, cb: vk::CommandBuffer, data: &ImageData) -> GpuImage {
        self.upload_image(gpu, cb, data).image
    }

    /// Uploads level 0 of every layer, builds the mip chain with blits (so minified textures
    /// neither shimmer nor waste bandwidth) and leaves the image ready for sampling.
    fn upload_image(&mut self, gpu: &mut Gpu, cb: vk::CommandBuffer, data: &ImageData) -> GpuTexture {
        let mips = 32 - data.size.x.max(data.size.y).max(1).leading_zeros();
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(data.format)
            .extent(vk::Extent3D { width: data.size.x, height: data.size.y, depth: 1 })
            .mip_levels(mips)
            .array_layers(data.layers)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST)
            .flags(if data.cube { vk::ImageCreateFlags::CUBE_COMPATIBLE } else { vk::ImageCreateFlags::empty() });
        let view_type = match (data.cube, data.layers) {
            (true, _) => vk::ImageViewType::CUBE,
            (false, 1) => vk::ImageViewType::TYPE_2D,
            (false, _) => vk::ImageViewType::TYPE_2D_ARRAY,
        };
        let image = gpu.image(&info, view_type, vk::ImageAspectFlags::COLOR, "texture");
        let source = self.stage(gpu, &data.data);
        crate::mips::upload(gpu, cb, source, image.raw, data, mips);
        GpuTexture { image, cube: data.cube.then_some(data.size.x) }
    }
}

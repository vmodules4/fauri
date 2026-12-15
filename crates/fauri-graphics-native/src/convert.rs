//! Bevy meshes and images turned into what the native renderer uploads.

use ash::vk;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

/// One vertex as the shaders read it (vertex buffer 0).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// Skinning of one vertex (vertex buffer 1, skinned meshes only).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinVertex {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub skin: Option<Vec<SkinVertex>>,
    pub indices: Vec<u32>,
    /// Bounding sphere: centre (xyz) and radius (w), local space.
    pub sphere: Vec4,
}

pub struct ImageData {
    pub size: UVec2,
    pub layers: u32,
    pub cube: bool,
    pub format: vk::Format,
    pub data: Vec<u8>,
}

pub fn mesh_data(mesh: &Mesh) -> Option<MeshData> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return None;
    };
    let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(normals)) => Some(normals),
        _ => None,
    };
    let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(uvs)) => Some(uvs),
        _ => None,
    };
    let vertices = positions
        .iter()
        .enumerate()
        .map(|(i, &position)| Vertex {
            position,
            normal: normals.and_then(|n| n.get(i).copied()).unwrap_or([0.0, 0.0, 1.0]),
            uv: uvs.and_then(|u| u.get(i).copied()).unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    let skin = match (mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)) {
        (Some(VertexAttributeValues::Uint16x4(joints)), Some(VertexAttributeValues::Float32x4(weights))) => {
            Some(joints.iter().zip(weights).map(|(&joints, &weights)| SkinVertex { joints, weights }).collect())
        }
        _ => None,
    };
    let indices = match mesh.indices() {
        Some(Indices::U16(indices)) => indices.iter().map(|&i| i as u32).collect(),
        Some(Indices::U32(indices)) => indices.clone(),
        None => (0..vertices.len() as u32).collect(),
    };
    let (min, max) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(min, max), &p| (min.min(Vec3::from(p)), max.max(Vec3::from(p))));
    let center = (min + max) * 0.5;
    let radius = positions.iter().map(|&p| Vec3::from(p).distance(center)).fold(0.0, f32::max);
    (!indices.is_empty()).then_some(MeshData { vertices, skin, indices, sphere: center.extend(radius) })
}

pub fn image_data(image: &Image) -> Option<ImageData> {
    use bevy::render::render_resource::{TextureFormat, TextureViewDimension};
    let format = match image.texture_descriptor.format {
        TextureFormat::Rgba8UnormSrgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::R8Unorm => vk::Format::R8_UNORM,
        other => {
            // Bevy's own lookup tables and the like; art is expected in 8-bit formats.
            debug!("native renderer: image format {other:?} not supported");
            return None;
        }
    };
    let size = image.texture_descriptor.size;
    let cube = image.texture_view_descriptor.as_ref().is_some_and(|view| view.dimension == Some(TextureViewDimension::Cube));
    Some(ImageData {
        size: UVec2::new(size.width, size.height),
        layers: size.depth_or_array_layers,
        cube,
        format,
        // Level 0 only: source images are expected to have a single mip level.
        data: image.data.clone()?,
    })
}

//! A material's parameters by name: the shader's uniform struct (binding 0 of the material's
//! group) says each member's name, type and offset; the material file gives values by name
//! (`params: map[("density", [0.75]), ("color", [1.0, 0.5, 0.2, 1.0])]`), laid out here into
//! the block both renderers bind.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::material::MAX_PARAMS;

/// Bytes of the parameter block.
pub const BLOCK_BYTES: usize = MAX_PARAMS * 16;

/// What a member holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scalar {
    F32,
    I32,
    U32,
}

/// One member of the shader's parameter struct.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    pub offset: u32,
    /// Components: 1 for a scalar, 2..=4 for a vector.
    pub count: u32,
    pub scalar: Scalar,
}

/// The members of the uniform at binding 0 of the material's group, in order. `source` is the
/// shader as written (`#import fauri`); `path` names it in errors.
pub fn members(source: &str, path: &str) -> Result<Vec<Member>, String> {
    let module = fauri_graphics_native::compose_material_shader(source, path, fauri_graphics_native::ShaderVariant::default())?;
    members_of(&module).ok_or_else(|| format!("{path}: no uniform struct at binding 0 of the material's group"))
}

fn members_of(module: &naga::Module) -> Option<Vec<Member>> {
    let group = fauri_graphics_native::MATERIAL_BIND_GROUP;
    let (_, global) = module.global_variables.iter().find(|(_, global)| {
        global.space == naga::AddressSpace::Uniform && global.binding.as_ref().is_some_and(|binding| binding.group == group && binding.binding == 0)
    })?;
    let naga::TypeInner::Struct { members, .. } = &module.types[global.ty].inner else { return None };
    let kind = |ty: naga::Handle<naga::Type>| match &module.types[ty].inner {
        naga::TypeInner::Scalar(scalar) => Some((1, *scalar)),
        naga::TypeInner::Vector { size, scalar } => Some((*size as u32, *scalar)),
        _ => None,
    };
    let scalar = |scalar: naga::Scalar| match (scalar.kind, scalar.width) {
        (naga::ScalarKind::Float, 4) => Some(Scalar::F32),
        (naga::ScalarKind::Sint, 4) => Some(Scalar::I32),
        (naga::ScalarKind::Uint, 4) => Some(Scalar::U32),
        _ => None,
    };
    Some(
        members
            .iter()
            .filter_map(|member| {
                let (count, kind) = kind(member.ty)?;
                Some(Member { name: member.name.clone()?, offset: member.offset, count, scalar: scalar(kind)? })
            })
            .collect(),
    )
}

/// The block for `values` laid out by `members` (members without a value are zero), and what
/// did not fit: a name the shader does not have, a value of the wrong length.
pub fn pack(members: &[Member], values: &HashMap<String, Vec<f32>>) -> ([Vec4; MAX_PARAMS], Vec<String>) {
    let mut bytes = [0u8; BLOCK_BYTES];
    let mut problems = Vec::new();
    for (name, value) in values {
        let Some(member) = members.iter().find(|member| &member.name == name) else {
            problems.push(format!("the shader has no parameter `{name}`"));
            continue;
        };
        if value.len() != member.count as usize {
            problems.push(format!("`{name}` takes {} number(s), the file gives {}", member.count, value.len()));
        }
        for (i, number) in value.iter().take(member.count as usize).enumerate() {
            let at = member.offset as usize + 4 * i;
            if at + 4 > BLOCK_BYTES {
                problems.push(format!("`{name}` lies past the {BLOCK_BYTES} bytes of parameters"));
                break;
            }
            let word = match member.scalar {
                Scalar::F32 => number.to_bits(),
                Scalar::I32 => (*number as i32) as u32,
                Scalar::U32 => *number as u32,
            };
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    problems.sort();
    let floats: Vec<f32> = bytes.chunks_exact(4).map(|word| f32::from_bits(u32::from_le_bytes(word.try_into().expect("4 bytes")))).collect();
    let block = std::array::from_fn(|i| Vec4::from_slice(&floats[4 * i..4 * i + 4]));
    (block, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = "#import fauri
struct Material { color: vec4<f32>, density: f32, count: u32, scroll: vec2<f32> }
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material: Material;
@vertex fn vertex(v: fauri::VertexIn) -> fauri::VertexOut { return fauri::standard_vertex(v); }
@fragment fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> { return material.color * material.density; }";

    #[test]
    fn members_by_offset() {
        let members = members(SHADER, "test.wgsl").expect("compiles");
        let summary: Vec<_> = members.iter().map(|m| (m.name.as_str(), m.offset, m.count)).collect();
        assert_eq!(summary, [("color", 0, 4), ("density", 16, 1), ("count", 20, 1), ("scroll", 24, 2)]);
        assert_eq!(members[2].scalar, Scalar::U32);
    }

    #[test]
    fn values_by_name() {
        let members = members(SHADER, "test.wgsl").expect("compiles");
        let values = HashMap::from_iter([
            ("color".to_owned(), vec![1.0, 0.5, 0.25, 1.0]),
            ("scroll".to_owned(), vec![0.1, 0.2]),
            ("count".to_owned(), vec![3.0]),
            ("missing".to_owned(), vec![1.0]),
            ("density".to_owned(), vec![1.0, 2.0]),
        ]);
        let (block, problems) = pack(&members, &values);
        assert_eq!(block[0], Vec4::new(1.0, 0.5, 0.25, 1.0));
        assert_eq!(block[1].x, 1.0);
        assert_eq!(block[1].y.to_bits(), 3);
        assert_eq!((block[1].z, block[1].w), (0.1, 0.2));
        assert_eq!(block[2], Vec4::ZERO);
        assert_eq!(problems, ["`density` takes 1 number(s), the file gives 2", "the shader has no parameter `missing`"]);
    }
}

//! URP Lit / Simple Lit / Unlit materials -> Bevy `StandardMaterial`:
//!
//! * base map x base colour (sRGB), tiling and offset -> `uv_transform` (V flipped);
//! * metallic; smoothness -> perceptual roughness `1 - smoothness`;
//! * `_EMISSION`: emission map x emission colour (HDR, linearised as Unity does);
//! * `_Surface` / `_Blend` / `_AlphaClip` -> opaque, mask (`_Cutoff`), blend, premultiplied,
//!   additive or multiply;
//! * `_Cull` off -> double sided (no culling);
//! * Unlit -> `unlit`.
//!
//! Not carried over (none of the imported materials use them; each is reported): normal,
//! occlusion, metallic and detail maps, smoothness from the albedo alpha, the specular
//! workflow.

use bevy::math::{Affine2, Vec2};
use bevy::prelude::*;

use super::material::{UnityMaterial, linear_color};
use super::textures::Textures;

pub fn is_urp(shader: &str) -> bool {
    matches!(
        shader,
        "Universal Render Pipeline/Lit" | "Universal Render Pipeline/Simple Lit" | "Universal Render Pipeline/Unlit" | "Universal Render Pipeline/Baked Lit"
    )
}

/// The material, and warnings about what was left out.
pub fn convert(unity: &UnityMaterial, textures: &mut Textures, server: &AssetServer) -> Result<(StandardMaterial, Vec<String>), String> {
    let mut warnings = Vec::new();
    let mut texture = |name: &str| -> Result<Option<Handle<Image>>, String> {
        match unity.texture(name) {
            Some(slot) => Ok(Some(server.load(textures.convert(slot.guid.as_deref().unwrap())?))),
            None => Ok(None),
        }
    };
    let base = unity.color("_BaseColor", [1.0; 4]);
    let mut material = StandardMaterial {
        base_color: Color::srgba(base[0], base[1], base[2], base[3]),
        base_color_texture: texture("_BaseMap")?,
        unlit: unity.shader == "Universal Render Pipeline/Unlit",
        metallic: unity.float("_Metallic", 0.0),
        perceptual_roughness: 1.0 - unity.float("_Smoothness", 0.5),
        ..default()
    };
    if let Some(slot) = unity.texture("_BaseMap") {
        if slot.scale != [1.0, 1.0] || slot.offset != [0.0, 0.0] {
            // Unity's V runs up, Bevy's down: v' = v * s + (1 - s - o).
            let (s, o) = (Vec2::from(slot.scale), Vec2::from(slot.offset));
            material.uv_transform = Affine2::from_scale_angle_translation(s, 0.0, Vec2::new(o.x, 1.0 - s.y - o.y));
        }
    }
    if unity.has_keyword("_EMISSION") {
        let emission = linear_color(unity.color("_EmissionColor", [0.0, 0.0, 0.0, 1.0]));
        material.emissive = LinearRgba::rgb(emission[0], emission[1], emission[2]);
        material.emissive_texture = texture("_EmissionMap")?;
    }
    let clip = unity.float("_AlphaClip", 0.0) != 0.0;
    material.alpha_mode = match (unity.float("_Surface", 0.0) as i32, unity.float("_Blend", 0.0) as i32) {
        (0, _) if clip => AlphaMode::Mask(unity.float("_Cutoff", 0.5)),
        (0, _) => AlphaMode::Opaque,
        (_, 1) => AlphaMode::Premultiplied,
        (_, 2) => AlphaMode::Add,
        (_, 3) => AlphaMode::Multiply,
        _ => AlphaMode::Blend,
    };
    if unity.float("_Cull", 2.0) == 0.0 {
        material.double_sided = true;
        material.cull_mode = None;
    }
    for (slot, what) in [("_BumpMap", "normal map"), ("_OcclusionMap", "occlusion map"), ("_MetallicGlossMap", "metallic map"), ("_DetailAlbedoMap", "detail map")] {
        if unity.texture(slot).is_some() {
            warnings.push(format!("{}: {what} not carried over", unity.name));
        }
    }
    if unity.float("_SmoothnessTextureChannel", 0.0) != 0.0 {
        warnings.push(format!("{}: smoothness from the albedo alpha not carried over", unity.name));
    }
    if unity.float("_WorkflowMode", 1.0) == 0.0 {
        warnings.push(format!("{}: specular workflow converted as metallic", unity.name));
    }
    Ok((material, warnings))
}

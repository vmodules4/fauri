//! glTF materials -> `StandardMaterial` files (`materials/<name>.bsn`) and their textures
//! (`textures/<image name>.<png|jpg>`); a material with a shader component from Skein
//! (`shader::<stem>`) -> an `eng_material::ShaderMaterial` file (`shader_material.rs`); a material
//! made of shader nodes the add-on wrote out (`eng_nodes`) -> a generated shader (`nodes`); a material
//! whose extras name a file (`bsn_material`, the game's own material types) is referenced by
//! that path, untouched.
//!
//! Carried over: base colour and texture, metallic and roughness factors, emission (with
//! `KHR_materials_emissive_strength`) and its texture, alpha mode, double sided, unlit.
//! Reported, not carried (the Quest renderer has none of them): normal, occlusion and
//! metallic-roughness maps, texture transforms.

use std::collections::HashMap;
use std::path::Path;

use bevy::prelude::*;
use serde_json::Value;

use crate::unity::import::MaterialRef;
use super::types::Types;
use crate::unity::writer::Writer;

#[derive(Default)]
pub struct Materials {
    /// The game's folder: a material made of nodes names its images from there.
    pub base: std::path::PathBuf,
    converted: HashMap<Option<usize>, MaterialRef>,
    images: HashMap<usize, String>,
    pub notes: Vec<String>,
}

impl Materials {
    /// `base`: the game's folder.
    pub fn new(base: &Path) -> Self {
        Self { base: base.to_path_buf(), ..Default::default() }
    }

    pub fn get(&mut self, material: gltf::Material, blob: &[u8], writer: &mut Writer, assets: &Path, types: &Types) -> Result<MaterialRef, String> {
        if let Some(found) = self.converted.get(&material.index()) {
            return Ok(found.clone());
        }
        let converted = self.convert(&material, blob, writer, assets, types)?;
        self.converted.insert(material.index(), converted.clone());
        Ok(converted)
    }

    fn convert(&mut self, material: &gltf::Material, blob: &[u8], writer: &mut Writer, assets: &Path, types: &Types) -> Result<MaterialRef, String> {
        let name = material.name().unwrap_or("default").replace(['/', '\\'], "_");
        if let Some((type_path, value)) = shader_component(material) {
            let schema = types.entry(&type_path).ok_or(format!("material {name:?}: type {type_path} not in types.json (fetch the registry again)"))?;
            let file = format!("materials/{name}.bsn");
            let text = super::shader_material::write(&name, schema, &value).map_err(|error| format!("material {name:?}: {error}"))?;
            writer.write(&file, &text)?;
            return Ok(MaterialRef::Custom(super::shader_material::MATERIAL.into(), file));
        }
        let extras: Option<Value> = material.extras().as_ref().and_then(|raw| serde_json::from_str(raw.get()).ok());
        if let Some(nodes) = extras.as_ref().and_then(|e| e.get(super::nodes::EXTRA)).and_then(Value::as_str) {
            return super::nodes::convert(&name, nodes, writer, assets, &self.base).map_err(|error| format!("material {name:?}: {error}"));
        }
        if let Some(path) = extras.as_ref().and_then(|e| e.get("bsn_material")).and_then(Value::as_str) {
            let header = std::fs::read_to_string(assets.join(path)).map_err(|error| format!("material {name:?}: {path}: {error}"))?;
            let type_path = header.lines().next().and_then(|l| l.strip_prefix("// jackdaw asset ")).ok_or(format!("{path}: no `// jackdaw asset` line"))?;
            return Ok(MaterialRef::Custom(type_path.trim().to_owned(), path.to_owned()));
        }
        let pbr = material.pbr_metallic_roughness();
        let [r, g, b, a] = pbr.base_color_factor();
        let strength = material.emissive_strength().unwrap_or(1.0);
        let [er, eg, eb] = material.emissive_factor();
        let mut standard = StandardMaterial {
            base_color: Color::Srgba(srgba(r, g, b, a)),
            metallic: pbr.metallic_factor(),
            perceptual_roughness: pbr.roughness_factor(),
            emissive: LinearRgba::rgb(er * strength, eg * strength, eb * strength),
            unlit: material.unlit(),
            double_sided: material.double_sided(),
            alpha_mode: match material.alpha_mode() {
                gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
                gltf::material::AlphaMode::Mask => AlphaMode::Mask(material.alpha_cutoff().unwrap_or(0.5)),
                gltf::material::AlphaMode::Blend => AlphaMode::Blend,
            },
            ..default()
        };
        if material.double_sided() {
            standard.cull_mode = None;
        }
        if let Some(info) = pbr.base_color_texture() {
            standard.base_color_texture = Some(writer.load(&self.image(&info.texture(), blob, assets, &name)?));
            self.transform_note(&name, info.texture_transform().is_some());
        }
        if let Some(info) = material.emissive_texture() {
            standard.emissive_texture = Some(writer.load(&self.image(&info.texture(), blob, assets, &name)?));
        }
        for (present, what) in [
            (material.normal_texture().is_some(), "normal map"),
            (material.occlusion_texture().is_some(), "occlusion map"),
            (pbr.metallic_roughness_texture().is_some(), "metallic-roughness map"),
        ] {
            if present {
                self.notes.push(format!("material {name:?}: {what} not carried over"));
            }
        }
        let handle = writer.standard_material(&format!("materials/{name}.bsn"), standard)?;
        Ok(MaterialRef::Standard(handle))
    }

}

/// The material's shader component from Skein (`shader::<stem>`), if it has one.
fn shader_component(material: &gltf::Material) -> Option<(String, Value)> {
    let list = material.extensions()?.get("BEVY_skein")?.get("components")?.as_array()?;
    list.iter().filter_map(Value::as_object).flat_map(|one| one.iter()).find(|(key, _)| key.starts_with("shader::")).map(|(k, v)| (k.clone(), v.clone()))
}

/// A linear glTF colour factor as sRGB; a value within float noise of a short decimal is that
/// decimal (1.0 stays 1.0, not 0.99999994), others keep their precision.
pub(super) fn srgba(r: f32, g: f32, b: f32, a: f32) -> Srgba {
    let round = |v: f32| {
        let short = (v * 1e4).round() / 1e4;
        if (v - short).abs() < 1e-6 { short } else { v }
    };
    let c = Srgba::from(LinearRgba::new(r, g, b, a));
    Srgba::new(round(c.red), round(c.green), round(c.blue), round(c.alpha))
}

impl Materials {
    fn transform_note(&mut self, name: &str, present: bool) {
        if present {
            self.notes.push(format!("material {name:?}: texture transform not carried over"));
        }
    }

    /// The texture's image written under `textures/` (unless the same bytes are there already).
    fn image(&mut self, texture: &gltf::Texture, blob: &[u8], assets: &Path, material: &str) -> Result<String, String> {
        let image = texture.source();
        if let Some(path) = self.images.get(&image.index()) {
            return Ok(path.clone());
        }
        let gltf::image::Source::View { view, mime_type } = image.source() else {
            return Err(format!("material {material:?}: image {} is a separate file (export as .glb)", image.index()));
        };
        let extension = if mime_type == "image/jpeg" { "jpg" } else { "png" };
        let stem = image.name().map(str::to_owned).unwrap_or_else(|| format!("{material}_{}", image.index()));
        let file = format!("textures/{}.{extension}", stem.replace(['/', '\\'], "_"));
        let bytes = &blob[view.offset()..view.offset() + view.length()];
        let path = assets.join(&file);
        if std::fs::read(&path).ok().as_deref() != Some(bytes) {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        self.images.insert(image.index(), file.clone());
        Ok(file)
    }
}

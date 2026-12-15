//! Hover / selection highlight of 3D models, after the original's `RayInteractablesSelector`
//! and `ItemLineworkOutline`: the renderers of the hovered object move to the "Selected"
//! rendering layer, which the Linework Lite "Free Outline" feature outlines (white, 30% alpha,
//! 5 px, extruded along the normals in clip space). On top of that the model is darkened a
//! little.
//!
//! Put [`Highlight`] on the root of a model; every opaque mesh below it (text excluded, as the
//! original excludes TextMeshPro, sprites and particles) gets an outline draw and a darkened
//! material while it is on.

use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

use fauri_graphics_native::{Cull, CustomState, NO_TEXTURES, NativeMaterialApp, NativeMaterialDesc, NativeShader, std140};

use crate::text::{Label3d, LabelOutline};

/// Bevy's renderer: the shader embedded in this crate (registered by `plugin`).
const SHADER: &str = "embedded://fauri_ui_core/shaders/hover_outline.wgsl";

/// The same file for the native renderer (`fauri_graphics_native`, when the app has it), reading
/// [`OutlineUniform`] (std140). Drawn blended, front faces culled, without depth writes.
const SOURCE: &str = include_str!("shaders/hover_outline.wgsl");

/// Linework "Free Outline Settings" of the original: colour (2, 2, 2, 0.298) - clamped to
/// white on a non-HDR target - and a width of 5 pixels.
const OUTLINE_COLOR: Vec4 = Vec4::new(1.0, 1.0, 1.0, 0.298);
const OUTLINE_WIDTH_PIXELS: f32 = 5.0;
/// Small models (pieces on a game board, say): half the width.
const THIN_OUTLINE_WIDTH_PIXELS: f32 = 2.5;
/// Colour multiplier of a highlighted model.
const DARKEN: f32 = 0.8;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Highlight {
    pub on: bool,
    /// Half-width outline, for small models.
    pub thin: bool,
}

impl Highlight {
    pub const OFF: Self = Self { on: false, thin: false };
    pub const ON: Self = Self { on: true, thin: false };
    pub const THIN: Self = Self { on: true, thin: true };
}

/// The outline draw added under a mesh entity.
#[derive(Component)]
struct OutlineDraw;

/// A mesh entity under a highlighted root: its outline draw and its normal material.
#[derive(Component)]
struct Highlighted {
    outline: Entity,
    original: Handle<StandardMaterial>,
}

#[derive(Resource, Default)]
struct HighlightAssets {
    outline: Handle<HoverOutlineMaterial>,
    thin_outline: Handle<HoverOutlineMaterial>,
    darkened: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
}

pub(crate) fn plugin(app: &mut App) {
    fauri_shader_api::add_shader_api(app);
    bevy::asset::embedded_asset!(app, "shaders/hover_outline.wgsl");
    app.add_plugins(MaterialPlugin::<HoverOutlineMaterial>::default())
        .add_native_material::<HoverOutlineMaterial>(NativeMaterialDesc {
            shader: NativeShader::Text(SOURCE),
            skinned: false,
            uniform: |material| std140(&material.uniform),
            textures: |_| NO_TEXTURES,
            state: |_| CustomState::translucent(Cull::Front, 0.0),
        })
        .init_resource::<HighlightAssets>()
        .add_systems(Startup, |mut assets: ResMut<HighlightAssets>, mut materials: ResMut<Assets<HoverOutlineMaterial>>| {
            let mut outline = |width| {
                materials.add(HoverOutlineMaterial {
                    uniform: OutlineUniform { color: OUTLINE_COLOR, width, padding: Vec3::ZERO },
                })
            };
            assets.outline = outline(OUTLINE_WIDTH_PIXELS);
            assets.thin_outline = outline(THIN_OUTLINE_WIDTH_PIXELS);
        })
        .add_systems(PostUpdate, apply_highlights);
}

#[allow(clippy::type_complexity)]
fn apply_highlights(
    mut commands: Commands,
    mut assets: ResMut<HighlightAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    roots: Query<(Entity, &Highlight)>,
    children: Query<&Children>,
    meshes: Query<
        (&Mesh3d, &MeshMaterial3d<StandardMaterial>, Option<&Highlighted>),
        (Without<OutlineDraw>, Without<Label3d>, Without<LabelOutline>),
    >,
    highlighted: Query<(Entity, &Highlighted)>,
    mut seen: Local<Vec<Entity>>,
) {
    seen.clear();
    for (root, highlight) in &roots {
        if !highlight.on {
            continue;
        }
        for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
            let Ok((mesh, material, state)) = meshes.get(entity) else {
                continue;
            };
            seen.push(entity);
            if state.is_some() {
                continue;
            }
            let Some(base) = materials.get(&material.0) else {
                continue;
            };
            if base.alpha_mode != AlphaMode::Opaque {
                continue;
            }
            let darkened = match assets.darkened.get(&material.0.id()) {
                Some(handle) => handle.clone(),
                None => {
                    let mut dark = base.clone();
                    let color = dark.base_color.to_linear();
                    dark.base_color =
                        LinearRgba::new(color.red * DARKEN, color.green * DARKEN, color.blue * DARKEN, color.alpha).into();
                    let handle = materials.add(dark);
                    assets.darkened.insert(material.0.id(), handle.clone());
                    handle
                }
            };
            let outline_material = if highlight.thin { assets.thin_outline.clone() } else { assets.outline.clone() };
            let outline = commands
                .spawn((OutlineDraw, Mesh3d(mesh.0.clone()), MeshMaterial3d(outline_material), ChildOf(entity)))
                .id();
            commands
                .entity(entity)
                .insert((Highlighted { outline, original: material.0.clone() }, MeshMaterial3d(darkened)));
        }
    }
    // Everything no longer under a highlighted root goes back to normal.
    for (entity, state) in &highlighted {
        if !seen.contains(&entity) {
            commands.entity(state.outline).try_despawn();
            if let Ok(mut entity) = commands.get_entity(entity) {
                entity.remove::<Highlighted>().insert(MeshMaterial3d(state.original.clone()));
            }
        }
    }
}

#[derive(ShaderType, Clone, Copy)]
pub struct OutlineUniform {
    pub color: Vec4,
    /// Pixels.
    pub width: f32,
    pub padding: Vec3,
}

/// Port of Linework Lite `Free Outline` pass 4, "Normal Vector (CS)", with the "cull front
/// faces" masking strategy: the back faces of the model, pushed out along the screen-space
/// normal, show only around the silhouette.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct HoverOutlineMaterial {
    #[uniform(0)]
    pub uniform: OutlineUniform,
}

impl Material for HoverOutlineMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(Face::Front);
        fauri_shader_api::api_pipeline(descriptor, layout)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// `SHADER` is the path `embedded_asset!` derives for the file registered in `plugin`.
    #[test]
    fn shader_path_matches_the_embedded_one() {
        let registered = bevy::asset::io::embedded::_embedded_asset_path(
            "fauri_ui_core",
            "src".as_ref(),
            file!().as_ref(),
            "shaders/hover_outline.wgsl".as_ref(),
        );
        let path = format!("embedded://{}", registered.to_string_lossy().replace('\\', "/"));
        assert_eq!(path, super::SHADER);
    }

    /// The native renderer compiles the shader at start-up (on a headset, a phone); this
    /// catches its errors on the PC.
    #[test]
    fn shader_compiles_for_the_native_renderer() {
        fauri_graphics_native::validate_material_shader(super::SOURCE, "hover_outline.wgsl");
    }
}

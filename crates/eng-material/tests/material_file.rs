//! A material file loads as a `ShaderMaterial`: shader path, state, parameters, texture slots.

use bevy::asset::ReflectHandle;
use bevy::prelude::*;
use bevy::shader::Shader;
use eng_material::{MaterialBlend, MaterialCull, ShaderMaterial};
use eng_scene::SceneMaterialApp;

#[test]
fn material_file_loads() {
    let mut app = App::new();
    let assets = format!("{}/tests/assets", env!("CARGO_MANIFEST_DIR"));
    app.add_plugins((MinimalPlugins, AssetPlugin { file_path: assets, ..default() }))
        .init_asset::<Shader>()
        .init_asset::<Image>()
        .init_asset::<ShaderMaterial>()
        .register_type::<Handle<Shader>>()
        .register_type_data::<Handle<Shader>, ReflectHandle>()
        .register_type::<Handle<Image>>()
        .register_type_data::<Handle<Image>, ReflectHandle>()
        .register_type::<MaterialBlend>()
        .register_type::<MaterialCull>()
        .add_scene_material::<ShaderMaterial>();
    let handle: Handle<ShaderMaterial> = app.world().resource::<AssetServer>().load("materials/glow.bsn");
    for _ in 0..500 {
        app.update();
        if app.world().resource::<Assets<ShaderMaterial>>().contains(&handle) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let materials = app.world().resource::<Assets<ShaderMaterial>>();
    let material = materials.get(&handle).expect("the material file loads");
    assert_eq!(material.shader.path().map(|path| path.to_string()).as_deref(), Some("shaders/glow.wgsl"));
    assert_eq!((material.blend, material.cull, material.depth_write, material.order), (MaterialBlend::Add, MaterialCull::None, false, 2.0));
    assert_eq!(material.params, vec![Vec4::new(1.0, 0.5, 0.25, 1.0), Vec4::new(3.0, 0.0, 0.0, 0.0)]);
    assert_eq!(material.block()[1], Vec4::new(3.0, 0.0, 0.0, 0.0));
    assert_eq!(material.block()[2], Vec4::ZERO);
    assert!(material.texture0.is_none());
    assert_eq!(material.texture1.as_ref().and_then(|texture| texture.path()).map(|path| path.to_string()).as_deref(), Some("textures/noise.png"));
}

//! The generator on graphs as Blender exports them (`test_flame.json`, `test_glow.json`: the
//! candle flame and the candle glow of a game rebuilt of nodes) and on small graphs written
//! here. Every shader made is compiled as the native renderer compiles it.

use serde_json::{Value, json};

use super::{convert, generate};
use super::surface::Blend;

const FLAME: &str = include_str!("test_flame.json");
const GLOW: &str = include_str!("test_glow.json");

fn compiles(shader: &str) {
    eng_graphics_native::validate_material_shader(shader, "generated.wgsl");
}

/// A graph of `nodes` whose surface is the first output of `last`.
fn graph(last: &str, out: &str, nodes: Value) -> String {
    json!({ "cull": true, "surface": [last, out], "nodes": nodes }).to_string()
}

fn emission(color: Value) -> Value {
    json!({ "type": "EMISSION", "in": { "Color": color, "Strength": { "value": 1.0 } } })
}

#[test]
fn a_textured_unlit_surface() {
    let made = generate(FLAME).unwrap();
    assert_eq!(made.blend, Blend::Opaque);
    assert_eq!(made.params, [("color".to_owned(), vec![0.7993376851081848, 0.7993376851081848, 0.7993376851081848, 1.0])]);
    assert_eq!(made.images, ["assets/textures/noise.png"]);
    assert!(made.shader.contains("textureSample(eng::texture0, eng::sampler0, in.uv)"), "{}", made.shader);
    assert!(made.shader.contains("return vec4<f32>("), "{}", made.shader);
    compiles(&made.shader);
}

#[test]
fn a_glow_turned_to_the_camera_and_added() {
    let made = generate(GLOW).unwrap();
    assert_eq!(made.blend, Blend::Added);
    let names: Vec<&str> = made.params.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["camera_offset", "color", "core_color", "core_size", "falloff", "flicker", "flicker_speed", "intensity"]);
    // The flicker is the vertices' work, carried to the fragments; the quad faces the camera.
    assert!(made.shader.contains("@interpolate(flat) h1: f32"), "{}", made.shader);
    assert!(made.shader.contains("eng::camera_right(v) * v.position.x * size"), "{}", made.shader);
    assert!(made.shader.contains("return eng::additive("), "{}", made.shader);
    let fragment = made.shader.split("@fragment").nth(1).unwrap();
    assert!(!fragment.contains("sin("), "the wave is computed a pixel:\n{fragment}");
    compiles(&made.shader);
}

#[test]
fn another_value_is_the_same_shader() {
    let mut other: Value = serde_json::from_str(FLAME).unwrap();
    other["nodes"]["Color"]["set"]["value"] = json!([0.1, 0.2, 0.3, 1.0]);
    let (first, second) = (generate(FLAME).unwrap(), generate(&other.to_string()).unwrap());
    assert_eq!(first.shader, second.shader);
    assert_eq!(second.params[0].1, [0.1, 0.2, 0.3, 1.0]);
}

#[test]
fn a_surface_mixed_with_nothing_is_blended() {
    let made = generate(&graph("Mix", "Shader", json!({
        "Mix": { "type": "MIX_SHADER", "in": { "Fac": { "value": 0.5, "from": ["Image", "Alpha"] }, "Shader": { "from": ["Clear", "BSDF"] }, "Shader_001": { "from": ["Light", "Emission"] } } },
        "Clear": { "type": "BSDF_TRANSPARENT", "in": { "Color": { "value": [1.0, 1.0, 1.0, 1.0] } } },
        "Light": emission(json!({ "value": [1.0, 1.0, 1.0, 1.0], "from": ["Image", "Color"] })),
        "Image": { "type": "TEX_IMAGE", "set": { "image": "art/smoke.png" }, "in": { "Vector": { "value": [0.0, 0.0, 0.0] } } },
    })))
    .unwrap();
    assert_eq!(made.blend, Blend::Mixed);
    assert!(made.shader.contains("let alpha = saturate(1.0 - "), "{}", made.shader);
    compiles(&made.shader);
}

#[test]
fn the_other_nodes_compile() {
    // A lit colour ramp read by the height over the scene, with scrolling coordinates.
    let made = generate(&graph("Diffuse", "BSDF", json!({
        "Diffuse": { "type": "BSDF_DIFFUSE", "in": { "Color": { "value": [1.0, 1.0, 1.0, 1.0], "from": ["Blend", "Result_Color"] } } },
        "Blend": { "type": "MIX", "set": { "data_type": "RGBA", "blend_type": "SCREEN", "clamp_factor": true, "clamp_result": true, "factor_mode": "UNIFORM" },
                   "in": { "Factor_Float": { "value": 0.5, "from": ["Range", "Result"] }, "A_Color": { "value": [1.0, 1.0, 1.0, 1.0], "from": ["Ramp", "Color"] }, "B_Color": { "value": [1.0, 1.0, 1.0, 1.0], "from": ["Image", "Color"] } } },
        "Ramp": { "type": "VALTORGB", "set": { "interpolation": "EASE", "stops": [[0.1, [0.0, 0.0, 0.0, 1.0]], [0.9, [1.0, 0.5, 0.2, 1.0]]] }, "in": { "Fac": { "value": 0.5, "from": ["Parts", "Z"] } } },
        "Parts": { "type": "SEPXYZ", "in": { "Vector": { "value": [0.0, 0.0, 0.0], "from": ["Place", "Position"] } } },
        "Place": { "type": "NEW_GEOMETRY", "in": {} },
        "Range": { "type": "MAP_RANGE", "set": { "data_type": "FLOAT", "interpolation_type": "LINEAR", "clamp": true },
                   "in": { "Value": { "value": 0.0, "from": ["Above", "Value"] }, "From Min": { "value": 0.0 }, "From Max": { "value": 0.35, "from": ["Thick", "Value"] }, "To Min": { "value": 0.0 }, "To Max": { "value": 1.0 } } },
        "Above": { "type": "MATH", "set": { "operation": "SUBTRACT", "use_clamp": false }, "in": { "Value": { "value": 0.0, "from": ["Parts", "Z"] }, "Value_001": { "value": 0.0, "from": ["Behind", "Height"] }, "Value_002": { "value": 0.0 } } },
        "Behind": { "type": "GROUP", "set": { "group": "Engine Scene Height" }, "in": { "Floor": { "value": -0.5 } } },
        "Thick": { "type": "VALUE", "label": "Fog Height", "set": { "value": 0.35 } },
        "Image": { "type": "TEX_IMAGE", "set": { "image": "assets/textures/noise.png" }, "in": { "Vector": { "value": [0.0, 0.0, 0.0], "from": ["Map", "Vector"] } } },
        "Map": { "type": "MAPPING", "set": { "vector_type": "POINT" }, "in": { "Vector": { "value": [0.0, 0.0, 0.0], "from": ["Coord", "UV"] }, "Location": { "value": [0.0, 0.0, 0.0], "from": ["Scroll", "Vector"] }, "Rotation": { "value": [0.0, 0.0, 0.0] }, "Scale": { "value": [2.0, 2.0, 1.0] } } },
        "Coord": { "type": "TEX_COORD", "in": {} },
        "Scroll": { "type": "VECT_MATH", "set": { "operation": "SCALE" }, "in": { "Vector": { "value": [0.03, 0.012, 0.0] }, "Vector_001": { "value": [0.0, 0.0, 0.0] }, "Vector_002": { "value": [0.0, 0.0, 0.0] }, "Scale": { "value": 1.0, "from": ["Clock", "Seconds"] } } },
        "Clock": { "type": "GROUP", "set": { "group": "Engine Time" }, "in": {} },
    })))
    .unwrap();
    assert_eq!(made.blend, Blend::Opaque);
    assert_eq!(made.params, [("fog_height".to_owned(), vec![0.35])]);
    // The scroll does not change over the surface: carried; the height behind it does.
    assert!(made.shader.contains("@interpolate(flat) h1: vec3<f32>"), "{}", made.shader);
    assert!(made.shader.contains("#ifdef ENG_SCENE_DEPTH"), "{}", made.shader);
    compiles(&made.shader);
}

#[test]
fn a_muted_node_passes_its_input_through() {
    // A muted Math node gives its first input, a muted Mix Shader its first surface, a muted
    // noise (no input passed) nothing - as Blender draws them.
    let made = generate(&graph("Mix", "Shader", json!({
        "Mix": { "type": "MIX_SHADER", "muted": true, "through": { "Shader": "Shader" }, "in": { "Fac": { "value": 0.5 }, "Shader": { "from": ["Light", "Emission"] }, "Shader_001": { "from": ["Clear", "BSDF"] } } },
        "Clear": { "type": "BSDF_TRANSPARENT", "in": {} },
        "Light": { "type": "EMISSION", "in": { "Color": { "value": [1.0, 0.5, 0.25, 1.0] }, "Strength": { "value": 1.0, "from": ["Times", "Value"] } } },
        "Times": { "type": "MATH", "muted": true, "through": { "Value": "Value" }, "set": { "operation": "MULTIPLY" }, "in": { "Value": { "value": 0.0, "from": ["Noise", "Fac"] }, "Value_001": { "value": 9.0 } } },
        "Noise": { "type": "TEX_NOISE", "muted": true, "in": {} },
    })))
    .unwrap();
    assert_eq!(made.blend, Blend::Opaque, "the transparent half is not drawn");
    assert!(!made.shader.contains("9.0"), "the muted multiply is gone:\n{}", made.shader);
    compiles(&made.shader);
}

#[test]
fn a_node_it_cannot_draw_is_named() {
    let noise = generate(&graph("Light", "Emission", json!({
        "Light": emission(json!({ "value": [1.0, 1.0, 1.0, 1.0], "from": ["Noise Texture", "Color"] })),
        "Noise Texture": { "type": "TEX_NOISE", "label": "Clouds", "in": {} },
    })))
    .err()
    .unwrap();
    assert_eq!(noise, "node \"Clouds\" is a procedural texture, which the headset cannot afford: bake it to an image and use an Image Texture");
    let glass = generate(&graph("Glass BSDF", "BSDF", json!({ "Glass BSDF": { "type": "BSDF_GLASS", "in": {} } }))).err().unwrap();
    assert!(glass.starts_with("node \"Glass BSDF\" is not a surface that can be drawn"), "{glass}");
    let ramp = generate(&graph("Light", "Emission", json!({
        "Light": emission(json!({ "value": [1.0, 1.0, 1.0, 1.0], "from": ["Ramp", "Color"] })),
        "Ramp": { "type": "VALTORGB", "set": { "interpolation": "LINEAR", "stops": [[0.0, [0.0, 0.0, 0.0, 1.0]], [0.5, [1.0, 0.0, 0.0, 1.0]], [1.0, [1.0, 1.0, 1.0, 1.0]]] }, "in": { "Fac": { "value": 0.5 } } },
    })))
    .err()
    .unwrap();
    assert_eq!(ramp, "node \"Ramp\" has 3 colour stops: two are supported");
}

/// An image already below the assets folder - often put there by an earlier import of the same
/// file - is one of this source's files, so the session does not delete it as no longer made.
#[test]
fn an_image_inside_the_assets_is_made_too() {
    let game = std::env::temp_dir().join(format!("eng-nodes-image-{}", std::process::id()));
    let assets = game.join("assets");
    std::fs::create_dir_all(assets.join("textures")).unwrap();
    std::fs::write(assets.join("textures/noise.png"), b"png").unwrap();
    let mut writer = crate::writer::Writer::new(&assets);
    convert("flame", FLAME, &mut writer, &assets, &game).unwrap();
    assert!(writer.outputs.made().contains("textures/noise.png"), "{:?}", writer.outputs.made());
    assert_eq!(std::fs::read(assets.join("textures/noise.png")).unwrap(), b"png");
    std::fs::remove_dir_all(&game).unwrap();
}

//! The `unity` section of an import list: Unity scenes and prefabs converted to Jackdaw scenes
//! (`.bsn`) with their meshes, materials and textures, animation clips to glTF, and how the
//! game's own components and shaders are spelled.
//!
//! ```ron
//! unity: Some((
//!     scenes: [
//!         // `drop`: objects left out with everything below them; `drop_inactive`: leave out
//!         // inactive objects instead of keeping them hidden; `prefab`: the root is a prefab.
//!         (source: "Assets/Maps/Level.unity", target: "scenes/level.bsn", drop: ["UI"], drop_inactive: true),
//!         (source: "Assets/Prefabs/Door.prefab", target: "prefabs/door.bsn", prefab: true),
//!     ],
//!     clips: [ (source: "Assets/Animations/door_open.anim", target: "clips/door_open.glb") ],
//!     // Components the game registers, written as BSN (`my_game::Marker`,
//!     // `my_game::Seat(my_game::Role::Left)`), added where a MonoBehaviour script, a layer or a
//!     // name says so.
//!     components: [
//!         (when: Script("Assets/Scripts/Door.cs"), insert: ["my_game::Door"]),
//!         (when: Layer(8), insert: ["my_game::Interactive"]),
//!         (when: Name("Spawn"), insert: ["my_game::SpawnPoint"]),
//!     ],
//!     // Materials of custom shaders -> `eng_material::ShaderMaterial` files: the game's shader
//!     // file (on the engine's shader API), the pipeline state (`blend`: Opaque | Mask | Blend |
//!     // Add, `cull`: Back | Front | None, `depth_write`; left out: the defaults), texture slots
//!     // and parameters named as in the shader's parameter struct.
//!     shaders: [
//!         (shader: "My/Ramp Lit", wgsl: "shaders/ramp_lit.wgsl", fields: [
//!             (field: "texture0", from: Texture("_Ramp")),
//!             (field: "light_direction", from: Direction("_Light_Direction")),
//!             (field: "tint", from: Color("_Tint")),
//!             (field: "strength", from: Float("_Strength")),
//!             (field: "params", from: Vector("_Params")),
//!         ]),
//!         (shader: "My/Glow", wgsl: "shaders/glow.wgsl", blend: Some("Add"), cull: Some("None"), depth_write: Some(false), fields: [
//!             (field: "color", from: Color("_Color")),
//!         ]),
//!     ],
//!     // A scene whose skybox uses this shader gets it baked into a cube map.
//!     gradient_sky: Some((shader: "My/Gradient Sky", ramp: "_Gradient", yaw: "_Yaw", pitch: "_Pitch", dither: Some("_AvoidBanding"), face: 256)),
//!     max_texture_size: Some(4096),
//! )),
//! ```

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UnityImport {
    pub scenes: Vec<SceneJob>,
    #[serde(default)]
    pub clips: Vec<ClipJob>,
    #[serde(default)]
    pub components: Vec<ComponentRule>,
    #[serde(default)]
    pub shaders: Vec<ShaderMap>,
    #[serde(default)]
    pub gradient_sky: Option<GradientSky>,
    /// Largest texture edge written (a texture Unity imports larger is downscaled).
    #[serde(default)]
    pub max_texture_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SceneJob {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub prefab: bool,
    #[serde(default)]
    pub drop_inactive: bool,
    #[serde(default)]
    pub drop: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClipJob {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ComponentRule {
    pub when: When,
    /// Components in BSN syntax.
    pub insert: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum When {
    /// A MonoBehaviour of this script (asset path of the `.cs`).
    Script(String),
    Layer(u32),
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ShaderMap {
    /// The name the `.shader` file declares.
    pub shader: String,
    /// The shader file (asset path) that draws it.
    pub wgsl: String,
    #[serde(default)]
    pub blend: Option<String>,
    #[serde(default)]
    pub cull: Option<String>,
    #[serde(default)]
    pub depth_write: Option<bool>,
    pub fields: Vec<FieldMap>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FieldMap {
    pub field: String,
    pub from: Property,
}

/// A material property and how it is written.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Property {
    /// A converted texture's asset path, into a slot (`texture0`..`texture3`); left out when
    /// none is assigned.
    Texture(String),
    /// One number.
    Float(String),
    /// Linear RGBA from Unity's sRGB colour (HDR allowed).
    Color(String),
    /// The vector as it is (four numbers).
    Vector(String),
    /// x, y, z of the vector as a Bevy-space direction (three numbers, z negated).
    Direction(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GradientSky {
    pub shader: String,
    pub ramp: String,
    /// Yaw / pitch of the gradient axis, in half turns.
    pub yaw: String,
    pub pitch: String,
    #[serde(default)]
    pub dither: Option<String>,
    pub face: u32,
}

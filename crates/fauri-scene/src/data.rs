//! Plain data components that scenes converted from other editors carry (the Unity importer,
//! `fauri-asset-import`): colliders as authored, the scene's ambient light and sky, the
//! animation clips an object plays, skins and animator states. Nothing here simulates or draws by itself; the game
//! decides what to do with them.

use bevy::prelude::*;

/// An axis of an object's local space.
#[derive(Reflect, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Axis3 {
    X,
    #[default]
    Y,
    Z,
}

/// A box in the entity's local space.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct BoxCollider {
    pub center: Vec3,
    pub size: Vec3,
    /// Detects overlaps instead of blocking.
    pub trigger: bool,
    pub enabled: bool,
}

#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SphereCollider {
    pub center: Vec3,
    pub radius: f32,
    pub trigger: bool,
    pub enabled: bool,
}

/// A capsule `height` long overall (caps included) along `axis`.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct CapsuleCollider {
    pub center: Vec3,
    pub radius: f32,
    pub height: f32,
    pub axis: Axis3,
    pub trigger: bool,
    pub enabled: bool,
}

/// The shape of a mesh (an asset path of a mesh primitive).
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct MeshCollider {
    pub mesh: String,
    pub convex: bool,
    pub trigger: bool,
    pub enabled: bool,
}

/// The lighting of a scene that is not a light: flat ambient light and the sky (a cube map
/// stored as a strip of six faces, see `fauri-graphics-core`). Put on one entity of the scene.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SceneLighting {
    /// Linear colour, intensity included.
    pub ambient: LinearRgba,
    /// Asset path of the sky; empty: none.
    pub sky: String,
    pub sky_brightness: f32,
}

/// The id the entity's object has in the file the scene is made of (a Blender object's
/// `fauri_id`): the same after the object is renamed or moved in its tree. Tools find an entity's
/// object by it - an editor's selection shown in Blender and back; the game does not read it.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq, Eq, Hash)]
#[reflect(Component, Default)]
pub struct SourceId(pub String);

/// A camera placement authored in the scene: the entity's transform is the pose (looking
/// along its -Z), with this vertical field of view and clip planes.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SceneCamera {
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub enabled: bool,
}

/// Name of the root node of a clip file: the entity with [`SceneClips`]. Targets below it are
/// named by the path of names from it down, as Bevy's glTF loader names animation targets.
pub const CLIP_ROOT: &str = "animation-root";

/// glTF files whose first animation plays on this entity's subtree (see [`CLIP_ROOT`]), the
/// first file being the default clip.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SceneClips {
    pub clips: Vec<String>,
    /// The original starts the first clip on its own.
    pub play_automatically: bool,
}

/// A skinned mesh (on the entity with its `Mesh3d`): the glTF file the mesh came from, whose
/// skin 0 holds the inverse bind matrices, and the joint objects in the skin's joint order, each
/// a path of names from this entity (`..` is the parent: `../Rig/root/body`). Bound to Bevy's
/// `SkinnedMesh` once the scene is spawned.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SceneSkin {
    pub skin: String,
    pub joints: Vec<String>,
}

/// What an animator object plays: a set of states, each a glTF clip (bound like
/// [`SceneClips`]), the first one played on spawn being `default`. No parameters or conditions:
/// a state may only move on by itself (`exit`), as Unity's exit-time transitions do.
#[derive(Component, Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct SceneAnimator {
    pub states: Vec<SceneAnimState>,
    pub default: usize,
}

#[derive(Reflect, Debug, Clone, Default, PartialEq)]
#[reflect(Default)]
pub struct SceneAnimState {
    pub name: String,
    /// glTF file whose first animation the state plays.
    pub clip: String,
    /// The clip's length in seconds (at speed 1).
    pub length: f32,
    pub speed: f32,
    pub looping: bool,
    pub exit: Option<SceneStateExit>,
}

/// Moving on from a state on its own: once `time` (in clip lengths, may exceed 1) has played,
/// cross-fade to state `to` over `duration` seconds.
#[derive(Reflect, Debug, Clone, Copy, Default, PartialEq)]
#[reflect(Default)]
pub struct SceneStateExit {
    pub to: usize,
    pub time: f32,
    pub duration: f32,
}

impl SceneAnimator {
    pub fn state(&self, name: &str) -> Option<usize> {
        self.states.iter().position(|state| state.name == name)
    }
}

/// Registers these types for reflection (done by `ScenePlugin`; tools that write scenes call it).
pub fn register(app: &mut App) {
    app.register_type::<Axis3>()
        .register_type::<BoxCollider>()
        .register_type::<SphereCollider>()
        .register_type::<CapsuleCollider>()
        .register_type::<MeshCollider>()
        .register_type::<SceneLighting>()
        .register_type::<SourceId>()
        .register_type::<SceneCamera>()
        .register_type::<SceneClips>()
        .register_type::<SceneSkin>()
        .register_type::<SceneAnimState>()
        .register_type::<SceneStateExit>()
        .register_type::<Option<SceneStateExit>>()
        .register_type::<Vec<SceneAnimState>>()
        .register_type::<SceneAnimator>();
}

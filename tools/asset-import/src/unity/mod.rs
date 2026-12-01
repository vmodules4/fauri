//! Unity scenes and prefabs -> Jackdaw scenes (`.bsn`), with everything they draw.
//!
//! * `yaml`, `value`: Unity's YAML documents; `project`: assets by GUID and their `.meta`;
//!   `graph`: the hierarchy of a file; `prefab`: prefab instances expanded in place;
//! * `convert`: Unity -> Bevy coordinates; `meshes`, `builtin`: mesh references -> `.glb`;
//! * `material`, `std_material`, `custom_material`, `textures`: materials and their textures;
//! * `components`: lights and colliders; `node`: one game object -> entities; `skinned`: a
//!   skinned renderer -> entities with their skin;
//! * `anim`, `clip_glb`: animation clips -> glTF; `animator`: an Animator's controller ->
//!   its states as data; `gradient_sky`: a gradient skybox -> cube
//!   map; `writer`: Jackdaw's writer over a headless world;
//! * `import`: runs an import list's `unity` section and reports what it wrote and skipped.

pub mod anim;
pub mod animator;
pub mod builtin;
pub mod clip_glb;
pub mod components;
pub mod convert;
pub mod custom_material;
pub mod gradient_sky;
pub mod graph;
pub mod import;
pub mod material;
pub mod meshes;
pub mod node;
pub mod prefab;
pub mod project;
pub mod skinned;
pub mod std_material;
pub mod textures;
pub mod value;
pub mod writer;
pub mod yaml;
mod yaml_flow;

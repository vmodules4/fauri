//! The names that more than one program spells: the converter (`asset-import`), the editor and
//! the hub (`editor/`), and Blender's add-on (`editor/blender/engine_export`, Python). Each is
//! written here once; the add-on gets them as `contract.py`, written from [`python`] and kept in
//! step by a test of the editor's session (`fauri-session`). Changing a name here changes it for
//! every program at once - the `.blend` files and assets already made keep the old one, so a
//! name that is in files is changed only with a way to read the old.

/// The version of what the project's session and its clients say to each other (`hello`): a
/// client of another version is refused, with a reason, instead of misunderstood.
pub const SESSION_VERSION: u32 = 2;

/// The engine's version (its workspace's). A project names the one it is made for
/// (`engine: Some("0.1")` in `project.ron`); the hub and `fauri` built with another major.minor
/// say so instead of failing somewhere later.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether a project made for `wanted` (`major.minor`) goes with this engine.
pub fn engine_fits(wanted: &str) -> bool {
    let major_minor = |text: &str| text.split('.').take(2).map(str::to_owned).collect::<Vec<_>>();
    major_minor(wanted) == major_minor(ENGINE_VERSION)
}

/// The material's custom property (glTF extras) holding its shader nodes, written by the
/// add-on (`nodes.py`) for the converter.
pub const NODES_KEY: &str = "fauri_nodes";

/// The first line of a shader generated from Blender's nodes: the editor's list of the
/// project's shaders leaves those out.
pub const GENERATED_SHADER: &str = "// fauri: generated from Blender nodes";

/// Where generated shaders go, below the assets folder.
pub const NODE_SHADERS: &str = "shaders/nodes";

/// Node groups that stand for what the engine has and Blender has not (`blocks.py` makes
/// them, the converter reads them by name).
pub const BLOCK_TIME: &str = "Engine Time";
pub const BLOCK_BILLBOARD: &str = "Engine Billboard";
pub const BLOCK_SCENE_HEIGHT: &str = "Engine Scene Height";

/// Blender shows the engine's time as the frame over this many frames a second.
pub const FRAMES_PER_SECOND: u32 = 24;

/// The game's library of shader looks, below the game's folder, and the prefix of a look's
/// node group (`shader::ground_fog`): the shader's component type.
pub const LOOKS_LIBRARY: &str = "art/looks.blend";
pub const SHADER_PREFIX: &str = "shader::";

/// The game's library of shared materials, below the game's folder: a material that more than
/// one `.blend` uses lives there once and is linked into each (the add-on's `shared.py`), so
/// the material files the converter makes of them are the same whichever source makes them.
pub const MATERIALS_LIBRARY: &str = "art/materials.blend";

/// The text of `contract.py`.
pub fn python() -> String {
    let text = |name: &str, value: &str| format!("{name} = {value:?}\n");
    let mut out = String::from("# Written from engine/crates/fauri-contract (the names the engine, the editor and this add-on\n# agree on); do not edit: change them there, and `FAURI_BLESS=1 cargo test -p fauri-session contract`\n# writes this file again.\n\n");
    out += &format!("SESSION_VERSION = {SESSION_VERSION}\n");
    out += &text("NODES_KEY", NODES_KEY);
    out += &text("GENERATED_SHADER", GENERATED_SHADER);
    out += &text("NODE_SHADERS", NODE_SHADERS);
    out += &text("BLOCK_TIME", BLOCK_TIME);
    out += &text("BLOCK_BILLBOARD", BLOCK_BILLBOARD);
    out += &text("BLOCK_SCENE_HEIGHT", BLOCK_SCENE_HEIGHT);
    out += &format!("FRAMES_PER_SECOND = {FRAMES_PER_SECOND}\n");
    out += &text("LOOKS_LIBRARY", LOOKS_LIBRARY);
    out += &text("SHADER_PREFIX", SHADER_PREFIX);
    out += &text("MATERIALS_LIBRARY", MATERIALS_LIBRARY);
    out
}

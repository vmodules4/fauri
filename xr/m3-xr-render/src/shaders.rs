//! WGSL of the native renderer. The custom ones are for `add_native_material`: the renderer
//! prepends `CUSTOM_PRELUDE` (and `CUSTOM_SKIN` for skinned ones) to them.

const STANDARD: &str = include_str!("shaders/standard.wgsl");
pub(crate) const SKY: &str = include_str!("shaders/sky.wgsl");
pub(crate) const MOTION: &str = include_str!("shaders/motion.wgsl");
pub(crate) const CUSTOM_PRELUDE: &str = include_str!("shaders/custom_prelude.wgsl");
pub(crate) const CUSTOM_SKIN: &str = include_str!("shaders/custom_skin.wgsl");

/// Hand passes of `OculusHand.shader` (skinned).
pub const HAND_DEPTH: &str = concat!(include_str!("shaders/hand.wgsl"), include_str!("shaders/hand_depth.wgsl"));
pub const HAND_FILL: &str = concat!(include_str!("shaders/hand.wgsl"), include_str!("shaders/hand_fill.wgsl"));
pub const HAND_OUTLINE: &str = concat!(include_str!("shaders/hand.wgsl"), include_str!("shaders/hand_outline.wgsl"));
/// `OculusHandCursor.shader`.
pub const RAY_CURSOR: &str = include_str!("shaders/ray_cursor.wgsl");
/// Linework "Free Outline" (hover highlight).
pub const HOVER_OUTLINE: &str = include_str!("shaders/hover_outline.wgsl");

/// `StandardMaterial`'s shader, its lighting math in f16 (`f16`: the device supports
/// `SHADER_F16`) or f32, simplified to `lighting` (0..=3, see the shader).
pub(crate) fn standard(f16: bool, lighting: u32) -> String {
    let half = if f16 { "enable f16;\nalias half = f16;" } else { "alias half = f32;" };
    format!("{half}\nconst LIGHTING: u32 = {lighting}u;\n{STANDARD}")
}

/// A custom shader as compiled: prelude, skinning, the port.
pub(crate) fn custom_source(shader: &str, skinned: bool) -> String {
    let skin = if skinned { CUSTOM_SKIN } else { "" };
    format!("{CUSTOM_PRELUDE}\n{skin}\n{shader}")
}

#[cfg(test)]
mod tests {
    use crate::spirv::spirv;

    /// The shaders are compiled at start-up on the headset; this catches their errors on the PC.
    #[test]
    fn shaders_compile() {
        let custom = [
            (super::HAND_DEPTH, true),
            (super::HAND_FILL, true),
            (super::HAND_OUTLINE, true),
            (super::RAY_CURSOR, false),
            (super::HOVER_OUTLINE, false),
        ];
        let sources = [super::standard(true, 3), super::standard(false, 3), super::standard(true, 2), super::standard(true, 0), super::SKY.to_owned(), super::MOTION.to_owned()]
            .into_iter()
            .chain(custom.iter().map(|(shader, skinned)| super::custom_source(shader, *skinned)));
        for source in sources {
            spirv(&source, naga::ShaderStage::Vertex, "vertex");
            spirv(&source, naga::ShaderStage::Fragment, "fragment");
        }
        spirv(super::MOTION, naga::ShaderStage::Vertex, "vertex_sky");
        spirv(super::MOTION, naga::ShaderStage::Fragment, "fragment_sky");
        for f16 in [true, false] {
            spirv(&super::standard(f16, 3), naga::ShaderStage::Fragment, "fragment_masked");
            spirv(&super::standard(f16, 3), naga::ShaderStage::Fragment, "fragment_opaque");
        }
    }

    /// f16 stays in registers: no 16-bit buffer capability may be left in the SPIR-V.
    #[test]
    fn f16_without_16bit_storage() {
        let words = spirv(&super::standard(true, 3), naga::ShaderStage::Fragment, "fragment");
        let capabilities: Vec<u32> = (5..words.len())
            .scan(5usize, |at, _| {
                let here = *at;
                if here >= words.len() {
                    return None;
                }
                *at += (words[here] >> 16) as usize;
                Some(here)
            })
            .filter(|&at| words[at] & 0xffff == 17)
            .map(|at| words[at + 1])
            .collect();
        assert!(capabilities.contains(&9), "Float16 kept");
        assert!(!capabilities.contains(&4433) && !capabilities.contains(&4434), "{capabilities:?}");
    }
}

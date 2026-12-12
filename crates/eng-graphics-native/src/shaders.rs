//! WGSL of the native renderer's own draws (`StandardMaterial`, the sky). Materials with their
//! own shaders bring them along (`add_native_material`, `material_shader`).

const STANDARD: &str = include_str!("shaders/standard.wgsl");
const STANDARD_LIGHT: &str = include_str!("shaders/standard_light.wgsl");
const STANDARD_INSTANCED: &str = include_str!("shaders/standard_instanced.wgsl");
const STANDARD_SKINNED: &str = include_str!("shaders/standard_skinned.wgsl");
pub(crate) const SKY: &str = include_str!("shaders/sky.wgsl");

/// `StandardMaterial`'s shader, its lighting math in f16 (`f16`: the device supports
/// `SHADER_F16`) or f32, simplified to `lighting` (0..=3, see the shader).
pub(crate) fn standard(f16: bool, lighting: u32) -> String {
    standard_with(f16, lighting, STANDARD_INSTANCED)
}

/// The same for skinned meshes: only the vertex shader differs (it reads the joints).
pub(crate) fn standard_skinned(f16: bool, lighting: u32) -> String {
    standard_with(f16, lighting, STANDARD_SKINNED)
}

fn standard_with(f16: bool, lighting: u32, vertex: &str) -> String {
    let half = if f16 { "enable f16;\nalias half = f16;" } else { "alias half = f32;" };
    format!("{half}\nconst LIGHTING: u32 = {lighting}u;\n{STANDARD}\n{STANDARD_LIGHT}\n{vertex}")
}

#[cfg(test)]
mod tests {
    use crate::spirv::spirv;

    /// The shaders are compiled at start-up (on a headset, a phone); this catches their errors on
    /// the PC.
    #[test]
    fn shaders_compile() {
        let sources = [super::standard(true, 3), super::standard(false, 3), super::standard(true, 2), super::standard(true, 0), super::SKY.to_owned()];
        for source in sources {
            spirv(&source, naga::ShaderStage::Vertex, "vertex");
            spirv(&source, naga::ShaderStage::Fragment, "fragment");
        }
        for f16 in [true, false] {
            spirv(&super::standard(f16, 3), naga::ShaderStage::Fragment, "fragment_masked");
            spirv(&super::standard(f16, 3), naga::ShaderStage::Fragment, "fragment_opaque");
        }
    }

    /// The skinned variant (its vertex shader with every lighting level, both precisions), and
    /// the point lights in every shader that reads them (multiview: `view_index` throughout).
    #[test]
    fn skinned_and_point_lights_compile() {
        for f16 in [true, false] {
            for lighting in 0..=3 {
                let skinned = super::standard_skinned(f16, lighting);
                spirv(&skinned, naga::ShaderStage::Vertex, "vertex");
                for entry in ["fragment", "fragment_masked", "fragment_opaque"] {
                    spirv(&super::standard(f16, lighting), naga::ShaderStage::Fragment, entry);
                    spirv(&skinned, naga::ShaderStage::Fragment, entry);
                }
            }
        }
        let words = spirv(&super::standard_skinned(true, 3), naga::ShaderStage::Vertex, "vertex");
        assert!(capabilities(&words).contains(&4439), "MultiView");
    }

    /// The `OpCapability` operands of a SPIR-V module.
    fn capabilities(words: &[u32]) -> Vec<u32> {
        (5..words.len())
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
            .collect()
    }

    /// f16 stays in registers: no 16-bit buffer capability may be left in the SPIR-V.
    #[test]
    fn f16_without_16bit_storage() {
        let capabilities = capabilities(&spirv(&super::standard(true, 3), naga::ShaderStage::Fragment, "fragment"));
        assert!(capabilities.contains(&9), "Float16 kept");
        assert!(!capabilities.contains(&4433) && !capabilities.contains(&4434), "{capabilities:?}");
    }
}

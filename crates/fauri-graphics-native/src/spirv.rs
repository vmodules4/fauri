//! Shader compilation: WGSL to SPIR-V with naga (at start-up on the headset), and the shader
//! modules of a pipeline.

use std::ffi::CStr;
use std::sync::atomic::{AtomicU64, Ordering};

use ash::vk;

use crate::pipelines::ENTRY_FRAGMENT;

/// Time spent compiling (microseconds): WGSL to SPIR-V, and pipeline creation.
pub static COMPILE_MICROS: AtomicU64 = AtomicU64::new(0);
pub static PIPELINE_MICROS: AtomicU64 = AtomicU64::new(0);

pub fn spirv(source: &str, stage: naga::ShaderStage, entry: &str) -> Vec<u32> {
    let started = std::time::Instant::now();
    let words = compile(source, stage, entry);
    COMPILE_MICROS.fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    words
}

fn compile(source: &str, stage: naga::ShaderStage, entry: &str) -> Vec<u32> {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    module_spirv(&module, stage, entry)
}

/// The capabilities the renderer's shaders may use.
pub(crate) const CAPABILITIES: naga::valid::Capabilities =
    naga::valid::Capabilities::IMMEDIATES.union(naga::valid::Capabilities::MULTIVIEW).union(naga::valid::Capabilities::SHADER_FLOAT16);

/// SPIR-V of one entry point of a parsed (or composed) module; panics if that fails.
pub fn module_spirv(module: &naga::Module, stage: naga::ShaderStage, entry: &str) -> Vec<u32> {
    try_module_spirv(module, stage, entry).unwrap_or_else(|error| panic!("{error}"))
}

/// SPIR-V of one entry point of a parsed (or composed) module, or why not.
pub fn try_module_spirv(module: &naga::Module, stage: naga::ShaderStage, entry: &str) -> Result<Vec<u32>, String> {
    use naga::valid::{ValidationFlags, Validator};
    let info = Validator::new(ValidationFlags::all(), CAPABILITIES).validate(module).map_err(|error| format!("{error:?}"))?;
    // Y is flipped with a negative viewport height instead, as wgpu does.
    let options = naga::back::spv::Options { lang_version: (1, 3), flags: naga::back::spv::WriterFlags::empty(), ..Default::default() };
    let pipeline = naga::back::spv::PipelineOptions { shader_stage: stage, entry_point: entry.into() };
    let words = naga::back::spv::write_vec(module, &info, &options, Some(&pipeline)).map_err(|error| format!("{entry}: {error}"))?;
    Ok(without_16bit_storage(words))
}

/// naga declares 16-bit buffer access with any f16. These shaders keep f16 in registers only, and
/// the Quest lacks 16-bit uniform buffers: drop the capabilities and their extension.
fn without_16bit_storage(words: Vec<u32>) -> Vec<u32> {
    const OP_EXTENSION: u32 = 10;
    const OP_CAPABILITY: u32 = 17;
    const STORAGE_16: [u32; 2] = [4433, 4434]; // StorageBuffer16BitAccess, UniformAndStorageBuffer16BitAccess
    let extension: Vec<u8> = b"SPV_KHR_16bit_storage\0".to_vec();
    let mut out = words[..5].to_vec();
    let mut at = 5;
    while at < words.len() {
        let count = (words[at] >> 16) as usize;
        let instruction = &words[at..at + count];
        let opcode = instruction[0] & 0xffff;
        let bytes: Vec<u8> = instruction[1..].iter().flat_map(|word| word.to_le_bytes()).collect();
        let drop = (opcode == OP_CAPABILITY && STORAGE_16.contains(&instruction[1]))
            || (opcode == OP_EXTENSION && bytes.starts_with(&extension));
        if !drop {
            out.extend_from_slice(instruction);
        }
        at += count;
    }
    out
}

/// The vertex shader and the `fragment` entry point of `source`.
///
/// # Safety
/// The modules are destroyed by the caller, before `device`.
pub unsafe fn modules(device: &ash::Device, source: &str) -> [vk::ShaderModule; 2] {
    unsafe { modules_with(device, source, ENTRY_FRAGMENT) }
}

/// The vertex shader and the fragment entry point `fragment` (only that one is compiled in).
///
/// # Safety
/// The modules are destroyed by the caller, before `device`.
pub unsafe fn modules_with(device: &ash::Device, source: &str, fragment: &CStr) -> [vk::ShaderModule; 2] {
    let create = |code: Vec<u32>| unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None).expect("shader") };
    let fragment = fragment.to_str().expect("entry name");
    [create(spirv(source, naga::ShaderStage::Vertex, "vertex")), create(spirv(source, naga::ShaderStage::Fragment, fragment))]
}

/// The vertex shader and the `fragment` entry point of `module`, or why not.
///
/// # Safety
/// The modules are destroyed by the caller, before `device`.
pub unsafe fn try_modules(device: &ash::Device, module: &naga::Module) -> Result<[vk::ShaderModule; 2], String> {
    let started = std::time::Instant::now();
    let vertex = try_module_spirv(module, naga::ShaderStage::Vertex, "vertex")?;
    let fragment = try_module_spirv(module, naga::ShaderStage::Fragment, "fragment")?;
    COMPILE_MICROS.fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    let create = |code: Vec<u32>| unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None).map_err(|error| error.to_string()) };
    Ok([create(vertex)?, create(fragment)?])
}

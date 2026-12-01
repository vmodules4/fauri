//! Textures named by converted materials: written once each as `textures/<name>.png`, at the
//! size Unity's importer gives them (its `maxTextureSize`, the Standalone override first) and
//! never above the import list's cap (Lanczos-3), with a Bevy `.meta` beside each that carries
//! Unity's import settings: sRGB or linear data, wrap mode, point / bilinear filter. A texture
//! Unity mip-maps gets linear mip filtering and 8x anisotropy (the original's quality level
//! forces anisotropic filtering on); the runtime builds its mip chain (`eng-graphics-core`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::asset::meta::{AssetAction, AssetMeta, AssetMetaDyn};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageLoader, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::reflect::TypePath;
use image::imageops::FilterType;

use super::project::{Project, file_key};
use super::yaml::Value;

pub struct Textures<'a> {
    project: &'a Project,
    assets: PathBuf,
    /// Largest edge written, whatever Unity's own limit.
    cap: Option<u32>,
    done: HashMap<String, String>,
    /// (source, target, original size, written size) of every texture written.
    pub written: Vec<(String, String, (u32, u32), (u32, u32))>,
}

/// Unity's import settings of one texture.
struct Settings {
    srgb: bool,
    mipmaps: bool,
    point: bool,
    wrap: [ImageAddressMode; 2],
    max_size: u32,
}

impl<'a> Textures<'a> {
    pub fn new(project: &'a Project, assets: &Path, cap: Option<u32>) -> Self {
        Self { project, assets: assets.to_path_buf(), cap, done: HashMap::new(), written: Vec::new() }
    }

    /// The asset path of the converted texture with this GUID.
    pub fn convert(&mut self, guid: &str) -> Result<String, String> {
        if let Some(target) = self.done.get(guid) {
            return Ok(target.clone());
        }
        let source = self.project.path(guid).ok_or_else(|| format!("texture {guid} not in the project"))?.to_owned();
        let mut target = format!("textures/{}.png", file_key(&source));
        if self.done.values().any(|taken| *taken == target) {
            target = format!("textures/{}_{}.png", file_key(&source), &guid[..8]);
        }
        let settings = settings(&self.project.meta(&source)?);
        let path = self.assets.join(&target);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let image = image::open(self.project.abs(&source)).map_err(|error| format!("{source}: {error}"))?;
        let (width, height) = (image.width(), image.height());
        let limit = self.cap.map_or(settings.max_size, |cap| cap.min(settings.max_size));
        let scale = (limit as f32 / width.max(height) as f32).min(1.0);
        let size = ((width as f32 * scale).round().max(1.0) as u32, (height as f32 * scale).round().max(1.0) as u32);
        if size == (width, height) && source.to_ascii_lowercase().ends_with(".png") {
            fs::copy(self.project.abs(&source), &path).map_err(|e| e.to_string())?;
        } else {
            let resized = if size == (width, height) { image } else { image.resize_exact(size.0, size.1, FilterType::Lanczos3) };
            let resized = if resized.color().has_alpha() { image::DynamicImage::ImageRgba8(resized.to_rgba8()) } else { image::DynamicImage::ImageRgb8(resized.to_rgb8()) };
            resized.save(&path).map_err(|error| format!("{target}: {error}"))?;
        }
        fs::write(self.assets.join(format!("{target}.meta")), bevy_meta(&settings)).map_err(|e| e.to_string())?;
        self.written.push((source, target.clone(), (width, height), size));
        self.done.insert(guid.to_owned(), target.clone());
        Ok(target)
    }
}

fn settings(meta: &Value) -> Settings {
    let importer = meta.get("TextureImporter").cloned().unwrap_or(Value::Null);
    let int = |path: &str, default: i64| importer.path(path).and_then(Value::i64).unwrap_or(default);
    let wrap = |mode: i64| match mode {
        1 => ImageAddressMode::ClampToEdge,
        2 | 3 => ImageAddressMode::MirrorRepeat,
        _ => ImageAddressMode::Repeat,
    };
    let wrap_all = int("textureSettings.wrapMode", 0);
    let platforms = importer.get("platformSettings").map(Value::seq).unwrap_or_default();
    let platform = |target: &str| platforms.iter().find(|p| p.get("buildTarget").and_then(Value::str) == Some(target));
    let max_size = platform("Standalone")
        .filter(|p| p.get("overridden").and_then(Value::i64) == Some(1))
        .or_else(|| platform("DefaultTexturePlatform"))
        .and_then(|p| p.get("maxTextureSize").and_then(Value::i64))
        .unwrap_or(int("maxTextureSize", 2048));
    Settings {
        srgb: int("sRGBTexture", 1) != 0,
        mipmaps: int("mipmaps.enableMipMap", 1) != 0,
        point: int("textureSettings.filterMode", 1) == 0,
        wrap: [wrap(int("textureSettings.wrapU", wrap_all)), wrap(int("textureSettings.wrapV", wrap_all))],
        max_size: max_size.max(32) as u32,
    }
}

/// The Bevy `.meta` of a written texture: Unity's colour space, wrapping and filtering.
fn bevy_meta(settings: &Settings) -> Vec<u8> {
    let filter = if settings.point { ImageFilterMode::Nearest } else { ImageFilterMode::Linear };
    let trilinear = settings.mipmaps && !settings.point;
    let sampler = ImageSamplerDescriptor {
        address_mode_u: settings.wrap[0],
        address_mode_v: settings.wrap[1],
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: if trilinear { ImageFilterMode::Linear } else { ImageFilterMode::Nearest },
        anisotropy_clamp: if trilinear { 8 } else { 1 },
        ..Default::default()
    };
    let loader = ImageLoaderSettings {
        is_srgb: settings.srgb,
        sampler: ImageSampler::Descriptor(sampler),
        asset_usage: RenderAssetUsages::default(),
        ..Default::default()
    };
    let meta = AssetMeta::<ImageLoader, ()>::new(AssetAction::Load { loader: ImageLoader::type_path().to_owned(), settings: loader });
    meta.serialize()
}

//! Materials on the GPU: their descriptor sets (textures + sampler), built when first drawn and
//! rebuilt when one of their textures arrives or changes.

use bevy::platform::collections::HashMap;

use ash::vk;
use bevy::prelude::*;

use crate::assets::GpuAssets;
use crate::custom::{TEXTURE_SLOTS, Textures};
use crate::gpu::Gpu;
use crate::material::MaterialData;

/// Frames a replaced descriptor set is kept before it is freed.
const KEEP_FRAMES: u64 = 4;
const MAX_SETS: u32 = 2048;
/// Sets of custom materials' texture slots.
const MAX_TEXTURE_SETS: u32 = 256;

struct Entry {
    data: MaterialData,
    /// The set, and whether it still shows a placeholder for a texture not loaded yet.
    set: Option<(vk::DescriptorSet, bool)>,
}

pub struct Materials {
    pool: vk::DescriptorPool,
    layout: vk::DescriptorSetLayout,
    textures_layout: vk::DescriptorSetLayout,
    pub sampler: vk::Sampler,
    /// Shown where a texture is missing or not loaded yet (1x1 white).
    pub white: vk::ImageView,
    entries: HashMap<AssetId<StandardMaterial>, Entry>,
    sky: Option<(AssetId<Image>, vk::DescriptorSet)>,
    /// Custom materials' sets, by their textures (`None`: white; a texture not loaded yet
    /// counts as `None`).
    textures: HashMap<Textures, vk::DescriptorSet>,
    retired: Vec<(u64, vk::DescriptorSet)>,
    frame: u64,
}

impl Materials {
    pub fn new(gpu: &Gpu, layout: vk::DescriptorSetLayout, textures_layout: vk::DescriptorSetLayout, white: vk::ImageView) -> Self {
        let slots = MAX_TEXTURE_SETS * TEXTURE_SLOTS as u32;
        let sizes = [
            vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: MAX_SETS * 2 + slots },
            vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLER, descriptor_count: MAX_SETS + slots },
        ];
        let info = vk::DescriptorPoolCreateInfo::default()
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
            .max_sets(MAX_SETS + MAX_TEXTURE_SETS)
            .pool_sizes(&sizes);
        let sampler = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .max_lod(vk::LOD_CLAMP_NONE);
        unsafe {
            Self {
                pool: gpu.device.create_descriptor_pool(&info, None).expect("descriptor pool"),
                layout,
                textures_layout,
                sampler: gpu.device.create_sampler(&sampler, None).expect("sampler"),
                white,
                entries: HashMap::new(),
                sky: None,
                textures: HashMap::new(),
                retired: Vec::new(),
                frame: 0,
            }
        }
    }

    pub fn set(&mut self, id: AssetId<StandardMaterial>, data: Option<MaterialData>) {
        if let Some(old) = self.entries.remove(&id) {
            self.retire(old.set.map(|(set, _)| set));
        }
        if let Some(data) = data {
            self.entries.insert(id, Entry { data, set: None });
        }
    }

    /// A texture appeared, changed or went away: rebuild the sets that show it (or a
    /// placeholder for it).
    pub fn texture_changed(&mut self, texture: AssetId<Image>) {
        let mut stale = Vec::new();
        for entry in self.entries.values_mut() {
            let uses = entry.data.base_texture == Some(texture) || entry.data.emissive_texture == Some(texture);
            if uses && let Some((set, _)) = entry.set.take() {
                stale.push(set);
            }
        }
        if self.sky.is_some_and(|(id, _)| id == texture) {
            stale.extend(self.sky.take().map(|(_, set)| set));
        }
        let shown: Vec<Textures> = self.textures.keys().filter(|slots| slots.contains(&Some(texture))).copied().collect();
        stale.extend(shown.iter().filter_map(|slots| self.textures.remove(slots)));
        for set in stale {
            self.retire(Some(set));
        }
    }

    /// A material's data, if it is known.
    pub fn data(&self, id: AssetId<StandardMaterial>) -> Option<&MaterialData> {
        self.entries.get(&id).map(|entry| &entry.data)
    }

    /// What to draw a material with: its data and descriptor set.
    pub fn bind(&mut self, gpu: &Gpu, assets: &GpuAssets, id: AssetId<StandardMaterial>) -> Option<(&MaterialData, vk::DescriptorSet)> {
        let white = self.white;
        let view = |texture: Option<AssetId<Image>>| match texture {
            None => (white, false),
            Some(id) => assets.textures.get(&id).map_or((white, true), |t| (t.image.view, false)),
        };
        let entry = self.entries.get(&id)?;
        let stale = entry.set.is_none_or(|(_, placeholder)| placeholder);
        if stale {
            let (base, base_missing) = view(entry.data.base_texture);
            let (emissive, emissive_missing) = view(entry.data.emissive_texture);
            let set = self.allocate(gpu, base, emissive);
            let old = self.entries.get_mut(&id)?.set.replace((set, base_missing || emissive_missing));
            self.retire(old.map(|(set, _)| set));
        }
        let entry = self.entries.get(&id)?;
        Some((&entry.data, entry.set?.0))
    }

    pub fn sky(&mut self, gpu: &Gpu, assets: &GpuAssets, image: AssetId<Image>) -> Option<vk::DescriptorSet> {
        if let Some((id, set)) = self.sky
            && id == image
        {
            return Some(set);
        }
        let view = assets.textures.get(&image)?.image.view;
        let set = self.allocate(gpu, view, self.white);
        let old = self.sky.replace((image, set));
        self.retire(old.map(|(_, set)| set));
        Some(set)
    }

    /// A custom material's set: its texture slots (white until a texture is loaded).
    pub fn texture_set(&mut self, gpu: &Gpu, assets: &GpuAssets, textures: Textures) -> vk::DescriptorSet {
        let key = textures.map(|texture| texture.filter(|id| assets.textures.contains_key(id)));
        if let Some(&set) = self.textures.get(&key) {
            return set;
        }
        let views = key.map(|texture| texture.and_then(|id| assets.textures.get(&id)).map_or(self.white, |t| t.image.view));
        let layouts = [self.textures_layout];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
        let set = unsafe { gpu.device.allocate_descriptor_sets(&info).expect("texture set")[0] };
        let images = views.map(|view| [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]);
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let write = vk::WriteDescriptorSet::default().dst_set(set);
        let writes: Vec<_> = (0..TEXTURE_SLOTS)
            .flat_map(|slot| {
                let binding = 2 * slot as u32;
                [
                    write.dst_binding(binding).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&images[slot]),
                    write.dst_binding(binding + 1).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler),
                ]
            })
            .collect();
        unsafe { gpu.device.update_descriptor_sets(&writes, &[]) };
        self.textures.insert(key, set);
        set
    }

    fn allocate(&self, gpu: &Gpu, base: vk::ImageView, emissive: vk::ImageView) -> vk::DescriptorSet {
        let layouts = [self.layout];
        let info = vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.pool).set_layouts(&layouts);
        let set = unsafe { gpu.device.allocate_descriptor_sets(&info).expect("descriptor set")[0] };
        let image = |view| [vk::DescriptorImageInfo::default().image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let (base, emissive) = (image(base), image(emissive));
        let sampler = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
        let write = vk::WriteDescriptorSet::default().dst_set(set);
        let writes = [
            write.dst_binding(0).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&base),
            write.dst_binding(1).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&emissive),
            write.dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler),
        ];
        unsafe { gpu.device.update_descriptor_sets(&writes, &[]) };
        set
    }

    fn retire(&mut self, set: Option<vk::DescriptorSet>) {
        self.retired.extend(set.map(|set| (self.frame, set)));
    }

    pub fn end_frame(&mut self, gpu: &Gpu) {
        self.frame += 1;
        let frame = self.frame;
        let (free, keep): (Vec<_>, Vec<_>) = self.retired.drain(..).partition(|(at, _)| frame - at > KEEP_FRAMES);
        self.retired = keep;
        let sets: Vec<_> = free.into_iter().map(|(_, set)| set).collect();
        if !sets.is_empty() {
            unsafe {
                let _ = gpu.device.free_descriptor_sets(self.pool, &sets);
            }
        }
    }
}

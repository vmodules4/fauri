//! Meta fixed foveated rendering (local addition to the vendored crate).
//!
//! With `XR_FB_foveation` (+ `_configuration`, `_vulkan`, `XR_FB_swapchain_update_state`) the
//! swapchain is created with a fragment density map per image (`VK_EXT_fragment_density_map`):
//! the GPU shades the periphery of each eye at a lower rate. The renderer attaches the density
//! map of the acquired image to its render pass (`OxrFoveationImages`).

use std::ffi::c_void;
use std::ptr;

use bevy_ecs::resource::Resource;
use bevy_math::UVec2;
use bevy_render::extract_resource::ExtractResource;
use openxr::sys;
use openxr::sys::Handle as _;

use crate::graphics::GraphicsWrap;
use crate::resources::OxrSwapchain;
use crate::session::OxrSession;
use crate::types::{Result, SwapchainCreateInfo};

/// The density map of each swapchain image (`VkImage`, same order as the swapchain images; 2
/// layers, `R8G8_UNORM`, in `FRAGMENT_DENSITY_MAP_OPTIMAL_EXT` layout) and their size in texels.
#[derive(Resource, ExtractResource, Clone, Debug)]
pub struct OxrFoveationImages {
    pub images: Vec<u64>,
    pub size: UVec2,
}

fn cvt(result: sys::Result) -> openxr::Result<()> {
    if result.into_raw() >= 0 { Ok(()) } else { Err(result) }
}

/// Creates the swapchain with fixed foveation at `level`, or `None` when the runtime or graphics
/// API cannot (the caller then creates a plain one).
pub fn create_foveated_swapchain(
    session: &OxrSession,
    info: SwapchainCreateInfo,
    level: openxr::FoveationLevelFB,
) -> Result<Option<(OxrSwapchain, OxrFoveationImages)>> {
    #[allow(unreachable_patterns)]
    let session = match session.typed_session() {
        GraphicsWrap::Vulkan(session) => session,
        _ => return Ok(None),
    };
    let instance = session.instance();
    let exts = instance.exts();
    let (Some(foveation), Some(update), Some(_), Some(_)) = (
        exts.fb_foveation,
        exts.fb_swapchain_update_state,
        exts.fb_foveation_vulkan,
        exts.fb_foveation_configuration,
    ) else {
        return Ok(None);
    };
    let info: openxr::SwapchainCreateInfo<openxr::Vulkan> = info.try_into()?;
    unsafe {
        let foveated = sys::SwapchainCreateInfoFoveationFB {
            ty: sys::SwapchainCreateInfoFoveationFB::TYPE,
            next: ptr::null_mut(),
            flags: sys::SwapchainCreateFoveationFlagsFB::FRAGMENT_DENSITY_MAP,
        };
        let create = sys::SwapchainCreateInfo {
            ty: sys::SwapchainCreateInfo::TYPE,
            next: &foveated as *const _ as *const c_void,
            create_flags: info.create_flags,
            usage_flags: info.usage_flags,
            format: info.format as _,
            sample_count: info.sample_count,
            width: info.width,
            height: info.height,
            face_count: info.face_count,
            array_size: info.array_size,
            mip_count: info.mip_count,
        };
        let mut handle = sys::Swapchain::NULL;
        cvt((instance.fp().create_swapchain)(session.as_raw(), &create, &mut handle))?;
        let swapchain = openxr::Swapchain::from_raw(session.clone(), handle);

        // The images, each with its density map chained.
        let mut count = 0;
        cvt((instance.fp().enumerate_swapchain_images)(handle, 0, &mut count, ptr::null_mut()))?;
        let mut maps: Vec<sys::SwapchainImageFoveationVulkanFB> = (0..count)
            .map(|_| sys::SwapchainImageFoveationVulkanFB {
                ty: sys::SwapchainImageFoveationVulkanFB::TYPE,
                next: ptr::null_mut(),
                image: 0,
                width: 0,
                height: 0,
            })
            .collect();
        let mut images: Vec<sys::SwapchainImageVulkanKHR> = maps
            .iter_mut()
            .map(|map| sys::SwapchainImageVulkanKHR {
                ty: sys::SwapchainImageVulkanKHR::TYPE,
                next: map as *mut _ as *mut c_void,
                image: 0,
            })
            .collect();
        cvt((instance.fp().enumerate_swapchain_images)(handle, count, &mut count, images.as_mut_ptr() as *mut _))?;
        drop(images);
        let size = maps.first().map_or(UVec2::ZERO, |map| UVec2::new(map.width, map.height));
        let maps = maps.iter().map(|map| map.image as u64).collect::<Vec<_>>();
        if maps.contains(&0) {
            return Ok(None);
        }

        // The foveation pattern; the swapchain keeps it, the profile handle can go.
        let level = sys::FoveationLevelProfileCreateInfoFB {
            ty: sys::FoveationLevelProfileCreateInfoFB::TYPE,
            next: ptr::null_mut(),
            level,
            vertical_offset: 0.0,
            dynamic: sys::FoveationDynamicFB::DISABLED,
        };
        let profile_info = sys::FoveationProfileCreateInfoFB {
            ty: sys::FoveationProfileCreateInfoFB::TYPE,
            next: &level as *const _ as *mut c_void,
        };
        let mut profile = sys::FoveationProfileFB::NULL;
        cvt((foveation.create_foveation_profile)(session.as_raw(), &profile_info, &mut profile))?;
        let state = sys::SwapchainStateFoveationFB {
            ty: sys::SwapchainStateFoveationFB::TYPE,
            next: ptr::null_mut(),
            flags: sys::SwapchainStateFoveationFlagsFB::EMPTY,
            profile,
        };
        let updated = (update.update_swapchain)(handle, &state as *const _ as *const _);
        (foveation.destroy_foveation_profile)(profile);
        cvt(updated)?;
        Ok(Some((OxrSwapchain::from_inner(swapchain), OxrFoveationImages { images: maps, size })))
    }
}

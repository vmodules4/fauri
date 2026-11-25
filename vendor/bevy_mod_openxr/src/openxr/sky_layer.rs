//! The sky as a compositor layer of its own (`XR_KHR_composition_layer_cube`; local addition to
//! the vendored crate).
//!
//! A cube map given to the compositor once: it draws it behind the projection layer at the
//! display's rate with the head's latest orientation, whatever rate the application renders at.
//! A renderer asks for it ([`OxrSkyCube::request`]), fills the image it is then handed
//! ([`OxrSkyCube::acquired`], [`OxrSkyCube::filled`]) and from the next frame on leaves the sky
//! out of its own image (transparent there).

use std::ffi::c_void;
use std::ptr;

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_mod_xr::spaces::XrPrimaryReferenceSpace;
use openxr::sys;

use crate::graphics::GraphicsWrap;
use crate::layer_builder::{CompositionLayer, LayerProvider};
use crate::resources::{OxrFrameState, OxrSwapchain};
use crate::session::OxrSession;
use crate::spaces::OxrSpaceExt as _;

/// `VK_FORMAT_R8G8B8A8_SRGB`.
pub const FORMAT: u32 = 43;

#[derive(Resource)]
pub struct OxrSkyCube {
    /// Set by the renderer: the size of a face. The swapchain is then created.
    pub request: Option<u32>,
    swapchain: Option<openxr::Swapchain<openxr::Vulkan>>,
    /// `VkImage`s (6 layers each), by swapchain index.
    pub images: Vec<u64>,
    pub size: u32,
    /// The image to fill this frame (until one has been).
    pub acquired: Option<u32>,
    /// Set by the renderer when it has recorded the copy into the acquired image.
    pub filled: bool,
    /// The layer is being shown: the renderer leaves the sky out.
    pub ready: bool,
    /// Brightness of the sky (the compositor multiplies the colours by it).
    pub scale: f32,
    /// The cube in the reference space.
    pub orientation: openxr::Quaternionf,
    failed: bool,
}

impl Default for OxrSkyCube {
    fn default() -> Self {
        Self {
            request: None,
            swapchain: None,
            images: Vec::new(),
            size: 0,
            acquired: None,
            filled: false,
            ready: false,
            scale: 1.0,
            orientation: openxr::Quaternionf::IDENTITY,
            failed: false,
        }
    }
}

fn create(session: &OxrSession, size: u32) -> openxr::Result<Option<(openxr::Swapchain<openxr::Vulkan>, Vec<u64>)>> {
    #[allow(unreachable_patterns)]
    let session = match session.typed_session() {
        GraphicsWrap::Vulkan(session) => session,
        _ => return Ok(None),
    };
    if session.instance().exts().khr_composition_layer_cube.is_none() || !session.enumerate_swapchain_formats()?.contains(&FORMAT) {
        return Ok(None);
    }
    let swapchain = session.create_swapchain(&openxr::SwapchainCreateInfo {
        create_flags: openxr::SwapchainCreateFlags::EMPTY,
        usage_flags: openxr::SwapchainUsageFlags::COLOR_ATTACHMENT | openxr::SwapchainUsageFlags::SAMPLED | openxr::SwapchainUsageFlags::TRANSFER_DST,
        format: FORMAT,
        sample_count: 1,
        width: size,
        height: size,
        face_count: 6,
        array_size: 1,
        mip_count: 1,
    })?;
    let images = swapchain.enumerate_images()?;
    Ok(Some((swapchain, images)))
}

/// Render world, before rendering: creates the swapchain when asked, and hands out an image to
/// fill until one has been filled.
pub fn acquire(mut cube: ResMut<OxrSkyCube>, session: Option<Res<OxrSession>>, state: Option<Res<OxrFrameState>>) {
    let cube = &mut *cube;
    cube.acquired = None;
    cube.filled = false;
    let (Some(session), Some(size)) = (session, cube.request) else { return };
    if cube.ready || cube.failed || !state.is_some_and(|state| state.should_render) {
        return;
    }
    if cube.swapchain.is_none() {
        match create(&session, size) {
            Ok(Some((swapchain, images))) => {
                info!("sky layer: cube map {size}x{size}");
                (cube.swapchain, cube.images, cube.size) = (Some(swapchain), images, size);
            }
            other => {
                warn!("sky layer is not available: {:?}", other.err());
                cube.failed = true;
                return;
            }
        }
    }
    let Some(swapchain) = &mut cube.swapchain else { return };
    match swapchain.acquire_image().and_then(|index| swapchain.wait_image(openxr::Duration::INFINITE).map(|_| index)) {
        Ok(index) => cube.acquired = Some(index),
        Err(error) => warn!("sky layer: no image: {error}"),
    }
}

/// Render world, after rendering.
pub fn release(mut cube: ResMut<OxrSkyCube>) {
    let cube = &mut *cube;
    if cube.acquired.take().is_none() {
        return;
    }
    let released = cube.swapchain.as_mut().is_some_and(|swapchain| swapchain.release_image().is_ok());
    cube.ready = released && cube.filled;
}

/// The swapchain goes before the session does.
pub fn destroy(mut cube: ResMut<OxrSkyCube>) {
    *cube = OxrSkyCube { request: cube.request, ..Default::default() };
}

/// The layer, with the colour scale chained to it.
pub struct CubeLayer {
    inner: sys::CompositionLayerCubeKHR,
    _scale: Box<sys::CompositionLayerColorScaleBiasKHR>,
}

unsafe impl<'a> CompositionLayer<'a> for CubeLayer {
    fn swapchain(&self) -> Option<&'a OxrSwapchain> {
        None
    }

    fn header(&self) -> &sys::CompositionLayerBaseHeader {
        unsafe { std::mem::transmute(&self.inner) }
    }
}

/// Goes before the projection layer (the compositor draws layers in order).
pub struct SkyLayer;

impl LayerProvider for SkyLayer {
    fn get<'a>(&'a self, world: &'a World) -> Option<Box<dyn CompositionLayer<'a> + 'a>> {
        let cube = world.get_resource::<OxrSkyCube>().filter(|cube| cube.ready)?;
        let space = world.get_resource::<XrPrimaryReferenceSpace>()?;
        let session = world.get_resource::<OxrSession>()?;
        let color = |value: f32, a: f32| openxr::Color4f { r: value, g: value, b: value, a };
        let scale = Box::new(sys::CompositionLayerColorScaleBiasKHR {
            ty: sys::CompositionLayerColorScaleBiasKHR::TYPE,
            next: ptr::null(),
            color_scale: color(cube.scale, 1.0),
            color_bias: color(0.0, 0.0),
        });
        let scaled = cube.scale != 1.0 && session.instance().exts().khr_composition_layer_color_scale_bias.is_some();
        Some(Box::new(CubeLayer {
            inner: sys::CompositionLayerCubeKHR {
                ty: sys::CompositionLayerCubeKHR::TYPE,
                next: if scaled { &*scale as *const _ as *const c_void } else { ptr::null() },
                layer_flags: openxr::CompositionLayerFlags::EMPTY,
                space: space.as_raw_openxr_space(),
                eye_visibility: openxr::EyeVisibility::BOTH,
                swapchain: cube.swapchain.as_ref()?.as_raw(),
                image_array_index: 0,
                orientation: cube.orientation,
            },
            _scale: scale,
        }))
    }
}

//! Application SpaceWarp (`XR_FB_space_warp`; local addition to the vendored crate).
//!
//! The application renders every other display frame and gives the compositor, next to each
//! frame, a low-resolution image of motion vectors and one of depth; the compositor
//! extrapolates the frames in between. The two images are swapchains of their own, acquired and
//! released here around the frame; a renderer draws into them and fills
//! [`OxrSpaceWarp::frame`], which chains the images to the projection layer.

use std::ffi::c_void;
use std::ptr;

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::UVec2;
use openxr::sys;

use crate::graphics::GraphicsWrap;
use crate::resources::{OxrFrameState, OxrSystemId};
use crate::session::OxrSession;

/// `VK_FORMAT_R16G16B16A16_SFLOAT`.
pub const MOTION_FORMAT: u32 = 97;
/// `VK_FORMAT_D16_UNORM`, `D24_UNORM_S8_UINT`, `D32_SFLOAT`: the first the runtime offers.
const DEPTH_FORMATS: [u32; 3] = [124, 129, 126];

/// Render world: insert to have the SpaceWarp swapchains created (the extension must be enabled).
#[derive(Resource, Default)]
pub struct OxrSpaceWarpRequest;

/// What the renderer says about the motion vectors it drew this frame.
pub struct OxrSpaceWarpFrame {
    /// How the application moved the tracking space since the previous frame.
    pub delta: openxr::Posef,
    /// Distances of depth 0 and depth 1, in metres (either may be infinite).
    pub depth_0: f32,
    pub depth_1: f32,
}

#[derive(Resource)]
pub struct OxrSpaceWarp {
    motion: openxr::Swapchain<openxr::Vulkan>,
    depth: openxr::Swapchain<openxr::Vulkan>,
    /// `VkImage`s (2 layers each), by swapchain index.
    pub motion_images: Vec<u64>,
    pub depth_images: Vec<u64>,
    pub size: UVec2,
    /// `VkFormat` of the depth images.
    pub depth_format: u32,
    /// The motion and depth images to draw into this frame.
    pub acquired: Option<(u32, u32)>,
    /// Set by the renderer once it has drawn into them; without it the frame goes out plain.
    pub frame: Option<OxrSpaceWarpFrame>,
}

fn cvt(result: sys::Result) -> openxr::Result<()> {
    if result.into_raw() >= 0 { Ok(()) } else { Err(result) }
}

fn create(session: &OxrSession, system: openxr::SystemId) -> openxr::Result<Option<OxrSpaceWarp>> {
    #[allow(unreachable_patterns)]
    let session = match session.typed_session() {
        GraphicsWrap::Vulkan(session) => session,
        _ => return Ok(None),
    };
    let instance = session.instance();
    if instance.exts().fb_space_warp.is_none() {
        return Ok(None);
    }
    let mut warp = sys::SystemSpaceWarpPropertiesFB {
        ty: sys::SystemSpaceWarpPropertiesFB::TYPE,
        next: ptr::null_mut(),
        recommended_motion_vector_image_rect_width: 0,
        recommended_motion_vector_image_rect_height: 0,
    };
    let mut properties: sys::SystemProperties = unsafe { std::mem::zeroed() };
    properties.ty = sys::SystemProperties::TYPE;
    properties.next = &mut warp as *mut _ as *mut c_void;
    cvt(unsafe { (instance.fp().get_system_properties)(instance.as_raw(), system, &mut properties) })?;
    let size = UVec2::new(warp.recommended_motion_vector_image_rect_width, warp.recommended_motion_vector_image_rect_height);
    let formats = session.enumerate_swapchain_formats()?;
    let Some(depth_format) = DEPTH_FORMATS.into_iter().find(|format| formats.contains(format)) else { return Ok(None) };
    if size.x == 0 || size.y == 0 || !formats.contains(&MOTION_FORMAT) {
        return Ok(None);
    }
    let swapchain = |format: u32, usage: openxr::SwapchainUsageFlags| {
        session.create_swapchain(&openxr::SwapchainCreateInfo {
            create_flags: openxr::SwapchainCreateFlags::EMPTY,
            usage_flags: usage | openxr::SwapchainUsageFlags::SAMPLED,
            format,
            sample_count: 1,
            width: size.x,
            height: size.y,
            face_count: 1,
            array_size: 2,
            mip_count: 1,
        })
    };
    let motion = swapchain(MOTION_FORMAT, openxr::SwapchainUsageFlags::COLOR_ATTACHMENT)?;
    let depth = swapchain(depth_format, openxr::SwapchainUsageFlags::DEPTH_STENCIL_ATTACHMENT)?;
    info!("SpaceWarp: motion vectors and depth {}x{}, depth format {depth_format}", size.x, size.y);
    Ok(Some(OxrSpaceWarp {
        motion_images: motion.enumerate_images()?,
        depth_images: depth.enumerate_images()?,
        motion,
        depth,
        size,
        depth_format,
        acquired: None,
        frame: None,
    }))
}

/// Render world, before rendering: the images of this frame (creating the swapchains first).
pub fn acquire(world: &mut World) {
    if let Some(mut warp) = world.get_resource_mut::<OxrSpaceWarp>() {
        warp.acquired = None;
        warp.frame = None;
    }
    if !world.contains_resource::<OxrSpaceWarpRequest>() || !world.get_resource::<OxrFrameState>().is_some_and(|state| state.should_render) {
        return;
    }
    if !world.contains_resource::<OxrSpaceWarp>() {
        let (Some(session), Some(system)) = (world.get_resource::<OxrSession>(), world.get_resource::<OxrSystemId>()) else { return };
        match create(session, system.0) {
            Ok(Some(warp)) => world.insert_resource(warp),
            other => {
                warn!("SpaceWarp is not available: {:?}", other.err());
                world.remove_resource::<OxrSpaceWarpRequest>();
                return;
            }
        }
    }
    let mut warp = world.resource_mut::<OxrSpaceWarp>();
    let warp = &mut *warp;
    let image = |swapchain: &mut openxr::Swapchain<openxr::Vulkan>| {
        let index = swapchain.acquire_image()?;
        swapchain.wait_image(openxr::Duration::INFINITE)?;
        Ok::<u32, sys::Result>(index)
    };
    match (image(&mut warp.motion), image(&mut warp.depth)) {
        (Ok(motion), Ok(depth)) => warp.acquired = Some((motion, depth)),
        failed => warn!("SpaceWarp: no image: {failed:?}"),
    }
}

/// Render world, after rendering.
pub fn release(warp: Option<ResMut<OxrSpaceWarp>>) {
    let Some(mut warp) = warp else { return };
    if warp.acquired.take().is_none() {
        warp.frame = None;
        return;
    }
    let warp = &mut *warp;
    if warp.motion.release_image().and(warp.depth.release_image()).is_err() {
        warp.frame = None;
    }
}

/// The swapchains go before the session does.
pub fn destroy(mut commands: Commands) {
    commands.remove_resource::<OxrSpaceWarp>();
}

impl OxrSpaceWarp {
    /// What is chained to the projection layer's views, when the renderer drew motion vectors.
    pub fn infos(&self) -> Option<[sys::CompositionLayerSpaceWarpInfoFB; 2]> {
        let frame = self.frame.as_ref()?;
        let extent = openxr::Extent2Di { width: self.size.x as i32, height: self.size.y as i32 };
        let sub_image = |swapchain: &openxr::Swapchain<openxr::Vulkan>, eye: u32| sys::SwapchainSubImage {
            swapchain: swapchain.as_raw(),
            image_rect: openxr::Rect2Di { offset: openxr::Offset2Di { x: 0, y: 0 }, extent },
            image_array_index: eye,
        };
        Some([0, 1].map(|eye| sys::CompositionLayerSpaceWarpInfoFB {
            ty: sys::CompositionLayerSpaceWarpInfoFB::TYPE,
            next: ptr::null(),
            layer_flags: sys::CompositionLayerSpaceWarpInfoFlagsFB::EMPTY,
            motion_vector_sub_image: sub_image(&self.motion, eye),
            app_space_delta_pose: frame.delta,
            depth_sub_image: sub_image(&self.depth, eye),
            min_depth: 0.0,
            max_depth: 1.0,
            near_z: frame.depth_0,
            far_z: frame.depth_1,
        }))
    }
}

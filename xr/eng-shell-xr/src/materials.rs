//! The engine's materials that cannot register themselves with the native renderer: the UI's
//! hover outline (`eng_ui_core` does not know the XR renderer). The hand / ray materials of
//! `eng_graphics_xr_hands` register themselves.

use bevy::prelude::*;
use eng_graphics_xr::{Cull, CustomState, NativeMaterialApp, NativeMaterialDesc, std140};
use eng_ui_core::{HOVER_OUTLINE_NATIVE_WGSL, HoverOutlineMaterial};

/// With the native renderer; only for what the app has (the UI plugin adds the outline's assets).
pub(crate) fn register(app: &mut App) {
    if app.world().contains_resource::<Assets<HoverOutlineMaterial>>() {
        app.add_native_material::<HoverOutlineMaterial>(NativeMaterialDesc {
            shader: HOVER_OUTLINE_NATIVE_WGSL,
            skinned: false,
            uniform: |material| std140(&material.uniform),
            texture: |_| None,
            state: |_| CustomState::translucent(Cull::Front, 0.0),
        });
    }
}

#[cfg(test)]
mod tests {
    /// The port is compiled at start-up on the headset; this catches its errors on the PC.
    #[test]
    fn hover_outline_port_compiles() {
        eng_graphics_xr::validate_custom_shader(super::HOVER_OUTLINE_NATIVE_WGSL, false);
    }
}

//! The room behind the image (`XR_FB_passthrough`; local addition to the vendored crate).
//!
//! A compositor layer under the projection layer, switched at run time: a renderer sets
//! [`OxrPassthroughLayer::wanted`] and, while [`OxrPassthroughLayer::active`], leaves its
//! background transparent. The cameras are only started the first time it is wanted.

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use openxr::{CompositionLayerFlags, PassthroughFlagsFB, PassthroughLayerPurposeFB};

use crate::layer_builder::{CompositionLayer, CompositionLayerPassthroughFB, LayerProvider};
use crate::resources::{OxrFrameState, OxrPassthrough, OxrPassthroughLayerFB};
use crate::session::OxrSession;

#[derive(Resource, Default)]
pub struct OxrPassthroughLayer {
    /// Set by the renderer: show the room.
    pub wanted: bool,
    /// The room is shown this frame: the renderer leaves its background transparent.
    pub active: bool,
    handles: Option<(OxrPassthrough, OxrPassthroughLayerFB)>,
    failed: bool,
}

fn create(session: &OxrSession) -> Result<(OxrPassthrough, OxrPassthroughLayerFB), String> {
    if session.instance().exts().fb_passthrough.is_none() {
        return Err("no XR_FB_passthrough".into());
    }
    let passthrough = session.create_passthrough(PassthroughFlagsFB::IS_RUNNING_AT_CREATION).map_err(|error| error.to_string())?;
    let layer = session.create_passthrough_layer(&passthrough, PassthroughLayerPurposeFB::RECONSTRUCTION).map_err(|error| error.to_string())?;
    Ok((passthrough, layer))
}

/// Render world, before rendering: starts and pauses the layer as wanted.
pub fn update(mut state: ResMut<OxrPassthroughLayer>, session: Option<Res<OxrSession>>, frame: Option<Res<OxrFrameState>>) {
    let state = &mut *state;
    let Some(session) = session else { return };
    if state.wanted == state.active || state.failed || !frame.is_some_and(|frame| frame.should_render) {
        return;
    }
    let switched = match (&state.handles, state.wanted) {
        (None, _) => create(&session).map(|handles| {
            info!("passthrough: started");
            state.handles = Some(handles);
        }),
        (Some((passthrough, layer)), true) => passthrough.start().and_then(|_| layer.resume()).map_err(|error| error.to_string()),
        (Some((passthrough, layer)), false) => layer.pause().and_then(|_| passthrough.pause()).map_err(|error| error.to_string()),
    };
    match switched {
        Ok(()) => state.active = state.wanted,
        Err(error) => {
            warn!("passthrough is not available: {error}");
            (state.failed, state.active) = (true, false);
        }
    }
}

/// The handles go before the session does.
pub fn destroy(mut state: ResMut<OxrPassthroughLayer>) {
    *state = OxrPassthroughLayer { wanted: state.wanted, ..Default::default() };
}

/// Goes before the projection layer (the compositor draws layers in order).
pub struct RoomLayer;

impl LayerProvider for RoomLayer {
    fn get<'a>(&'a self, world: &'a World) -> Option<Box<dyn CompositionLayer<'a> + 'a>> {
        let state = world.get_resource::<OxrPassthroughLayer>().filter(|state| state.active)?;
        let (_, layer) = state.handles.as_ref()?;
        Some(Box::new(CompositionLayerPassthroughFB::new().layer_handle(layer).layer_flags(CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA)))
    }
}

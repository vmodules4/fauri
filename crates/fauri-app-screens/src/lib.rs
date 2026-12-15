//! Switching between an application's screens, held until the next screen is ready.
//!
//! The screens are any Bevy state type `S` (usually a small `enum`). Switching goes through
//! [`ScreenSwitch<S>`] rather than `NextState<S>` directly, so that anyone may delay it until
//! the next screen is ready (its assets are loaded, a download finished):
//!
//! ```
//! use bevy::prelude::*;
//! use fauri_app_screens::{ScreenSwitch, ScreenSystems, ScreensPlugin};
//!
//! #[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
//! enum Screen {
//!     #[default]
//!     Title,
//!     Play,
//! }
//!
//! #[derive(Resource)]
//! struct Ready(bool);
//!
//! // Whoever decides to switch:
//! fn play(mut switch: ResMut<ScreenSwitch<Screen>>) {
//!     switch.go(Screen::Play);
//! }
//!
//! // Every frame, in `ScreenSystems::Prepare`, while not ready:
//! fn prepare(mut switch: ResMut<ScreenSwitch<Screen>>, ready: Res<Ready>) {
//!     if switch.target() == Some(Screen::Play) && !ready.0 {
//!         switch.hold();
//!     }
//! }
//!
//! App::new()
//!     .add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin, ScreensPlugin::<Screen>::default()))
//!     .insert_resource(Ready(false))
//!     .add_systems(Update, prepare.in_set(ScreenSystems::Prepare))
//!     .add_systems(Startup, play);
//! ```

use std::{fmt::Debug, marker::PhantomData};

use bevy::{prelude::*, state::state::FreelyMutableState};

/// What a screen type needs: a Bevy state that can be set freely, copied and started from its
/// default value.
pub trait ScreenState: FreelyMutableState + Copy + Debug + Default {}

impl<S: FreelyMutableState + Copy + Debug + Default> ScreenState for S {}

/// The requested screen change, if any.
#[derive(Resource, Debug)]
pub struct ScreenSwitch<S: ScreenState> {
    target: Option<S>,
    held: bool,
}

impl<S: ScreenState> Default for ScreenSwitch<S> {
    fn default() -> Self {
        Self { target: None, held: false }
    }
}

impl<S: ScreenState> ScreenSwitch<S> {
    /// Ask for a screen; it is entered as soon as nobody holds the switch.
    pub fn go(&mut self, screen: S) {
        self.target = Some(screen);
    }

    /// The screen being switched to.
    pub fn target(&self) -> Option<S> {
        self.target
    }

    /// "Not ready yet": keeps the current screen for this frame. Call it from
    /// [`ScreenSystems::Prepare`] every frame until ready.
    pub fn hold(&mut self) {
        self.held = true;
    }
}

/// `Update` sets of the switch.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenSystems {
    /// Get the target screen ready, holding the switch meanwhile.
    Prepare,
    /// The switch happens here unless it was held this frame.
    Commit,
}

/// Initialises the state `S` (at its default value) and the [`ScreenSwitch<S>`] that changes it.
pub struct ScreensPlugin<S: ScreenState>(PhantomData<fn() -> S>);

impl<S: ScreenState> Default for ScreensPlugin<S> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<S: ScreenState> Plugin for ScreensPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_state::<S>()
            .init_resource::<ScreenSwitch<S>>()
            .configure_sets(Update, ScreenSystems::Commit.after(ScreenSystems::Prepare))
            .add_systems(Update, commit::<S>.in_set(ScreenSystems::Commit));
    }
}

fn commit<S: ScreenState>(
    mut switch: ResMut<ScreenSwitch<S>>,
    mut next: ResMut<NextState<S>>,
    mut seen: Local<Option<S>>,
    time: Res<Time<Real>>,
) {
    if switch.target.is_none() {
        *seen = None;
        return;
    }
    // A request made this frame may have come after `Prepare` ran (the systems that ask are
    // not ordered against it): give `Prepare` one whole frame with the target in view, or the
    // screen could be entered before anybody had the chance to hold the switch.
    if *seen != switch.target {
        *seen = switch.target;
        switch.held = false;
        return;
    }
    if !std::mem::take(&mut switch.held)
        && let Some(target) = switch.target.take()
    {
        *seen = None;
        info!("screen {target:?}: entered {:.0} ms after start", time.elapsed_secs_f64() * 1000.0);
        next.set(target);
    }
}

#[cfg(test)]
mod tests;

//! World-space 3D UI. There is no screen-space canvas anywhere in the app: buttons are solid
//! objects that pointers (mouse ray, controller ray, pinch ray, fingertip poke) physically
//! press, and text is tessellated glyph geometry. The same widgets therefore work unchanged on
//! a monitor, a phone and in a headset. Translucent pictures stacked on a panel keep their
//! order from any view with [`LayeredPanel`].

mod highlight;
mod layers;
mod text;

use bevy::prelude::*;
use fauri_input_core::{InteractPlugin, InteractState, Interactable, Interaction3d};

pub use highlight::{Highlight, HoverOutlineMaterial, OutlineUniform};
pub use layers::{LayeredPanel, layer_bias};
pub use text::{Label3d, TextAlign, TextMesher};

pub struct Ui3dPlugin {
    /// TTF/OTF bytes of the UI font (embedded so it works identically on every platform).
    pub font: &'static [u8],
}

impl Plugin for Ui3dPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<InteractPlugin>() {
            app.add_plugins(InteractPlugin);
        }
        highlight::plugin(app);
        // Reflected so prefab files (and the Jackdaw editor) can carry them.
        app.register_type::<Label3d>()
            .register_type::<TextAlign>()
            .register_type::<Button3d>()
            .register_type::<ButtonCap>();
        app.insert_resource(TextMesher::new(self.font))
            .add_message::<ButtonActivated>()
            .add_systems(Update, (activate_buttons, animate_buttons))
            .add_systems(PostUpdate, text::rebuild_labels.in_set(LabelSystems))
            .add_systems(PostUpdate, layers::order_layers.after(TransformSystems::Propagate));
    }
}

/// Where label meshes are rebuilt from [`Label3d`]; change labels before it to see the change
/// on the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LabelSystems;

/// A pressable 3D button. The entity carrying this is the fixed "socket"; its [`ButtonCap`]
/// child is the part that visibly sinks along local -Z when pressed.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component, Default)]
#[require(Transform, Visibility, Highlight)]
pub struct Button3d {
    /// How far the cap sinks when pressed (local units).
    pub travel: f32,
    pub enabled: bool,
}

impl Default for Button3d {
    fn default() -> Self {
        Self { travel: 0.02, enabled: true }
    }
}

/// The moving part of a [`Button3d`]; put the model and label under it.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct ButtonCap {
    press: f32,
}

/// A button was activated (ray click, or fingertip push).
#[derive(Message, Debug, Clone, Copy)]
pub struct ButtonActivated {
    pub button: Entity,
    pub pointer: Entity,
}

/// Convenience bundle for the socket of a button of the given size (width, height, depth).
pub fn button_socket(size: Vec3) -> impl Bundle {
    let travel = size.z * 0.45;
    // A fingertip selects 6 mm in, the press depth the original gives its poke buttons
    // ("Set Surface Press Depth"); the cap then clicks down the rest of its travel.
    let poke_travel = travel.min(0.006);
    (Button3d { travel, enabled: true }, Interactable::cuboid(size * 0.5).with_poke_travel(poke_travel))
}

fn activate_buttons(
    mut interactions: MessageReader<Interaction3d>,
    buttons: Query<&Button3d>,
    mut out: MessageWriter<ButtonActivated>,
) {
    for interaction in interactions.read() {
        if interaction.is_activate()
            && let Ok(button) = buttons.get(interaction.target)
            && button.enabled
        {
            out.write(ButtonActivated { button: interaction.target, pointer: interaction.pointer });
        }
    }
}

fn animate_buttons(
    time: Res<Time>,
    mut buttons: Query<(&Button3d, &InteractState, &mut Interactable, &mut Highlight, &Children)>,
    mut caps: Query<(&mut ButtonCap, &mut Transform)>,
) {
    let blend = 1.0 - (-time.delta_secs() * 22.0).exp();
    for (button, state, mut interactable, mut highlight, children) in &mut buttons {
        if interactable.enabled != button.enabled {
            interactable.enabled = button.enabled;
        }
        let pressed = button.enabled && state.pressed > 0;
        let hovered = button.enabled && state.hovered > 0;
        // RayInteractablesSelector: outline (and darken) the model while it is hovered.
        highlight.set_if_neq(if hovered || pressed { Highlight::ON } else { Highlight::OFF });
        for child in children.iter() {
            let Ok((mut cap, mut transform)) = caps.get_mut(child) else {
                continue;
            };
            cap.press += ((pressed as u8 as f32) - cap.press) * blend;
            // A fingertip moves the cap directly (PokeInteractableVisual); a ray press, or a
            // finger that has reached the bottom, plays the key travel.
            let pushed = if button.enabled && button.travel > 0.0 { state.push / button.travel } else { 0.0 };
            let sunk = cap.press.max(pushed).clamp(0.0, 1.0);
            transform.translation.z = -button.travel * sunk;
            transform.scale = Vec3::splat(1.0 - 0.03 * sunk);
        }
    }
}

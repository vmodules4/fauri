//! Things thrown about a scene, without a physics engine: plain numbers, the same on every
//! machine that is given the same throw.
//!
//! * [`Solids`]: what is solid, as triangles in a grid of cells per mesh. Taken from a scene's
//!   colliders as authored ([`Solids::add_authored`]) or from its meshes as drawn
//!   ([`Solids::add_drawn`]); asked what a ray meets first ([`Solids::cast`]) and what a body
//!   at a place is pressed into ([`Solids::touch`]). The application keeps it as a resource
//!   and says when to take the scene anew.
//! * [`Form`]: what a body is shaped like (a ball, a cylinder, a box): how far it reaches
//!   against a surface, how it lies stable on a floor and whether it rolls.
//! * [`step`]: a [`Body`] under gravity for a moment: it bounces off what it touches, slides
//!   or rolls with dry friction and comes to rest.
//! * [`grounded`]: how a body on a floor turns: it falls over to lie stable and takes the spin
//!   of its rolling.
//!
//! Nothing here moves an entity: the application owns the body's state, steps it and places
//! its entity. Bodies do not collide with each other.

mod flight;
mod form;
mod solids;
mod tumble;

pub use flight::{Body, Bounce, Feel, GRAVITY, Met, Stepped, Touch, step};
pub use form::{Form, Ground};
pub use solids::{SolidSources, Solids};
pub use tumble::grounded;

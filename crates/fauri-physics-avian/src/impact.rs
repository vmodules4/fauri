//! Hits of the bodies that ask for them.

use avian3d::prelude::*;
use bevy::prelude::*;

/// On a body's collider: its hits are told as [`Impact`]s.
#[derive(Component, Debug, Clone, Copy, Default)]
#[require(CollisionEventsEnabled)]
pub struct Impacts;

/// `body` started touching `other` at `at`, coming at `speed` into it; `normal` points out of
/// `other`, to the body. Both are the entities of the colliders.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Impact {
    pub body: Entity,
    pub other: Entity,
    pub at: Vec3,
    pub normal: Vec3,
    pub speed: f32,
}

pub(crate) fn report(mut started: MessageReader<CollisionStart>, collisions: Collisions, asking: Query<(), With<Impacts>>, mut impacts: MessageWriter<Impact>) {
    for start in started.read() {
        let Some(pair) = collisions.get(start.collider1, start.collider2) else { continue };
        // The point the bodies come together at the fastest.
        let fastest = pair.manifolds.iter().flat_map(|manifold| manifold.points.iter().map(move |point| (manifold.normal, point))).min_by(|a, b| a.1.normal_speed.total_cmp(&b.1.normal_speed));
        let Some((normal, point)) = fastest else { continue };
        let speed = (-point.normal_speed).max(0.0);
        // The pair's normal points from its first collider to its second.
        for (body, other, normal) in [(pair.collider1, pair.collider2, -normal), (pair.collider2, pair.collider1, normal)] {
            if asking.contains(body) {
                impacts.write(Impact { body, other, at: point.point, normal, speed });
            }
        }
    }
}

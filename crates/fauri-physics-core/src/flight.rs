//! A thrown body's flight: a body under gravity that bounces off what it touches, rolls and
//! comes to rest. Plain numbers, the same on every player: no physics engine.

use bevy::prelude::*;

/// World units a second squared (the original's physics).
pub const GRAVITY: f32 = 9.81;
/// How much of the speed along a surface is left after a bounce.
const SLIDE: f32 = 0.7;
/// Into a surface slower than this (world units a second) a body does not bounce: it lies on
/// it or rolls along it.
const IMPACT_SPEED: f32 = 0.6;
/// A floor is a surface whose normal points up at least this much.
const FLOOR_UP: f32 = 0.6;
/// On a floor slower than this (world units a second) the body lies still.
const REST_SPEED: f32 = 0.2;
/// Wedged between slopes (no floor under it) it lies still once slower than this.
const WEDGED_SPEED: f32 = 0.15;
/// A move takes the body no further than this share of its thinnest half, so that it cannot
/// pass a wall between two looks.
const MOVE_SHARE: f32 = 0.5;
const MAX_MOVES: f32 = 40.0;
/// How many surfaces a body is pushed out of at one place (a corner is three).
const PUSHES: usize = 4;

/// A body in flight: its centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub position: Vec3,
    pub velocity: Vec3,
}

/// How a body takes a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feel {
    /// How much of the speed into a surface comes back out.
    pub bounce: f32,
    /// How fast it loses speed along a surface it lies on (world units a second squared): dry
    /// friction, the same at any speed, so it stops rather than creeps.
    pub grip: f32,
}

/// What a ray met: how far along it, and the surface's normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Met<T> {
    pub distance: f32,
    pub normal: Vec3,
    pub what: T,
}

/// A body is `depth` into `what` at `point`; `normal` points out of the surface, to the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch<T> {
    pub point: Vec3,
    pub normal: Vec3,
    pub depth: f32,
    pub what: T,
}

/// A body bounced off `what` at `at`, having hit it at `speed` (into the surface).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounce<T> {
    pub at: Vec3,
    pub normal: Vec3,
    pub speed: f32,
    pub what: T,
}

/// What a step of a flight came to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stepped<T> {
    /// The hardest bounce of the step.
    pub bounce: Option<Bounce<T>>,
    /// The normal of the floor the body is on.
    pub floor: Option<Vec3>,
    /// It is on a floor, or wedged between slopes, and slow enough to lie still.
    pub rests: bool,
}

/// Moves the body by `dt` seconds. `thin` is its thinnest half; `touch(centre)` says what a
/// body there is pressed into the deepest.
pub fn step<T: Copy>(body: &mut Body, dt: f32, thin: f32, feel: Feel, touch: impl Fn(Vec3) -> Option<Touch<T>>) -> Stepped<T> {
    let moves = (body.velocity.length() * dt / (thin * MOVE_SHARE).max(1e-4)).ceil().clamp(1.0, MAX_MOVES);
    let part = dt / moves;
    let mut stepped = Stepped { bounce: None, floor: None, rests: false };
    let mut touched = false;
    for _ in 0..moves as usize {
        body.velocity.y -= GRAVITY * part;
        body.position += body.velocity * part;
        for _ in 0..PUSHES {
            let Some(met) = touch(body.position) else { break };
            body.position += met.normal * met.depth;
            touched = true;
            if met.normal.y >= FLOOR_UP {
                stepped.floor = Some(met.normal);
            }
            let into = -body.velocity.dot(met.normal);
            if into <= 0.0 {
                continue;
            }
            let along = body.velocity + met.normal * into;
            if into < IMPACT_SPEED {
                let speed = along.length();
                body.velocity = if speed > feel.grip * part { along * (1.0 - feel.grip * part / speed) } else { Vec3::ZERO };
                continue;
            }
            body.velocity = along * SLIDE + met.normal * (into * feel.bounce);
            if stepped.bounce.is_none_or(|bounce| into > bounce.speed) {
                stepped.bounce = Some(Bounce { at: met.point, normal: met.normal, speed: into, what: met.what });
            }
        }
    }
    stepped.rests = touched && body.velocity.length() < if stepped.floor.is_some() { REST_SPEED } else { WEDGED_SPEED };
    stepped
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f32 = 0.05;
    const FEEL: Feel = Feel { bounce: 0.35, grip: 3.0 };

    /// A floor at y = 0 and a wall at x = 3, for a ball.
    fn room(center: Vec3) -> Option<Touch<&'static str>> {
        let floor = Touch { point: Vec3::new(center.x, 0.0, center.z), normal: Vec3::Y, depth: RADIUS - center.y, what: "floor" };
        let wall = Touch { point: Vec3::new(3.0, center.y, center.z), normal: Vec3::NEG_X, depth: RADIUS - (3.0 - center.x), what: "wall" };
        [floor, wall].into_iter().filter(|touch| touch.depth > 0.0).max_by(|a, b| a.depth.total_cmp(&b.depth))
    }

    #[test]
    fn a_thrown_ball_bounces_off_the_wall_and_comes_to_rest_on_the_floor() {
        let mut body = Body { position: Vec3::new(0.0, 1.0, 0.0), velocity: Vec3::new(6.0, 2.0, 0.0) };
        let mut met = Vec::new();
        let mut rested = false;
        for _ in 0..2000 {
            let stepped = step(&mut body, 1.0 / 90.0, RADIUS, FEEL, room);
            met.extend(stepped.bounce.map(|bounce| bounce.what));
            assert!(body.position.y >= RADIUS - 1e-4 && body.position.x <= 3.0 - RADIUS + 1e-4, "never in the floor or the wall: {:?}", body.position);
            if stepped.rests {
                rested = true;
                break;
            }
        }
        assert_eq!(met.first(), Some(&"wall"));
        assert!(rested && met.last() == Some(&"floor") && met.len() < 12, "{met:?}");
        assert!((body.position.y - RADIUS).abs() < 0.01, "{:?}", body.position);
    }

    #[test]
    fn a_fast_ball_does_not_pass_a_wall_and_a_slow_one_rolls_to_a_stop() {
        let mut fast = Body { position: Vec3::new(2.8, 1.0, 0.0), velocity: Vec3::new(30.0, 0.0, 0.0) };
        let stepped = step(&mut fast, 1.0 / 30.0, RADIUS, FEEL, room);
        assert!(fast.position.x < 3.0 && fast.velocity.x < 0.0 && stepped.bounce.is_some_and(|bounce| bounce.what == "wall"), "{fast:?}");
        // Along the floor: no bounces, slower and slower.
        let mut slow = Body { position: Vec3::new(0.0, RADIUS, 0.0), velocity: Vec3::new(2.0, 0.0, 0.0) };
        let mut rested = false;
        for _ in 0..400 {
            let stepped = step(&mut slow, 1.0 / 90.0, RADIUS, FEEL, room);
            assert!(stepped.bounce.is_none() && stepped.floor == Some(Vec3::Y));
            if stepped.rests {
                rested = true;
                break;
            }
        }
        // Dry friction: from 2 a second at 3 a second squared it stops after two thirds of a unit.
        assert!(rested && (slow.position.x - 2.0 / 3.0).abs() < 0.05 && slow.velocity.length() < REST_SPEED, "{slow:?}");
        // In a groove between two slopes there is no floor, and it still comes to rest.
        let groove = |center: Vec3| {
            let normal = Vec3::new(-2.0 * center.x.signum(), 1.0, 0.0).normalize();
            let depth = RADIUS - center.dot(normal);
            (depth > 0.0).then_some(Touch { point: center - normal * (RADIUS - depth), normal, depth, what: "slope" })
        };
        let mut wedged = Body { position: Vec3::new(0.3, 1.0, 0.0), velocity: Vec3::ZERO };
        assert!((0..2000).any(|_| step(&mut wedged, 1.0 / 90.0, RADIUS, FEEL, groove).rests), "{wedged:?}");
        assert!(wedged.position.x.abs() < 0.1 && wedged.position.y < 0.3, "{wedged:?}");
    }

    #[test]
    fn nothing_in_the_way_is_a_parabola() {
        let mut body = Body { position: Vec3::ZERO, velocity: Vec3::new(2.0, 3.0, 0.0) };
        for _ in 0..100 {
            assert!(step(&mut body, 0.01, 0.05, FEEL, |_| None::<Touch<()>>).bounce.is_none());
        }
        assert!((body.position.x - 2.0).abs() < 1e-4);
        assert!((body.position.y - (3.0 - GRAVITY / 2.0)).abs() < 0.06, "{}", body.position.y);
    }
}

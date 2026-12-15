//! How a body on a floor turns: it falls over towards lying stable, faster and faster, and
//! its other spin comes to that of its rolling.

use bevy::prelude::*;

use crate::Ground;

/// A body on a floor falls over this fast (radians a second squared, at a right angle; less
/// when nearly flat, never less than `TIP_LEAST` of it).
const TIP: f32 = 34.0;
const TIP_LEAST: f32 = 0.25;
/// On a floor a body's spin comes to that of its rolling this fast (a share a second).
const SPIN_GRIP: f32 = 18.0;
/// A body lies still once it leans less than this (radians) and spins slower than this
/// (radians a second) beyond its rolling.
const FLAT: f32 = 0.02;
const STILL_SPIN: f32 = 0.6;

/// A body turned by `turned` and spinning at `spin` (world, radians a second), on a floor for
/// `dt` seconds. Changes the spin; gives how the body is turned now and whether it lies flat
/// and still.
pub fn grounded(ground: Ground, spin: &mut Vec3, turned: Quat, dt: f32) -> (Quat, bool) {
    let other = *spin - ground.turn * spin.dot(ground.turn);
    let other = other.lerp(ground.roll, (SPIN_GRIP * dt).min(1.0));
    let rolled = Quat::from_scaled_axis(other * dt);
    if ground.lean < 1e-4 || ground.turn == Vec3::ZERO {
        *spin = other;
        return ((rolled * turned).normalize(), (other - ground.roll).length() < STILL_SPIN);
    }
    // It falls faster and faster, and stops dead once flat.
    let falling = spin.dot(ground.turn) + TIP * ground.lean.sin().max(TIP_LEAST) * dt;
    let landed = falling * dt >= ground.lean;
    let turn = if landed { ground.lean } else { falling * dt };
    *spin = other + ground.turn * if landed { 0.0 } else { falling };
    ((Quat::from_axis_angle(ground.turn, turn) * rolled * turned).normalize(), ground.lean - turn < FLAT && (other - ground.roll).length() < STILL_SPIN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Form;

    #[test]
    fn a_leaning_bottle_falls_over_faster_and_faster_and_then_lies_still() {
        let bottle = Form::round(Vec3::new(0.12, 0.25, 0.12));
        let (mut turned, mut spin, mut leans, mut steps) = (Quat::from_rotation_z(0.7), Vec3::ZERO, Vec::new(), 0);
        loop {
            let ground = bottle.ground(turned, Vec3::Y, Vec3::ZERO);
            leans.push(ground.lean);
            let still;
            (turned, still) = grounded(ground, &mut spin, turned, 1.0 / 90.0);
            steps += 1;
            if still {
                break;
            }
            assert!(steps < 90, "it never lay down: {leans:?}");
        }
        assert!(steps > 8, "not at once: {steps}");
        // Each step turns it more than the one before (the last one only as far as flat).
        let turns: Vec<f32> = leans.windows(2).map(|pair| pair[0] - pair[1]).collect();
        let turns = &turns[..turns.len() - 1];
        assert!(turns.windows(2).all(|pair| pair[1] > pair[0]), "{turns:?}");
        assert!(bottle.ground(turned, Vec3::Y, Vec3::ZERO).lean < 1e-3 && spin.length() < 1e-4);
    }

    #[test]
    fn a_ball_on_a_floor_takes_the_spin_of_its_rolling() {
        let ball = Form::Ball { radius: 0.4 };
        let (mut turned, mut spin) = (Quat::IDENTITY, Vec3::new(0.0, 9.0, 0.0));
        for _ in 0..90 {
            (turned, _) = grounded(ball.ground(turned, Vec3::Y, Vec3::new(0.0, 0.0, 2.0)), &mut spin, turned, 1.0 / 90.0);
        }
        assert!((spin - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-3, "{spin}");
    }
}

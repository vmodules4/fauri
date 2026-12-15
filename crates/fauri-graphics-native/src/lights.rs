//! Point lights: up to [`MAX_POINT_LIGHTS`] in the frame uniforms, in Bevy's units and with its
//! range window, so a scene looks as it does in Bevy - but without shadows (`shadow_maps_enabled`
//! is ignored). Every light adds diffuse light; highlights come only from the two lights that matter
//! most for the object drawn (`pick`, per draw on the CPU: a pixel then evaluates two highlights
//! at most, whatever the scene has).

use bevy::prelude::*;

/// Most point lights a frame has; the rest (the least significant at the eyes) are left out.
pub const MAX_POINT_LIGHTS: usize = 8;

/// A point light as the shaders read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointLightData {
    pub position: Vec3,
    /// Linear colour times luminous intensity (lumens / 4 pi, as Bevy converts its lumens).
    pub color: Vec3,
    /// `1 / range^2`: the light fades to nothing at its range (Bevy's window).
    pub inverse_range_squared: f32,
    /// Sphere light radius: widens the highlight (Bevy's roughness term), 0 for a point.
    pub radius: f32,
}

impl PointLightData {
    pub fn new(position: Vec3, light: &PointLight) -> Self {
        let color = light.color.to_linear().to_vec3() * (light.intensity / (4.0 * std::f32::consts::PI));
        Self { position, color, inverse_range_squared: 1.0 / (light.range * light.range).max(1e-6), radius: light.radius }
    }

    /// The light's brightness at `at` before the surface's angle (luminance): Bevy's inverse
    /// square times its range window. `margin`: the nearest point within this distance of `at`
    /// counts (an object's bounding sphere).
    pub fn reaching(&self, at: Vec3, margin: f32) -> f32 {
        let distance = (self.position.distance(at) - margin).max(0.0);
        let squared = distance * distance;
        let window = (1.0 - (squared * self.inverse_range_squared).powi(2)).clamp(0.0, 1.0);
        luminance(self.color) * window * window / squared.max(0.01)
    }
}

fn luminance(color: Vec3) -> f32 {
    color.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The lights to upload, most significant at `eye` first, at most [`MAX_POINT_LIGHTS`]: what
/// is left out is what the viewer would miss least (for a scene with more than the limit).
pub fn ordered(lights: &[PointLightData], eye: Vec3) -> Vec<PointLightData> {
    let mut ordered = lights.to_vec();
    // The range window is left out here: a light far from the eyes still lights what is near it.
    ordered.sort_by(|a, b| (luminance(b.color) / b.position.distance_squared(eye).max(1.0)).total_cmp(&(luminance(a.color) / a.position.distance_squared(eye).max(1.0))));
    ordered.truncate(MAX_POINT_LIGHTS);
    ordered
}

/// The two lights whose highlights an object at `center` (bounding radius `radius`) shows: the
/// brightest there. Indices + 1 into `lights`, 0 for none (as `Draw::lights` in the shader).
pub fn pick(lights: &[PointLightData], center: Vec3, radius: f32) -> [u32; 4] {
    let mut best = [(0.0f32, 0u32); 2];
    for (index, light) in lights.iter().enumerate() {
        let reaching = light.reaching(center, radius);
        if reaching <= 0.0 {
            continue;
        }
        if reaching > best[0].0 {
            best = [(reaching, index as u32 + 1), best[0]];
        } else if reaching > best[1].0 {
            best[1] = (reaching, index as u32 + 1);
        }
    }
    [best[0].1, best[1].1, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(x: f32, lumens: f32, range: f32) -> PointLightData {
        PointLightData::new(Vec3::new(x, 0.0, 0.0), &PointLight { intensity: lumens, range, ..default() })
    }

    /// Bevy's units: lumens / 4 pi, white stays white.
    #[test]
    fn intensity_is_bevys() {
        let white = light(0.0, 4.0 * std::f32::consts::PI, 1.0);
        assert!((white.color - Vec3::ONE).abs().max_element() < 1e-5, "{:?}", white.color);
    }

    /// Nothing beyond the range; the two brightest at the object win.
    #[test]
    fn picks_the_brightest_in_range() {
        let lights = [light(0.0, 100.0, 1.0), light(5.0, 1000.0, 1.0), light(0.5, 50.0, 2.0), light(-0.2, 10.0, 2.0)];
        assert_eq!(lights[1].reaching(Vec3::ZERO, 0.0), 0.0);
        let picked = pick(&lights, Vec3::new(0.3, 0.0, 0.0), 0.0);
        assert_eq!(picked, [3, 1, 0, 0]);
        assert_eq!(pick(&lights, Vec3::new(50.0, 0.0, 0.0), 0.0), [0; 4]);
    }

    /// Over the limit, the lights far from the eyes go first.
    #[test]
    fn keeps_the_nearest() {
        let lights: Vec<_> = (0..12).map(|i| light(i as f32 * 3.0, 100.0, 2.0)).collect();
        let kept = ordered(&lights, Vec3::ZERO);
        assert_eq!(kept.len(), MAX_POINT_LIGHTS);
        assert!(kept.iter().all(|light| light.position.x < 24.0));
    }
}

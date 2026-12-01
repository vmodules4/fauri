//! Lights, colliders and cameras -> Bevy lights and `eng_scene` data.
//!
//! Lights: URP keeps intensities unit-less and linear (`lightsUseLinearIntensity`), with the
//! same range window as Bevy (`(1 - (d/r)^4)^2 / d^2`) and no `1/pi` in its diffuse term. With
//! the camera exposure pinned to 1 (`eng_graphics_core::UNIT_EXPOSURE_EV100`) a point or spot
//! light of Unity intensity `I` matches a Bevy light of `I * 4 pi^2` lumens (Bevy divides by
//! `4 pi` for the luminous intensity and by `pi` in the diffuse term), a directional light
//! `I * pi` lux. Colours are sRGB like every Unity colour.

use std::f32::consts::PI;

use bevy::prelude::*;
use eng_scene::{Axis3, BoxCollider, CapsuleCollider, MeshCollider, SceneCamera, SphereCollider};

use super::convert::position;
use super::value::flag;
use super::yaml::Value;

pub enum Light {
    Point(PointLight),
    Spot(SpotLight),
    Directional(DirectionalLight),
}

pub fn light(body: &Value) -> Result<Light, String> {
    let c = body.get("m_Color").map(Value::color).unwrap_or([1.0; 4]);
    let color = Color::srgb(c[0], c[1], c[2]);
    let intensity = body.get("m_Intensity").and_then(Value::f32).unwrap_or(1.0);
    let range = body.get("m_Range").and_then(Value::f32).unwrap_or(10.0);
    let shadows = body.path("m_Shadows.m_Type").and_then(Value::i64).unwrap_or(0) != 0;
    let lumens = intensity * 4.0 * PI * PI;
    Ok(match body.get("m_Type").and_then(Value::i64).unwrap_or(2) {
        0 => {
            let outer = body.get("m_SpotAngle").and_then(Value::f32).unwrap_or(30.0).to_radians() / 2.0;
            let inner = body.get("m_InnerSpotAngle").and_then(Value::f32).map(|a| a.to_radians() / 2.0).unwrap_or(outer * 0.8);
            Light::Spot(SpotLight { color, intensity: lumens, range, shadow_maps_enabled: shadows, outer_angle: outer, inner_angle: inner, ..default() })
        }
        1 => Light::Directional(DirectionalLight { color, illuminance: intensity * PI, shadow_maps_enabled: shadows, ..default() }),
        2 => Light::Point(PointLight { color, intensity: lumens, range, shadow_maps_enabled: shadows, radius: 0.0, ..default() }),
        other => return Err(format!("light type {other} (area lights are baked only) is not converted")),
    })
}

pub fn box_collider(body: &Value) -> BoxCollider {
    BoxCollider {
        center: position(body.get("m_Center").map(Value::vec3).unwrap_or_default()),
        size: Vec3::from(body.get("m_Size").map(Value::vec3).unwrap_or([1.0; 3])),
        trigger: flag(body, "m_IsTrigger", false),
        enabled: flag(body, "m_Enabled", true),
    }
}

pub fn sphere_collider(body: &Value) -> SphereCollider {
    SphereCollider {
        center: position(body.get("m_Center").map(Value::vec3).unwrap_or_default()),
        radius: body.get("m_Radius").and_then(Value::f32).unwrap_or(0.5),
        trigger: flag(body, "m_IsTrigger", false),
        enabled: flag(body, "m_Enabled", true),
    }
}

pub fn capsule_collider(body: &Value) -> CapsuleCollider {
    CapsuleCollider {
        center: position(body.get("m_Center").map(Value::vec3).unwrap_or_default()),
        radius: body.get("m_Radius").and_then(Value::f32).unwrap_or(0.5),
        height: body.get("m_Height").and_then(Value::f32).unwrap_or(2.0),
        axis: match body.get("m_Direction").and_then(Value::i64).unwrap_or(1) {
            0 => Axis3::X,
            2 => Axis3::Z,
            _ => Axis3::Y,
        },
        trigger: flag(body, "m_IsTrigger", false),
        enabled: flag(body, "m_Enabled", true),
    }
}

/// `mesh` is the asset path of the collider's mesh (first submesh).
pub fn mesh_collider(body: &Value, mesh: String) -> MeshCollider {
    MeshCollider { mesh, convex: flag(body, "m_Convex", false), trigger: flag(body, "m_IsTrigger", false), enabled: flag(body, "m_Enabled", true) }
}

/// A perspective camera's placement (orthographic cameras are reported by the caller).
pub fn camera(body: &Value) -> SceneCamera {
    SceneCamera {
        fov_degrees: body.get("field of view").and_then(Value::f32).unwrap_or(60.0),
        near: body.get("near clip plane").and_then(Value::f32).unwrap_or(0.3),
        far: body.get("far clip plane").and_then(Value::f32).unwrap_or(1000.0),
        enabled: flag(body, "m_Enabled", true),
    }
}

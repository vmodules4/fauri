//! Unity animation clips (`.anim`, class 74) -> glTF animation (`clip_glb.rs`).
//!
//! Position, rotation (quaternion) and scale curves keep their keys and Hermite tangents
//! exactly: glTF `CUBICSPLINE` is the same curve (tangents per second, scaled by the key
//! interval). Positions and rotations are converted to Bevy space like transforms
//! (`convert.rs`). Euler curves are evaluated per component as Unity does, turned into
//! quaternions (Z, X, Y order) and sampled at the clip's sample rate (`LINEAR`). Curves with
//! stepped or weighted tangents are sampled too (weights ignored), a single key is one sample. Float curves (active
//! flags, material properties) are reported and left out.

use super::clip_glb::{self, Channel};
use super::convert::unity_euler;
use super::yaml::Value;

struct Key {
    time: f32,
    value: Vec<f32>,
    in_slope: Vec<f32>,
    out_slope: Vec<f32>,
    weighted: bool,
}

const COMPONENTS: [&str; 4] = ["x", "y", "z", "w"];

fn keys(curve: &Value, width: usize) -> Vec<Key> {
    let read = |value: Option<&Value>| -> Vec<f32> { (0..width).map(|i| value.and_then(|v| v.get(COMPONENTS[i])).and_then(Value::f32).unwrap_or(0.0)).collect() };
    curve
        .path("curve.m_Curve")
        .map(Value::seq)
        .unwrap_or_default()
        .iter()
        .map(|key| Key {
            time: key.get("time").and_then(Value::f32).unwrap_or(0.0),
            value: read(key.get("value")),
            in_slope: read(key.get("inSlope")),
            out_slope: read(key.get("outSlope")),
            weighted: key.get("weightedMode").and_then(Value::i64).unwrap_or(0) != 0,
        })
        .collect()
}

/// Unity's Hermite curve at `time` (held before the first and after the last key; a
/// non-finite tangent holds the left value up to the next key).
fn evaluate(keys: &[Key], component: usize, time: f32) -> f32 {
    let first = &keys[0];
    if time <= first.time {
        return first.value[component];
    }
    for pair in keys.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if time > b.time {
            continue;
        }
        let dt = b.time - a.time;
        let (m0, m1) = (a.out_slope[component], b.in_slope[component]);
        if dt <= 0.0 || !m0.is_finite() || !m1.is_finite() {
            return if time < b.time { a.value[component] } else { b.value[component] };
        }
        let s = (time - a.time) / dt;
        let (s2, s3) = (s * s, s * s * s);
        return (2.0 * s3 - 3.0 * s2 + 1.0) * a.value[component] + (s3 - 2.0 * s2 + s) * dt * m0 + (-2.0 * s3 + 3.0 * s2) * b.value[component] + (s3 - s2) * dt * m1;
    }
    keys[keys.len() - 1].value[component]
}

/// Sample times: the rate's grid over the keys' span, plus every key.
fn sample_times(keys: &[Key], rate: f32) -> Vec<f32> {
    let (start, end) = (keys[0].time, keys[keys.len() - 1].time);
    let mut times: Vec<f32> = (0..).map(|i| start + i as f32 / rate).take_while(|t| *t < end).collect();
    times.extend(keys.iter().map(|key| key.time));
    times.sort_by(f32::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    times
}

/// One Unity curve -> a channel; `map` takes Unity values (or tangents) to Bevy's.
fn channel(curve: &Value, width: usize, property: &'static str, rate: f32, map: fn(&mut [f32])) -> Option<Channel> {
    let keys = keys(curve, width);
    if keys.is_empty() {
        return None;
    }
    let path = curve.get("path").and_then(Value::str).unwrap_or_default().to_owned();
    // A single key is a constant: written as one sample.
    let exact = keys.len() > 1 && keys.iter().all(|key| !key.weighted && key.in_slope.iter().chain(&key.out_slope).all(|s| s.is_finite()));
    let (interpolation, times, values) = if exact {
        let mut values = Vec::new();
        for key in &keys {
            for part in [&key.in_slope, &key.value, &key.out_slope] {
                let mut part = part.clone();
                map(&mut part);
                values.extend(part);
            }
        }
        ("CUBICSPLINE", keys.iter().map(|key| key.time).collect(), values)
    } else {
        let times = sample_times(&keys, rate);
        let mut values = Vec::new();
        for &time in &times {
            let mut sample: Vec<f32> = (0..width).map(|c| evaluate(&keys, c, time)).collect();
            map(&mut sample);
            values.extend(sample);
        }
        ("LINEAR", times, values)
    };
    Some(Channel { path, property, interpolation, times, values, width })
}

fn position(v: &mut [f32]) {
    v[2] = -v[2];
}

fn rotation(v: &mut [f32]) {
    v[0] = -v[0];
    v[1] = -v[1];
}

fn keep(_: &mut [f32]) {}

/// An Euler-angle curve, sampled into quaternions.
fn euler_channel(curve: &Value, rate: f32) -> Option<Channel> {
    let keys = keys(curve, 3);
    if keys.is_empty() {
        return None;
    }
    let times = sample_times(&keys, rate);
    let mut values: Vec<f32> = Vec::new();
    let mut previous = [0.0, 0.0, 0.0, 1.0f32];
    for &time in &times {
        let degrees = [0, 1, 2].map(|c| evaluate(&keys, c, time));
        let mut q = unity_euler(degrees);
        rotation(&mut q);
        // Stay on the same hemisphere as the previous sample so interpolation takes the short way.
        if q.iter().zip(previous).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
            q = q.map(|c| -c);
        }
        previous = q;
        values.extend(q);
    }
    let path = curve.get("path").and_then(Value::str).unwrap_or_default().to_owned();
    Some(Channel { path, property: "rotation", interpolation: "LINEAR", times, values, width: 4 })
}

/// The clip's glTF file and notes on what was left out.
pub fn convert(clip: &Value, name: &str, generator: &str) -> Result<(Vec<u8>, Vec<String>), String> {
    let rate = clip.get("m_SampleRate").and_then(Value::f32).unwrap_or(60.0).max(1.0);
    let mut channels = Vec::new();
    let list = |key: &str| clip.get(key).map(Value::seq).unwrap_or_default().to_vec();
    channels.extend(list("m_PositionCurves").iter().filter_map(|c| channel(c, 3, "translation", rate, position)));
    channels.extend(list("m_RotationCurves").iter().filter_map(|c| channel(c, 4, "rotation", rate, rotation)));
    channels.extend(list("m_ScaleCurves").iter().filter_map(|c| channel(c, 3, "scale", rate, keep)));
    channels.extend(list("m_EulerCurves").iter().filter_map(|c| euler_channel(c, rate)));
    let mut notes = Vec::new();
    for key in ["m_FloatCurves", "m_PPtrCurves", "m_CompressedRotationCurves"] {
        let count = list(key).len();
        if count > 0 {
            notes.push(format!("{name}: {count} {key} left out"));
        }
    }
    if channels.is_empty() {
        return Err(format!("{name}: no transform curves"));
    }
    Ok((clip_glb::write(name, &channels, generator), notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unity::yaml::parse_documents;

    #[test]
    fn hermite_matches_unity_curves() {
        let text = "--- !u!74 &1\nAnimationClip:\n  m_PositionCurves:\n  - curve:\n      m_Curve:\n      - time: 0\n        value: {x: 0, y: 1, z: 2}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: 0, y: 0, z: 0}\n      - time: 2\n        value: {x: 4, y: 1, z: -2}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: 0, y: 0, z: 0}\n    path: Lid/Hinge\n";
        let docs = parse_documents(text).unwrap();
        let curve = &docs[0].body.get("m_PositionCurves").unwrap().seq()[0];
        let k = keys(curve, 3);
        // Flat tangents: smoothstep between the keys.
        assert!((evaluate(&k, 0, 1.0) - 2.0).abs() < 1e-6);
        assert!((evaluate(&k, 0, 0.5) - 4.0 * 0.15625).abs() < 1e-6);
        let channel = channel(curve, 3, "translation", 60.0, position).unwrap();
        assert_eq!((channel.interpolation, channel.path.as_str()), ("CUBICSPLINE", "Lid/Hinge"));
        // in-tangent, value, out-tangent per key; z flipped.
        assert_eq!(&channel.values[3..6], &[0.0, 1.0, -2.0]);
        assert_eq!(&channel.values[12..15], &[4.0, 1.0, 2.0]);
    }

    /// Two keys of `Right Hand_R_Sign_1_Fix.anim` (a finger bone's quaternion curve) and the
    /// whole Euler curve of `Right_Hand_Up.anim` (the arm, stepped tangents included), as the
    /// Unity files have them.
    #[test]
    fn hand_clips_convert() {
        let text = "--- !u!74 &1\nAnimationClip:\n  m_SampleRate: 30\n  m_RotationCurves:\n  - curve:\n      m_Curve:\n      - time: 0\n        value: {x: -0.3471834, y: -0.0055611697, z: 0.20270963, w: 0.91560996}\n        inSlope: {x: 0, y: 0, z: 0, w: 0}\n        outSlope: {x: 0.28128862, y: 0.052155655, z: -0.011468678, w: 0.10781049}\n        weightedMode: 0\n      - time: 0.06666667\n        value: {x: -0.3120143, y: 0.0009286172, z: 0.20117566, w: 0.92853355}\n        inSlope: {x: 0.9694235, y: 0.17731752, z: -0.047322888, w: 0.32821026}\n        outSlope: {x: 0.96942353, y: 0.17731756, z: -0.047322877, w: 0.32821026}\n        weightedMode: 0\n    path: Right Hand/Bone/Bone.001\n  m_EulerCurves:\n  - curve:\n      m_Curve:\n      - time: 0\n        value: {x: 0, y: 0, z: 0}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: -Infinity, y: 0, z: 0}\n      - time: 0.6666667\n        value: {x: 0, y: -90, z: 160}\n        inSlope: {x: 0, y: 2.4139881E-05, z: -4.2915344E-05}\n        outSlope: {x: -Infinity, y: -Infinity, z: -Infinity}\n      - time: 3.3333333\n        value: {x: 0, y: -90, z: 160}\n        inSlope: {x: 0, y: 0, z: 0}\n        outSlope: {x: -Infinity, y: 0, z: 0}\n      - time: 4\n        value: {x: 0, y: 0, z: 0}\n        inSlope: {x: 0, y: -1.5179298E-05, z: 0.00017166138}\n        outSlope: {x: 0, y: 0, z: 0}\n    path: \n";
        let docs = parse_documents(text).unwrap();
        let clip = &docs[0].body;
        let fingers = channel(&clip.get("m_RotationCurves").unwrap().seq()[0], 4, "rotation", 30.0, rotation).unwrap();
        assert_eq!((fingers.interpolation, fingers.path.as_str(), fingers.times.len()), ("CUBICSPLINE", "Right Hand/Bone/Bone.001", 2));
        // The first key's value, x and y negated (Bevy space).
        assert_eq!(&fingers.values[4..8], &[0.3471834, 0.0055611697, 0.20270963, 0.91560996]);
        let arm = euler_channel(&clip.get("m_EulerCurves").unwrap().seq()[0], 30.0).unwrap();
        assert_eq!((arm.interpolation, arm.path.as_str(), arm.width), ("LINEAR", "", 4));
        assert!(arm.times.iter().any(|t| (t - 3.3333333).abs() < 1e-4) && *arm.times.last().unwrap() == 4.0);
        let at = |time: f32| {
            let index = arm.times.iter().position(|t| (t - time).abs() < 1e-3).unwrap();
            bevy::math::Quat::from_slice(&arm.values[index * 4..index * 4 + 4])
        };
        let mut up = unity_euler([0.0, -90.0, 160.0]);
        rotation(&mut up);
        let up = bevy::math::Quat::from_array(up);
        // Up and held from 2/3 s to 3 1/3 s, back down at 4 s.
        assert!(at(1.0).angle_between(up) < 1e-3 && at(3.0).angle_between(up) < 1e-3);
        assert!(at(0.0).angle_between(bevy::math::Quat::IDENTITY) < 1e-3 && at(4.0).angle_between(bevy::math::Quat::IDENTITY) < 1e-3);
    }
}

//! Minimal binary glTF 2.0 writer for an animation-only file: a node tree named after the
//! animated objects (the root node is [`ROOT`]) and one animation whose channels move them.
//! Bevy names animation targets by the path of node names from the root, so a player binds
//! them by the same names under the object that plays the clip.

/// Name of the root node: the object that plays the clip.
pub const ROOT: &str = eng_scene::CLIP_ROOT;

pub struct Channel {
    /// Names below the root, `/`-separated (empty: the root itself).
    pub path: String,
    /// `translation`, `rotation` or `scale`.
    pub property: &'static str,
    /// `LINEAR`, `STEP` or `CUBICSPLINE` (then `values` holds in-tangent, value, out-tangent
    /// per key).
    pub interpolation: &'static str,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    /// 3 or 4.
    pub width: usize,
}

pub fn write(name: &str, channels: &[Channel], generator: &str) -> Vec<u8> {
    // Nodes: the root, then one per distinct path prefix.
    let mut nodes: Vec<(String, Vec<usize>)> = vec![(ROOT.to_owned(), Vec::new())];
    let mut paths: Vec<String> = vec![String::new()];
    for channel in channels {
        let mut parent = 0;
        let mut so_far = String::new();
        for part in channel.path.split('/').filter(|part| !part.is_empty()) {
            so_far = if so_far.is_empty() { part.to_owned() } else { format!("{so_far}/{part}") };
            parent = match paths.iter().position(|p| *p == so_far) {
                Some(index) => index,
                None => {
                    nodes.push((part.to_owned(), Vec::new()));
                    paths.push(so_far.clone());
                    let index = nodes.len() - 1;
                    nodes[parent].1.push(index);
                    index
                }
            };
        }
    }
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut samplers = Vec::new();
    let mut targets = Vec::new();
    for channel in channels {
        let node = paths.iter().position(|p| *p == channel.path.trim_matches('/')).unwrap();
        let min = channel.times.iter().copied().fold(f32::MAX, f32::min);
        let max = channel.times.iter().copied().fold(f32::MIN, f32::max);
        let input = push(&mut bin, &mut views, &mut accessors, &channel.times, "SCALAR", Some((min, max)));
        let kind = if channel.width == 4 { "VEC4" } else { "VEC3" };
        let output = push(&mut bin, &mut views, &mut accessors, &channel.values, kind, None);
        samplers.push(format!(r#"{{"input":{input},"output":{output},"interpolation":"{}"}}"#, channel.interpolation));
        targets.push(format!(r#"{{"sampler":{},"target":{{"node":{node},"path":"{}"}}}}"#, samplers.len() - 1, channel.property));
    }
    let node_json: Vec<String> = nodes
        .iter()
        .map(|(name, children)| {
            let name = escape(name);
            if children.is_empty() { format!(r#"{{"name":"{name}"}}"#) } else { format!(r#"{{"name":"{name}","children":{children:?}}}"#) }
        })
        .collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"{}"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{}],"animations":[{{"name":"{}","samplers":[{}],"channels":[{}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]}}"#,
        escape(generator),
        node_json.join(","),
        escape(name),
        samplers.join(","),
        targets.join(","),
        bin.len(),
        views.join(","),
        accessors.join(","),
    );
    container(json.into_bytes(), bin)
}

fn push(bin: &mut Vec<u8>, views: &mut Vec<String>, accessors: &mut Vec<String>, data: &[f32], kind: &str, bounds: Option<(f32, f32)>) -> usize {
    let offset = bin.len();
    for value in data {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{}}}"#, data.len() * 4));
    let width = match kind {
        "VEC4" => 4,
        "VEC3" => 3,
        _ => 1,
    };
    let bounds = bounds.map(|(min, max)| format!(r#","min":[{min}],"max":[{max}]"#)).unwrap_or_default();
    accessors.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"{kind}"{bounds}}}"#, views.len() - 1, data.len() / width));
    accessors.len() - 1
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn container(mut json: Vec<u8>, mut bin: Vec<u8>) -> Vec<u8> {
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

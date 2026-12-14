//! What each kind of node computes (Blender's `node.type`): the inputs it reads and the
//! expression its output is. See `emit` for how values are written and `ops` for the
//! operations of Math, Vector Math and Mix.

use eng_contract::{BLOCK_BILLBOARD, BLOCK_SCENE_HEIGHT, BLOCK_TIME};

use super::emit::{Gen, Res, Stage, Ty, Val};
use super::graph::{Node, number, numbers, vector};
use super::ops;

impl<'a> Gen<'a> {
    pub(super) fn value(&mut self, name: &str, node: &'a Node, out: &str) -> Res<Val> {
        let number = |code: String| Val { code, ty: Ty::F, color: false };
        let vector = |code: String| Val { code, ty: Ty::V, color: false };
        let color = |code: String| Val { code, ty: Ty::V, color: true };
        Ok(match (node.kind.as_str(), out) {
            ("VALUE", _) => number(format!("material.{}", self.param(name, node, 1)?)),
            ("RGB", _) => color(format!("material.{}.rgb", self.param(name, node, 4)?)),
            ("TEX_COORD" | "UVMAP", "UV") => {
                let at = if self.stage == Stage::Fragment { "in" } else { "v" };
                vector(format!("vec3<f32>({at}.uv.x, 1.0 - {at}.uv.y, 0.0)"))
            }
            ("NEW_GEOMETRY", "Position") => {
                let at = self.here(name, "the surface's position")?;
                vector(format!("vec3<f32>({at}.world.x, -{at}.world.z, {at}.world.y)"))
            }
            ("NEW_GEOMETRY", "Normal") => {
                let at = self.here(name, "the surface's normal")?;
                let turned = self.bind(format!("normalize(vec3<f32>({at}.normal.x, -{at}.normal.z, {at}.normal.y))"));
                vector(turned)
            }
            ("OBJECT_INFO", "Location") => {
                if self.stage == Stage::Fragment {
                    self.needs.pivot = true;
                }
                vector(if self.stage == Stage::Fragment { "in.pivot" } else { "pivot_b" }.to_owned())
            }
            ("CAMERA", "View Z Depth") => {
                self.here(name, "the depth of the surface")?;
                self.needs.view = true;
                number("eng::view_depth(in.world, in.view)".to_owned())
            }
            ("MAPPING", _) => vector(self.mapping(name, node)?),
            ("MATH", _) => {
                let (a, b, c) = (self.want(name, "Value", Ty::F)?, self.want(name, "Value_001", Ty::F)?, self.want(name, "Value_002", Ty::F)?);
                let operation = node.text("operation");
                let made = ops::math(operation, &a, &b, &c).ok_or_else(|| self.bad(name, format_args!("uses the operation {operation}, which is not supported")))?;
                number(self.bind(if node.flag("use_clamp") { format!("saturate({made})") } else { made }))
            }
            ("VECT_MATH", _) => {
                let (a, b, c) = (self.want(name, "Vector", Ty::V)?, self.want(name, "Vector_001", Ty::V)?, self.want(name, "Vector_002", Ty::V)?);
                let scale = self.want(name, "Scale", Ty::F)?;
                let operation = node.text("operation");
                let (made, is_number) = ops::vector(operation, &a, &b, &c, &scale).ok_or_else(|| self.bad(name, format_args!("uses the operation {operation}, which is not supported")))?;
                let bound = self.bind(made);
                if is_number { number(bound) } else { vector(bound) }
            }
            ("MIX", _) => self.mix(name, node)?,
            ("MIX_RGB", _) => {
                let factor = format!("saturate({})", self.want(name, "Fac", Ty::F)?);
                let (a, b) = (self.want(name, "Color1", Ty::V)?, self.want(name, "Color2", Ty::V)?);
                let kind = node.text("blend_type");
                let made = ops::blend(kind, &factor, &a, &b).ok_or_else(|| self.bad(name, format_args!("blends as {kind}, which is not supported")))?;
                color(self.bind(if node.flag("use_clamp") { format!("saturate({made})") } else { made }))
            }
            ("VALTORGB", "Color" | "Alpha") => self.ramp(name, node, out == "Alpha")?,
            ("SEPXYZ", "X" | "Y" | "Z") => number(format!("{}.{}", self.want(name, "Vector", Ty::V)?, out.to_lowercase())),
            ("COMBXYZ", _) => vector(format!("vec3<f32>({}, {}, {})", self.want(name, "X", Ty::F)?, self.want(name, "Y", Ty::F)?, self.want(name, "Z", Ty::F)?)),
            ("SEPARATE_COLOR", "Red" | "Green" | "Blue") if matches!(node.text("mode"), "RGB" | "") => {
                let part = &out.to_lowercase()[..1];
                number(format!("{}.{part}", self.want(name, "Color", Ty::V)?))
            }
            ("COMBINE_COLOR", _) if matches!(node.text("mode"), "RGB" | "") => color(format!("vec3<f32>({}, {}, {})", self.want(name, "Red", Ty::F)?, self.want(name, "Green", Ty::F)?, self.want(name, "Blue", Ty::F)?)),
            ("CLAMP", _) => {
                let (value, low, high) = (self.want(name, "Value", Ty::F)?, self.want(name, "Min", Ty::F)?, self.want(name, "Max", Ty::F)?);
                number(self.bind(format!("clamp({value}, {low}, {high})")))
            }
            ("MAP_RANGE", "Result") => number(self.range(name, node)?),
            ("TEX_IMAGE", "Color" | "Alpha") => {
                let sample = self.image(name, node)?;
                if out == "Alpha" { number(format!("{sample}.a")) } else { color(format!("{sample}.rgb")) }
            }
            ("GROUP", _) => self.block(name, node)?,
            (kind, _) => return Err(self.bad(name, unknown(kind, out))),
        })
    }

    fn mapping(&mut self, name: &str, node: &Node) -> Res<String> {
        let turn = node.inputs.get("Rotation").ok_or_else(|| self.bad(name, "has no Rotation input (update the add-on)"))?;
        if turn.from.is_some() || numbers(&turn.value).iter().any(|angle| angle.abs() > 1e-6) {
            return Err(self.bad(name, "rotates, which is not supported: leave Rotation at zero"));
        }
        let (at, place, scale) = (self.want(name, "Vector", Ty::V)?, self.want(name, "Location", Ty::V)?, self.want(name, "Scale", Ty::V)?);
        let made = match node.text("vector_type") {
            "POINT" | "" => format!("{at} * {scale} + {place}"),
            "TEXTURE" => format!("({at} - {place}) / {scale}"),
            "VECTOR" => format!("{at} * {scale}"),
            other => return Err(self.bad(name, format_args!("maps as {other}, which is not supported (use Point, Texture or Vector)"))),
        };
        Ok(self.bind(made))
    }

    fn mix(&mut self, name: &str, node: &Node) -> Res<Val> {
        if node.text("factor_mode") == "NON_UNIFORM" {
            return Err(self.bad(name, "mixes by a vector, which is not supported: set Factor to Uniform"));
        }
        let factor = self.want(name, "Factor_Float", Ty::F)?;
        let factor = if node.flag("clamp_factor") { format!("saturate({factor})") } else { factor };
        Ok(match node.text("data_type") {
            "RGBA" => {
                let (a, b) = (self.want(name, "A_Color", Ty::V)?, self.want(name, "B_Color", Ty::V)?);
                let kind = node.text("blend_type");
                let made = ops::blend(kind, &factor, &a, &b).ok_or_else(|| self.bad(name, format_args!("blends as {kind}, which is not supported")))?;
                Val { code: self.bind(if node.flag("clamp_result") { format!("saturate({made})") } else { made }), ty: Ty::V, color: true }
            }
            "VECTOR" => {
                let (a, b) = (self.want(name, "A_Vector", Ty::V)?, self.want(name, "B_Vector", Ty::V)?);
                Val { code: self.bind(format!("mix({a}, {b}, {factor})")), ty: Ty::V, color: false }
            }
            _ => {
                let (a, b) = (self.want(name, "A_Float", Ty::F)?, self.want(name, "B_Float", Ty::F)?);
                Val { code: self.bind(format!("mix({a}, {b}, {factor})")), ty: Ty::F, color: false }
            }
        })
    }

    /// A Color Ramp of two stops: the colour (or the alpha) between them.
    fn ramp(&mut self, name: &str, node: &Node, alpha: bool) -> Res<Val> {
        let stops: Vec<(f64, Vec<f64>)> = node.set.get("stops").and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(|stop| Some((stop.get(0)?.as_f64()?, numbers(stop.get(1)?)))).collect();
        let [(low, first), (high, second)] = stops.as_slice() else {
            return Err(self.bad(name, format_args!("has {} colour stops: two are supported", stops.len())));
        };
        let at = self.want(name, "Fac", Ty::F)?;
        let share = match node.text("interpolation") {
            "LINEAR" | "" => format!("saturate(({at} - {}) / {})", number(*low), number((high - low).max(1e-6))),
            "EASE" => format!("smoothstep({}, {}, {at})", number(*low), number(high.max(low + 1e-6))),
            "CONSTANT" => format!("step({}, {at})", number(*high)),
            other => return Err(self.bad(name, format_args!("interpolates as {other}: Linear, Ease and Constant are supported"))),
        };
        let share = self.bind(share);
        let part = |stop: &[f64], index: usize| stop.get(index).copied().unwrap_or(1.0);
        Ok(if alpha {
            Val { code: self.bind(format!("mix({}, {}, {share})", number(part(first, 3)), number(part(second, 3)))), ty: Ty::F, color: false }
        } else {
            Val { code: self.bind(format!("mix({}, {}, {share})", vector(first), vector(second))), ty: Ty::V, color: true }
        })
    }

    fn range(&mut self, name: &str, node: &Node) -> Res<String> {
        if !matches!(node.text("data_type"), "FLOAT" | "") {
            return Err(self.bad(name, "maps a vector, which is not supported: set it to Float"));
        }
        let value = self.want(name, "Value", Ty::F)?;
        let (from_low, from_high) = (self.want(name, "From Min", Ty::F)?, self.want(name, "From Max", Ty::F)?);
        let (to_low, to_high) = (self.want(name, "To Min", Ty::F)?, self.want(name, "To Max", Ty::F)?);
        let share = match node.text("interpolation_type") {
            "LINEAR" | "" => format!("select(0.0, ({value} - {from_low}) / ({from_high} - {from_low}), {from_high} != {from_low})"),
            "SMOOTHSTEP" => format!("smoothstep({from_low}, {from_high}, {value})"),
            other => return Err(self.bad(name, format_args!("interpolates as {other}: Linear and Smooth Step are supported"))),
        };
        // Smooth Step is clamped by what it is.
        let share = if node.flag("clamp") && node.text("interpolation_type") != "SMOOTHSTEP" { format!("saturate({share})") } else { share };
        let share = self.bind(share);
        Ok(self.bind(format!("mix({to_low}, {to_high}, {share})")))
    }

    /// The texture read at the node's coordinates (the mesh's UV when nothing is plugged in);
    /// the name of the four numbers read.
    fn image(&mut self, name: &str, node: &Node) -> Res<String> {
        if let Some(read) = self.noted(name, "#read") {
            return Ok(read);
        }
        self.here(name, "a texture")?;
        let file = node.text("image");
        if file.is_empty() {
            return Err(self.bad(name, "has no image file (pick one; an image kept inside the .blend must be saved to a file)"));
        }
        let slot = match self.images.iter().position(|known| known == file) {
            Some(slot) => slot,
            None if self.images.len() == 4 => return Err(self.bad(name, "is the fifth image of the material: four are supported")),
            None => {
                self.images.push(file.to_owned());
                self.images.len() - 1
            }
        };
        let plugged = node.inputs.get("Vector").is_some_and(|input| input.from.is_some());
        let at = if plugged {
            let at = self.want(name, "Vector", Ty::V)?;
            format!("vec2<f32>({at}.x, 1.0 - {at}.y)")
        } else {
            "in.uv".to_owned()
        };
        let read = self.bind(format!("textureSample(eng::texture{slot}, eng::sampler{slot}, {at})"));
        self.note(name, "#read", read.clone());
        Ok(read)
    }

    /// One of the engine's blocks: a node group of a known name.
    fn block(&mut self, name: &str, node: &Node) -> Res<Val> {
        Ok(match node.text("group") {
            BLOCK_TIME => Val { code: "eng::time()".to_owned(), ty: Ty::F, color: false },
            BLOCK_SCENE_HEIGHT => {
                self.here(name, "the scene behind the surface")?;
                let floor = self.want(name, "Floor", Ty::F)?;
                (self.needs.camera_y, self.needs.view) = (true, true);
                let height = self.fresh();
                // With the scene's depth: the height of what lies behind the surface. Without
                // it (no depth pass): the floor the node is given.
                for line in [
                    "#ifdef ENG_SCENE_DEPTH".to_owned(),
                    format!("    let {height} = in.camera_y + (in.world.y - in.camera_y) * eng::scene_depth(in.clip, in.view) / max(0.0001, eng::view_depth(in.world, in.view));"),
                    "#else".to_owned(),
                    format!("    let {height} = {floor};"),
                    "#endif".to_owned(),
                ] {
                    self.line(line);
                }
                Val { code: height, ty: Ty::F, color: false }
            }
            BLOCK_BILLBOARD => return Err(self.bad(name, "turns a surface to the camera: it goes last, right before the Material Output")),
            other => return Err(self.bad(name, format_args!("is the node group {other:?}: groups are not supported, ungroup it (Ctrl+Alt+G)"))),
        })
    }
}

/// Why a node (or one of its outputs) cannot be drawn, for the person who made the material.
fn unknown(kind: &str, out: &str) -> String {
    match kind {
        "TEX_NOISE" | "TEX_VORONOI" | "TEX_WAVE" | "TEX_MUSGRAVE" | "TEX_MAGIC" | "TEX_GRADIENT" | "TEX_CHECKER" | "TEX_BRICK" | "TEX_WHITE_NOISE" | "TEX_GABOR" => {
            "is a procedural texture, which the headset cannot afford: bake it to an image and use an Image Texture".to_owned()
        }
        "TEX_COORD" | "NEW_GEOMETRY" | "OBJECT_INFO" | "CAMERA" | "SEPARATE_COLOR" | "COMBINE_COLOR" | "MAP_RANGE" | "VALTORGB" | "TEX_IMAGE" | "SEPXYZ" => format!("has nothing supported at its output {out:?}"),
        "EMISSION" | "BSDF_DIFFUSE" | "BSDF_TRANSPARENT" | "ADD_SHADER" | "MIX_SHADER" => "is a surface plugged into a number or a colour".to_owned(),
        other => format!("is of a kind ({other}) that cannot be made into the game's shader; see editor/blender/README.md for the nodes that can"),
    }
}

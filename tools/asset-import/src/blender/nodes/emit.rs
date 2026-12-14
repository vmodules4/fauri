//! The values of a node graph as statements of the shader: each node's output becomes a `let`
//! (once, however many sockets read it), a number typed into a socket a literal, a Value or
//! RGB node a parameter of the material, an Image Texture a texture slot.
//!
//! What does not change over a surface - numbers, parameters, time, the object's place and
//! what is computed of them alone - is computed by the vertices and carried to the fragments
//! (`carry`): once a vertex instead of once a pixel, as a shader written by hand would.
//!
//! Blender's axes are Z up and its UV starts at the bottom; the engine's are Y up with the UV
//! from the top. The graph computes in Blender's terms: positions, normals and UVs are turned
//! where they enter it, and the UV is turned back where an image is read.

use std::collections::HashMap;

use super::graph::{Graph, Node, number, numbers, vector};

pub type Res<T> = Result<T, String>;

/// A number or a vector of three (a colour is one).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    F,
    V,
}

/// A value of the shader: a name, a literal or a call - something a `.x` or an operator can
/// follow. `color`: a colour becomes a number by its brightness, a vector by its mean.
#[derive(Clone)]
pub struct Val {
    pub code: String,
    pub ty: Ty,
    pub color: bool,
}

/// Where the statements go: only the fragment stage sees textures and the surface's place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Fragment,
    Vertex,
}

/// What the fragment stage needs from the vertex stage beyond the usual.
#[derive(Default)]
pub struct Needs {
    pub pivot: bool,
    pub camera_y: bool,
    pub view: bool,
}

/// A parameter of the material: its name in the shader and its value (one number, or four).
pub struct Param {
    pub name: String,
    pub values: Vec<f64>,
}

/// The statements of one stage and the outputs they already hold.
#[derive(Default)]
struct Written {
    lines: Vec<String>,
    done: HashMap<(String, String), Val>,
}

pub struct Gen<'a> {
    pub graph: &'a Graph,
    pub stage: Stage,
    fragment: Written,
    vertex: Written,
    count: usize,
    /// Whether a node's outputs are the same all over a surface.
    steady: HashMap<String, bool>,
    /// What the vertices compute for the fragments: `in.h1`, `in.h2`... by type and value.
    pub carried: Vec<(Ty, String)>,
    pub params: Vec<Param>,
    /// Node -> its parameter.
    named: HashMap<String, String>,
    /// The image files, by texture slot.
    pub images: Vec<String>,
    pub needs: Needs,
}

/// What a person calls the node: its label, else its name.
pub fn title<'n>(name: &'n str, node: &'n Node) -> &'n str {
    if node.label.is_empty() { name } else { &node.label }
}

impl<'a> Gen<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        Self { graph, stage: Stage::Fragment, fragment: Written::default(), vertex: Written::default(), count: 0, steady: HashMap::new(), carried: Vec::new(), params: Vec::new(), named: HashMap::new(), images: Vec::new(), needs: Needs::default() }
    }

    pub fn node(&self, name: &str) -> Res<&'a Node> {
        self.graph.nodes.get(name).ok_or_else(|| format!("node {name:?} is linked but was not exported"))
    }

    pub fn bad(&self, name: &str, why: impl std::fmt::Display) -> String {
        let shown = self.graph.nodes.get(name).map_or(name, |node| title(name, node));
        format!("node {shown:?} {why}")
    }

    fn written(&mut self) -> &mut Written {
        match self.stage {
            Stage::Fragment => &mut self.fragment,
            Stage::Vertex => &mut self.vertex,
        }
    }

    /// The statements of a stage, in order.
    pub fn lines(&self, stage: Stage) -> &[String] {
        match stage {
            Stage::Fragment => &self.fragment.lines,
            Stage::Vertex => &self.vertex.lines,
        }
    }

    /// A statement as it is (a preprocessor line, a `let` of a given name).
    pub fn line(&mut self, text: String) {
        self.written().lines.push(text);
    }

    /// A fresh name for a `let`.
    pub fn fresh(&mut self) -> String {
        self.count += 1;
        format!("{}{}", if self.stage == Stage::Fragment { "n" } else { "v" }, self.count)
    }

    /// `make` writes for the vertices; then the stage is what it was.
    pub fn in_vertex<T>(&mut self, make: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let before = std::mem::replace(&mut self.stage, Stage::Vertex);
        let made = make(self);
        self.stage = before;
        made
    }

    /// Whether node `name` gives the same all over a surface: a parameter, time, the object's
    /// place, or an operation on such alone.
    fn is_steady(&mut self, name: &str) -> bool {
        if let Some(known) = self.steady.get(name) {
            return *known;
        }
        let graph = self.graph;
        let steady = graph.nodes.get(name).is_some_and(|node| match node.kind.as_str() {
            "VALUE" | "RGB" | "OBJECT_INFO" => true,
            "GROUP" => node.text("group") == eng_contract::BLOCK_TIME,
            kind if COMPUTED.contains(&kind) => node.inputs.values().all(|input| input.from.as_ref().is_none_or(|(from, _)| self.is_steady(from))),
            _ => false,
        });
        self.steady.insert(name.to_owned(), steady);
        steady
    }

    /// The output computed by the vertices and carried to the fragments.
    fn carry(&mut self, name: &str, out: &str) -> Res<Val> {
        let key = (name.to_owned(), out.to_owned());
        if let Some(val) = self.fragment.done.get(&key) {
            return Ok(val.clone());
        }
        let val = self.in_vertex(|make| make.output(name, out))?;
        self.carried.push((val.ty, val.code.clone()));
        let carried = Val { code: format!("in.h{}", self.carried.len()), ..val };
        self.fragment.done.insert(key, carried.clone());
        Ok(carried)
    }

    /// `expr` as a `let`; its name.
    pub fn bind(&mut self, expr: String) -> String {
        let name = self.fresh();
        self.line(format!("    let {name} = {expr};"));
        name
    }

    pub(super) fn here(&self, name: &str, what: &str) -> Res<&'static str> {
        match self.stage {
            Stage::Fragment => Ok("in"),
            Stage::Vertex => Err(self.bad(name, format_args!("gives {what}, which the vertices of a billboard do not have (use numbers, time and the object's location there)"))),
        }
    }

    /// The input `id` of node `name` as a value of type `ty`.
    pub fn want(&mut self, name: &str, id: &str, ty: Ty) -> Res<String> {
        let input = self.node(name)?.inputs.get(id).ok_or_else(|| self.bad(name, format_args!("has no input {id:?} (update the add-on)")))?;
        let val = match &input.from {
            // An operation that gives the same all over the surface: the vertices' work.
            Some((from, out)) if self.stage == Stage::Fragment && self.is_steady(from) && self.node(from).is_ok_and(|node| COMPUTED.contains(&node.kind.as_str())) => self.carry(from, out)?,
            Some((from, out)) => self.output(from, out)?,
            None => {
                let values = numbers(&input.value);
                match (ty, values.len()) {
                    (Ty::F, _) => return Ok(number(values.first().copied().unwrap_or(0.0))),
                    (Ty::V, 1) => return Ok(format!("vec3<f32>({})", number(values[0]))),
                    (Ty::V, _) => return Ok(vector(&values)),
                }
            }
        };
        Ok(match (val.ty, ty) {
            (Ty::F, Ty::V) => format!("vec3<f32>({})", val.code),
            (Ty::V, Ty::F) if val.color => format!("dot({}, vec3<f32>(0.2126, 0.7152, 0.0722))", val.code),
            (Ty::V, Ty::F) => format!("dot({}, vec3<f32>(1.0 / 3.0))", val.code),
            _ => val.code,
        })
    }

    /// The parameter a Value or RGB node is: named by its label (else its name), `count`
    /// numbers.
    pub(super) fn param(&mut self, name: &str, node: &Node, count: usize) -> Res<String> {
        if let Some(known) = self.named.get(name) {
            return Ok(known.clone());
        }
        let mut values = numbers(node.set.get("value").unwrap_or(&serde_json::Value::Null));
        values.resize(count, if count == 4 { 1.0 } else { 0.0 });
        let mut word: String = title(name, node).to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        while word.contains("__") {
            word = word.replace("__", "_");
        }
        let word = word.trim_matches('_');
        // A name of the shader's own could not be a member.
        let base = if word.is_empty() || !word.starts_with(|c: char| c.is_ascii_lowercase()) || RESERVED.contains(&word) { format!("p_{word}") } else { word.to_owned() };
        let taken = |candidate: &str| self.params.iter().any(|param| param.name == candidate);
        let unique = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}_{n}") }).find(|candidate| !taken(candidate)).expect("an endless range");
        self.params.push(Param { name: unique.clone(), values });
        self.named.insert(name.to_owned(), unique.clone());
        Ok(unique)
    }

    /// The output `out` of node `name`.
    pub fn output(&mut self, name: &str, out: &str) -> Res<Val> {
        let key = (name.to_owned(), out.to_owned());
        if let Some(val) = self.written().done.get(&key) {
            return Ok(val.clone());
        }
        let node = self.node(name)?;
        let val = if node.muted { self.passed(node, out)? } else { self.value(name, node, out)? };
        self.written().done.insert(key, val.clone());
        Ok(val)
    }

    /// A muted node's output `out`, as Blender has it: the input passed through to it, or
    /// nothing.
    fn passed(&mut self, node: &'a Node, out: &str) -> Res<Val> {
        let Some(input) = node.through.get(out).and_then(|id| node.inputs.get(id)) else {
            return Ok(Val { code: "0.0".to_owned(), ty: Ty::F, color: false });
        };
        if let Some((from, from_out)) = &input.from {
            return self.output(from, from_out);
        }
        let values = numbers(&input.value);
        Ok(match values.len() {
            0 | 1 => Val { code: number(values.first().copied().unwrap_or(0.0)), ty: Ty::F, color: false },
            _ => Val { code: vector(&values), ty: Ty::V, color: values.len() == 4 },
        })
    }

    /// What was noted for node `name` under `mark` (not one of its outputs), and noting it.
    pub(super) fn noted(&mut self, name: &str, mark: &str) -> Option<String> {
        self.written().done.get(&(name.to_owned(), mark.to_owned())).map(|val| val.code.clone())
    }

    pub(super) fn note(&mut self, name: &str, mark: &str, code: String) {
        self.written().done.insert((name.to_owned(), mark.to_owned()), Val { code, ty: Ty::V, color: true });
    }
}

/// The kinds of node that compute from their inputs alone.
const COMPUTED: [&str; 12] = ["MATH", "VECT_MATH", "MIX", "MIX_RGB", "VALTORGB", "SEPXYZ", "COMBXYZ", "SEPARATE_COLOR", "COMBINE_COLOR", "CLAMP", "MAP_RANGE", "MAPPING"];

/// Words a parameter cannot be called.
const RESERVED: [&str; 24] = [
    "alias", "break", "case", "const", "continue", "default", "discard", "else", "enable", "false", "fn", "for", "if", "let", "loop", "override", "return", "struct", "switch", "true", "var", "while", "in", "out",
];

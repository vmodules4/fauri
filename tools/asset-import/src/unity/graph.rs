//! The object graph of a scene or prefab file: game objects, their transforms (the hierarchy)
//! and components, after prefab instances are expanded (`prefab.rs`).

use std::collections::HashMap;

use super::value::local_ref;
use super::yaml::{Document, Value};

/// Unity class ids of the documents the importer reads.
pub mod class {
    pub const GAME_OBJECT: i64 = 1;
    pub const TRANSFORM: i64 = 4;
    pub const MESH_RENDERER: i64 = 23;
    pub const MESH_FILTER: i64 = 33;
    pub const BOX_COLLIDER: i64 = 65;
    pub const MESH_COLLIDER: i64 = 64;
    pub const SPHERE_COLLIDER: i64 = 135;
    pub const CAPSULE_COLLIDER: i64 = 136;
    pub const CAMERA: i64 = 20;
    pub const LIGHT: i64 = 108;
    pub const ANIMATION: i64 = 111;
    pub const ANIMATOR: i64 = 95;
    pub const MONO_BEHAVIOUR: i64 = 114;
    pub const RENDER_SETTINGS: i64 = 104;
    pub const SKINNED_MESH_RENDERER: i64 = 137;
    pub const RECT_TRANSFORM: i64 = 224;
    pub const PREFAB_INSTANCE: i64 = 1001;
    pub const SCENE_ROOTS: i64 = 1660057539;
}

pub struct UnityFile {
    pub docs: Vec<Document>,
    by_id: HashMap<i64, usize>,
}

/// A game object and its children, in the file's order.
#[derive(Debug, Clone)]
pub struct Node {
    pub game_object: i64,
    pub transform: i64,
    pub children: Vec<Node>,
}

impl UnityFile {
    pub fn new(docs: Vec<Document>) -> Self {
        let by_id = docs.iter().enumerate().map(|(index, doc)| (doc.file_id, index)).collect();
        Self { docs, by_id }
    }

    pub fn get(&self, id: i64) -> Option<&Document> {
        self.by_id.get(&id).map(|&index| &self.docs[index])
    }

    pub fn first_of(&self, class_id: i64) -> Option<&Document> {
        self.docs.iter().find(|doc| doc.class_id == class_id)
    }

    /// The components of a game object, in its `m_Component` order (transform included).
    pub fn components(&self, game_object: i64) -> Vec<&Document> {
        let Some(doc) = self.get(game_object) else { return Vec::new() };
        doc.body
            .get("m_Component")
            .map(Value::seq)
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| self.get(local_ref(entry, "component")))
            .collect()
    }

    /// The hierarchy: the scene's roots (in `SceneRoots` order when the file has it).
    pub fn roots(&self) -> Result<Vec<Node>, String> {
        let is_transform = |doc: &&Document| matches!(doc.class_id, class::TRANSFORM | class::RECT_TRANSFORM);
        let mut roots: Vec<i64> = self
            .docs
            .iter()
            .filter(is_transform)
            .filter(|doc| local_ref(&doc.body, "m_Father") == 0)
            .map(|doc| doc.file_id)
            .collect();
        if let Some(order) = self.first_of(class::SCENE_ROOTS) {
            let listed: Vec<i64> = order.body.get("m_Roots").map(Value::seq).unwrap_or_default().iter().filter_map(|r| r.get("fileID")?.i64()).collect();
            roots.sort_by_key(|id| listed.iter().position(|listed| listed == id).unwrap_or(usize::MAX));
        }
        roots.into_iter().map(|transform| self.node(transform, 0)).collect()
    }

    /// The name of a transform's game object.
    pub fn transform_name(&self, transform: i64) -> Option<&str> {
        let object = self.get(local_ref(&self.get(transform)?.body, "m_GameObject"))?;
        object.body.get("m_Name").and_then(Value::str)
    }

    /// The path of object names from transform `from` to transform `to`: `..` for each step up
    /// to their common ancestor, then the names down (`../Rig/root/body`; empty: the same).
    pub fn relative_path(&self, from: i64, to: i64) -> Option<String> {
        let chain = |mut transform: i64| {
            let mut out = Vec::new();
            while transform != 0 && out.len() <= 64 {
                out.push(transform);
                transform = local_ref(&self.get(transform)?.body, "m_Father");
            }
            Some(out)
        };
        let (up, down) = (chain(from)?, chain(to)?);
        let common = up.iter().position(|t| down.contains(t))?;
        let below = down.iter().position(|t| *t == up[common])?;
        let mut parts: Vec<String> = vec!["..".to_owned(); common];
        for transform in down[..below].iter().rev() {
            parts.push(self.transform_name(*transform)?.to_owned());
        }
        Some(parts.join("/"))
    }

    fn node(&self, transform: i64, depth: usize) -> Result<Node, String> {
        if depth > 64 {
            return Err(format!("hierarchy deeper than 64 at transform {transform}"));
        }
        let doc = self.get(transform).ok_or_else(|| format!("missing transform {transform}"))?;
        let game_object = local_ref(&doc.body, "m_GameObject");
        if self.get(game_object).is_none() {
            return Err(format!("transform {transform} names missing game object {game_object}"));
        }
        let children = doc
            .body
            .get("m_Children")
            .map(Value::seq)
            .unwrap_or_default()
            .iter()
            .filter_map(|child| child.get("fileID")?.i64())
            .map(|child| self.node(child, depth + 1))
            .collect::<Result<_, _>>()?;
        Ok(Node { game_object, transform, children })
    }
}

impl Node {
    /// This node and every node below it.
    pub fn walk(&self) -> Vec<&Node> {
        let mut out = vec![self];
        let mut index = 0;
        while index < out.len() {
            let node = out[index];
            out.extend(node.children.iter());
            index += 1;
        }
        out
    }
}

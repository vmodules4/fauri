//! Prefab instances (`PrefabInstance`, class 1001) expanded in place: the source prefab's
//! documents are copied in under the ids Unity gives them in the instancing file
//! (`(instance id ^ source id) & i64::MAX`, the ids of the file's stripped stand-ins), its
//! modifications are applied, removed objects dropped, and objects the file adds to the
//! instance are attached.

use std::collections::{HashMap, HashSet};

use super::graph::class;
use super::project::Project;
use super::value::{ObjectRef, local_ref};
use super::yaml::{Document, Value};

pub fn expand(project: &Project, docs: Vec<Document>, depth: usize) -> Result<Vec<Document>, String> {
    if !docs.iter().any(|doc| doc.class_id == class::PREFAB_INSTANCE) {
        return Ok(docs);
    }
    if depth > 8 {
        return Err("prefab instances nested deeper than 8".into());
    }
    let mut out: Vec<Document> = docs.iter().filter(|doc| !doc.stripped && doc.class_id != class::PREFAB_INSTANCE).cloned().collect();
    let stripped: HashSet<i64> = docs.iter().filter(|doc| doc.stripped).map(|doc| doc.file_id).collect();
    let mut cloned_ids = HashSet::new();
    for instance in docs.iter().filter(|doc| doc.class_id == class::PREFAB_INSTANCE) {
        let clones = instantiate(project, instance, depth)?;
        cloned_ids.extend(clones.iter().map(|doc| doc.file_id));
        out.extend(clones);
    }
    if let Some(missing) = stripped.iter().find(|id| !cloned_ids.contains(id)) {
        return Err(format!("stripped object {missing} matches no object of its prefab"));
    }
    attach_additions(&mut out);
    Ok(out)
}

fn clone_id(instance: i64, source: i64) -> i64 {
    (instance ^ source) & i64::MAX
}

fn instantiate(project: &Project, instance: &Document, depth: usize) -> Result<Vec<Document>, String> {
    let id = instance.file_id;
    let body = &instance.body;
    let source = body.get("m_SourcePrefab").and_then(Value::object_ref).and_then(|r| r.guid).ok_or("PrefabInstance without m_SourcePrefab")?;
    let path = project.path(&source).ok_or_else(|| format!("prefab {source} not in the project"))?.to_owned();
    let source_docs = expand(project, project.documents(&path)?, depth + 1)?;
    let modification = body.get("m_Modification").cloned().unwrap_or(Value::Null);
    let removed: HashSet<i64> = ["m_RemovedComponents", "m_RemovedGameObjects"]
        .iter()
        .flat_map(|key| modification.get(key).map(Value::seq).unwrap_or_default().iter())
        .filter_map(|r| r.get("fileID")?.i64())
        .collect();
    let mut clones: Vec<Document> = Vec::new();
    let mut by_source: HashMap<i64, usize> = HashMap::new();
    for doc in source_docs.iter().filter(|doc| !removed.contains(&doc.file_id)) {
        let mut copy = doc.clone();
        copy.file_id = clone_id(id, doc.file_id);
        remap(&mut copy.body, id);
        by_source.insert(doc.file_id, clones.len());
        clones.push(copy);
    }
    for change in modification.get("m_Modifications").map(Value::seq).unwrap_or_default() {
        let target = change.get("target").and_then(Value::object_ref).ok_or("modification without target")?;
        let Some(&index) = by_source.get(&target.file_id) else { continue };
        let property = change.get("propertyPath").and_then(Value::str).unwrap_or_default();
        let reference = change.get("objectReference").and_then(Value::object_ref).filter(|r| !r.is_null());
        let value = match reference {
            Some(r) => reference_value(&r),
            None => change.get("value").cloned().unwrap_or(Value::Null),
        };
        set_path(&mut clones[index].body, property, value).map_err(|error| format!("{path}: {property}: {error}"))?;
    }
    // Drop references to removed objects, and hang the instance root under its parent.
    let parent = modification.get("m_TransformParent").and_then(Value::object_ref).map(|r| r.file_id).unwrap_or(0);
    let gone: HashSet<i64> = removed.iter().map(|&r| clone_id(id, r)).collect();
    for doc in &mut clones {
        prune(&mut doc.body, &gone);
        if matches!(doc.class_id, class::TRANSFORM | class::RECT_TRANSFORM) && local_ref(&doc.body, "m_Father") == 0 {
            set_path(&mut doc.body, "m_Father", reference_value(&ObjectRef { file_id: parent, guid: None }))?;
        }
    }
    Ok(clones)
}

fn reference_value(r: &ObjectRef) -> Value {
    let mut entries = vec![("fileID".to_owned(), Value::Scalar(r.file_id.to_string()))];
    if let Some(guid) = &r.guid {
        entries.push(("guid".into(), Value::Scalar(guid.clone())));
    }
    Value::Map(entries)
}

/// Local references (no GUID) inside a copied document point at the other copies.
fn remap(value: &mut Value, instance: i64) {
    match value {
        Value::Map(entries) => {
            let local = entries.iter().any(|(k, _)| k == "fileID") && !entries.iter().any(|(k, _)| k == "guid");
            for (key, item) in entries.iter_mut() {
                match item {
                    Value::Scalar(text) if local && key == "fileID" => {
                        if let Ok(id) = text.parse::<i64>().map(|id| if id == 0 { 0 } else { clone_id(instance, id) }) {
                            *text = id.to_string();
                        }
                    }
                    _ => remap(item, instance),
                }
            }
        }
        Value::Seq(items) => items.iter_mut().for_each(|item| remap(item, instance)),
        _ => {}
    }
}

/// Removes list entries that reference a removed object (`m_Component`, `m_Children`).
fn prune(value: &mut Value, gone: &HashSet<i64>) {
    match value {
        Value::Seq(items) => {
            items.retain(|item| !gone.contains(&local_ref(item, "component")) && !item.get("fileID").and_then(Value::i64).is_some_and(|id| gone.contains(&id)));
            items.iter_mut().for_each(|item| prune(item, gone));
        }
        Value::Map(entries) => entries.iter_mut().for_each(|(_, item)| prune(item, gone)),
        _ => {}
    }
}

/// Sets `m_LocalPosition.x`, `m_Materials.Array.data[1]`, `m_Children.Array.size`...
pub fn set_path(value: &mut Value, path: &str, new: Value) -> Result<(), String> {
    let mut segments = path.split('.').peekable();
    let mut current = value;
    while let Some(segment) = segments.next() {
        if segment == "Array" {
            let element = segments.next().ok_or("`Array` without an element")?;
            if !matches!(current, Value::Seq(_)) {
                *current = Value::Seq(Vec::new());
            }
            let Value::Seq(items) = current else { unreachable!() };
            if element == "size" {
                let size: usize = new.str().and_then(|s| s.parse().ok()).ok_or("bad array size")?;
                items.resize(size, Value::Null);
                return Ok(());
            }
            let index: usize = element.strip_prefix("data[").and_then(|rest| rest.strip_suffix(']')).and_then(|i| i.parse().ok()).ok_or("bad array element")?;
            if items.len() <= index {
                items.resize(index + 1, Value::Null);
            }
            current = &mut items[index];
            continue;
        }
        if !matches!(current, Value::Map(_)) {
            *current = Value::Map(Vec::new());
        }
        let Value::Map(entries) = current else { unreachable!() };
        let position = match entries.iter().position(|(key, _)| key == segment) {
            Some(position) => position,
            None => {
                entries.push((segment.to_owned(), Value::Null));
                entries.len() - 1
            }
        };
        current = &mut entries[position].1;
    }
    *current = new;
    Ok(())
}

/// Components and child objects the instancing file adds to instance objects.
fn attach_additions(docs: &mut [Document]) {
    let mut add_components: Vec<(i64, i64)> = Vec::new();
    let mut add_children: Vec<(i64, i64)> = Vec::new();
    let listed = |docs: &[Document], owner: i64, key: &str, field: &str, id: i64| {
        docs.iter().find(|doc| doc.file_id == owner).is_some_and(|doc| doc.body.get(key).map(Value::seq).unwrap_or_default().iter().any(|item| local_ref(item, field) == id || item.get("fileID").and_then(Value::i64) == Some(id)))
    };
    for doc in docs.iter() {
        let owner = local_ref(&doc.body, "m_GameObject");
        if owner != 0 && doc.class_id != class::GAME_OBJECT && !listed(docs, owner, "m_Component", "component", doc.file_id) {
            add_components.push((owner, doc.file_id));
        }
        let father = local_ref(&doc.body, "m_Father");
        if father != 0 && !listed(docs, father, "m_Children", "fileID", doc.file_id) {
            add_children.push((father, doc.file_id));
        }
    }
    for (owner, id, key, field) in add_components.into_iter().map(|(o, i)| (o, i, "m_Component", Some("component"))).chain(add_children.into_iter().map(|(o, i)| (o, i, "m_Children", None))) {
        let Some(doc) = docs.iter_mut().find(|doc| doc.file_id == owner) else { continue };
        let reference = reference_value(&ObjectRef { file_id: id, guid: None });
        let item = match field {
            Some(field) => Value::Map(vec![(field.to_owned(), reference)]),
            None => reference,
        };
        let mut items = doc.body.get(key).map(|list| list.seq().to_vec()).unwrap_or_default();
        items.push(item);
        let _ = set_path(&mut doc.body, key, Value::Seq(items));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_paths_set_nested_values() {
        let mut body = Value::Map(vec![("m_LocalPosition".into(), Value::Map(vec![("x".into(), Value::Scalar("1".into()))]))]);
        set_path(&mut body, "m_LocalPosition.x", Value::Scalar("5".into())).unwrap();
        set_path(&mut body, "m_Materials.Array.data[1]", Value::Scalar("m".into())).unwrap();
        assert_eq!(body.path("m_LocalPosition.x").and_then(Value::f32), Some(5.0));
        assert_eq!(body.get("m_Materials").unwrap().seq().len(), 2);
        assert_eq!(body.get("m_Materials").unwrap().seq()[1].str(), Some("m"));
    }

    #[test]
    fn clone_ids_match_unity_stripped_ids() {
        assert_eq!(clone_id(1234, 5678), (1234 ^ 5678) & i64::MAX);
        let mut body = Value::Map(vec![("m_Father".into(), Value::Map(vec![("fileID".into(), Value::Scalar("7".into()))]))]);
        remap(&mut body, 100);
        assert_eq!(local_ref(&body, "m_Father"), clone_id(100, 7));
    }
}

//! Unity's flavour of YAML: a file of documents, each `--- !u!<class id> &<file id>` followed by
//! one `TypeName:` mapping. Only what Unity writes is understood: block mappings and sequences
//! (a sequence may sit at its key's indentation), flow mappings / sequences (`{x: 1, y: 2}`,
//! `[]`), plain, single- and double-quoted scalars, and scalars continued on deeper lines.

use std::fmt;

use super::yaml_flow::{flow, quoted};

/// A parsed value. Mappings keep their key order.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Scalar(String),
    Seq(Vec<Value>),
    Map(Vec<(String, Value)>),
}

/// One `--- !u!<class> &<id>` document.
#[derive(Debug, Clone)]
pub struct Document {
    pub class_id: i64,
    pub file_id: i64,
    /// A stripped object stands for an object of a prefab instance.
    pub stripped: bool,
    /// `GameObject`, `Transform`, `MonoBehaviour`...
    pub type_name: String,
    pub body: Value,
}

#[derive(Debug)]
pub struct YamlError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

struct Line {
    number: usize,
    indent: usize,
    text: String,
}

/// Parses every document of a Unity YAML file.
pub fn parse_documents(text: &str) -> Result<Vec<Document>, YamlError> {
    let mut documents = Vec::new();
    let mut header: Option<(usize, String)> = None;
    let mut lines: Vec<Line> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        if raw.starts_with("---") {
            if let Some((at, head)) = header.take() {
                documents.push(document(at, &head, std::mem::take(&mut lines))?);
            }
            header = Some((number, raw.to_owned()));
            lines.clear();
            continue;
        }
        if raw.starts_with('%') || raw.trim().is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        lines.push(Line { number, indent, text: raw[indent..].trim_end().to_owned() });
    }
    if let Some((at, head)) = header {
        documents.push(document(at, &head, lines)?);
    }
    Ok(documents)
}

/// Parses a plain YAML mapping (a `.meta` file, say).
pub fn parse_value(text: &str) -> Result<Value, YamlError> {
    let mut lines = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        if raw.starts_with('%') || raw.starts_with("---") || raw.trim().is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        lines.push(Line { number: index + 1, indent, text: raw[indent..].trim_end().to_owned() });
    }
    let mut at = 0;
    if lines.is_empty() {
        return Ok(Value::Map(Vec::new()));
    }
    block(&mut lines, &mut at, 0)
}

fn document(line: usize, head: &str, mut lines: Vec<Line>) -> Result<Document, YamlError> {
    let error = |message: &str| YamlError { line, message: message.to_owned() };
    let mut parts = head.split_whitespace().skip(1);
    let class_id = parts
        .next()
        .and_then(|tag| tag.strip_prefix("!u!"))
        .and_then(|id| id.parse().ok())
        .ok_or_else(|| error("no !u!<class> tag"))?;
    let file_id = parts
        .next()
        .and_then(|anchor| anchor.strip_prefix('&'))
        .and_then(|id| id.parse().ok())
        .ok_or_else(|| error("no &<file id> anchor"))?;
    let stripped = parts.any(|part| part == "stripped");
    let mut at = 0;
    let body = if lines.is_empty() { Value::Null } else { block(&mut lines, &mut at, 0)? };
    let (type_name, body) = match body {
        Value::Map(mut entries) if entries.len() == 1 => entries.pop().unwrap(),
        _ => return Err(error("a document is one `TypeName:` mapping")),
    };
    Ok(Document { class_id, file_id, stripped, type_name, body })
}

/// The block starting at `lines[*at]`, which is indented by `indent`.
fn block(lines: &mut [Line], at: &mut usize, indent: usize) -> Result<Value, YamlError> {
    if lines[*at].text == "-" || lines[*at].text.starts_with("- ") {
        sequence(lines, at, indent)
    } else {
        mapping(lines, at, indent)
    }
}

fn mapping(lines: &mut [Line], at: &mut usize, indent: usize) -> Result<Value, YamlError> {
    let mut entries = Vec::new();
    while *at < lines.len() && lines[*at].indent == indent && !is_item(&lines[*at].text) {
        let number = lines[*at].number;
        let (key, rest) = split_key(&lines[*at].text).ok_or(YamlError { line: number, message: format!("expected `key:`, got {:?}", lines[*at].text) })?;
        *at += 1;
        let value = if rest.is_empty() {
            match lines.get(*at) {
                Some(next) if next.indent > indent => block(lines, at, next.indent)?,
                // Unity writes a key's sequence at the key's own indentation.
                Some(next) if next.indent == indent && is_item(&next.text) => sequence(lines, at, indent)?,
                _ => Value::Null,
            }
        } else {
            inline(lines, at, indent, &rest, number)?
        };
        entries.push((key, value));
    }
    if *at < lines.len() && lines[*at].indent > indent {
        return Err(YamlError { line: lines[*at].number, message: "unexpected indentation".into() });
    }
    Ok(Value::Map(entries))
}

fn sequence(lines: &mut [Line], at: &mut usize, indent: usize) -> Result<Value, YamlError> {
    let mut items = Vec::new();
    while *at < lines.len() && lines[*at].indent == indent && is_item(&lines[*at].text) {
        let number = lines[*at].number;
        let rest = lines[*at].text[1..].trim_start().to_owned();
        if rest.is_empty() {
            *at += 1;
            match lines.get(*at) {
                Some(next) if next.indent > indent => items.push(block(lines, at, next.indent)?),
                _ => items.push(Value::Null),
            }
        } else if !rest.starts_with(['{', '[', '\'', '"']) && split_key(&rest).is_some() {
            // `- key: value` opens a mapping whose keys sit two columns in.
            lines[*at].indent = indent + 2;
            lines[*at].text = rest;
            items.push(mapping(lines, at, indent + 2)?);
        } else {
            *at += 1;
            items.push(inline(lines, at, indent, &rest, number)?);
        }
    }
    Ok(Value::Seq(items))
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

/// `key: rest` -> (key, rest); `key:` -> (key, "").
fn split_key(text: &str) -> Option<(String, String)> {
    if text.starts_with(['\'', '"']) {
        let (key, end) = quoted(text, 0).ok()?;
        let rest = text[end..].strip_prefix(':')?;
        return Some((key, rest.trim().to_owned()));
    }
    if let Some(key) = text.strip_suffix(':') {
        if !key.contains(": ") {
            return Some((key.to_owned(), String::new()));
        }
    }
    let split = text.find(": ")?;
    Some((text[..split].to_owned(), text[split + 2..].trim().to_owned()))
}

/// A value on its key's line, possibly continued on deeper lines.
fn inline(lines: &[Line], at: &mut usize, indent: usize, first: &str, number: usize) -> Result<Value, YamlError> {
    let mut text = first.to_owned();
    while *at < lines.len() && lines[*at].indent > indent && !continues_structure(&text) {
        text.push(' ');
        text.push_str(&lines[*at].text);
        *at += 1;
    }
    // A flow collection may also run over several lines.
    while *at < lines.len() && lines[*at].indent > indent && unbalanced(&text) {
        text.push(' ');
        text.push_str(&lines[*at].text);
        *at += 1;
    }
    let (value, end) = flow(&text, 0).map_err(|message| YamlError { line: number, message })?;
    if !text[end..].trim().is_empty() {
        return Err(YamlError { line: number, message: format!("trailing text {:?}", &text[end..]) });
    }
    Ok(value)
}

/// A complete flow collection or quoted scalar does not continue on the next lines.
fn continues_structure(text: &str) -> bool {
    match text.as_bytes()[0] {
        b'{' | b'[' => !unbalanced(text),
        b'\'' | b'"' => quoted(text, 0).is_ok(),
        _ => false,
    }
}

fn unbalanced(text: &str) -> bool {
    if !text.starts_with(['{', '[']) {
        return false;
    }
    flow(text, 0).is_err()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &5\nGameObject:\n  m_Component:\n  - component: {fileID: 7}\n  - component: {fileID: 8}\n  m_Name: 'Blue Cable '\n  m_IsActive: 1\n--- !u!4 &7 stripped\nTransform:\n  m_LocalPosition: {x: 1.5, y: -2, z: 0}\n  m_Children: []\n  m_Father: {fileID: 0}\n--- !u!114 &9\nMonoBehaviour:\n  cables:\n  - color: 0\n    cut: {fileID: 3}\n    nested:\n      deep: \"a \\\"b\\\"\"\n  - color: 1\n    cut: {fileID: 4}\n  m_Text: plain text\n    continued here\n  list:\n  - 1\n  - 2\n";

    #[test]
    fn documents_parse() {
        let docs = parse_documents(SAMPLE).unwrap();
        assert_eq!(docs.len(), 3);
        assert_eq!((docs[0].class_id, docs[0].file_id, docs[0].type_name.as_str()), (1, 5, "GameObject"));
        assert_eq!(docs[0].body.get("m_Name").and_then(Value::str), Some("Blue Cable "));
        let components = docs[0].body.get("m_Component").unwrap().seq();
        assert_eq!(components.len(), 2);
        assert_eq!(components[1].get("component").and_then(|c| c.get("fileID")).and_then(Value::i64), Some(8));
        assert!(docs[1].stripped);
        assert_eq!(docs[1].body.get("m_LocalPosition").map(Value::vec3), Some([1.5, -2.0, 0.0]));
        assert_eq!(docs[1].body.get("m_Children"), Some(&Value::Seq(Vec::new())));
        let cables = docs[2].body.get("cables").unwrap().seq();
        assert_eq!(cables.len(), 2);
        assert_eq!(cables[0].get("nested").and_then(|n| n.get("deep")).and_then(Value::str), Some("a \"b\""));
        assert_eq!(cables[1].get("color").and_then(Value::i64), Some(1));
        assert_eq!(docs[2].body.get("m_Text").and_then(Value::str), Some("plain text continued here"));
        assert_eq!(docs[2].body.get("list").unwrap().seq().len(), 2);
    }

    #[test]
    fn meta_parses() {
        let meta = parse_value("fileFormatVersion: 2\nguid: abc\nTextureImporter:\n  mipmaps:\n    enableMipMap: 1\n  platformSettings:\n  - serializedVersion: 4\n    buildTarget: Standalone\n").unwrap();
        assert_eq!(meta.get("guid").and_then(Value::str), Some("abc"));
        let importer = meta.get("TextureImporter").unwrap();
        assert_eq!(importer.get("mipmaps").and_then(|m| m.get("enableMipMap")).and_then(Value::i64), Some(1));
        assert_eq!(importer.get("platformSettings").unwrap().seq()[0].get("buildTarget").and_then(Value::str), Some("Standalone"));
    }
}

//! Flow values of Unity YAML: `{key: value, ...}`, `[a, b]`, quoted and plain scalars.

use super::yaml::Value;

fn skip_spaces(text: &str, mut at: usize) -> usize {
    while text.as_bytes().get(at) == Some(&b' ') {
        at += 1;
    }
    at
}

/// A flow value starting at `at`: returns it and where it ends.
pub(super) fn flow(text: &str, at: usize) -> Result<(Value, usize), String> {
    let at = skip_spaces(text, at);
    match text.as_bytes().get(at) {
        Some(b'{') => {
            let mut entries = Vec::new();
            let mut at = skip_spaces(text, at + 1);
            if text.as_bytes().get(at) == Some(&b'}') {
                return Ok((Value::Map(entries), at + 1));
            }
            loop {
                let colon = text[at..].find(':').ok_or("flow mapping without `:`")? + at;
                let key = text[at..colon].trim().to_owned();
                let (value, end) = flow_item(text, colon + 1, b"},")?;
                entries.push((key, value));
                let end = skip_spaces(text, end);
                match text.as_bytes().get(end) {
                    Some(b',') => at = skip_spaces(text, end + 1),
                    Some(b'}') => return Ok((Value::Map(entries), end + 1)),
                    _ => return Err("unterminated flow mapping".into()),
                }
            }
        }
        Some(b'[') => {
            let mut items = Vec::new();
            let mut at = skip_spaces(text, at + 1);
            if text.as_bytes().get(at) == Some(&b']') {
                return Ok((Value::Seq(items), at + 1));
            }
            loop {
                let (value, end) = flow_item(text, at, b"],")?;
                items.push(value);
                let end = skip_spaces(text, end);
                match text.as_bytes().get(end) {
                    Some(b',') => at = skip_spaces(text, end + 1),
                    Some(b']') => return Ok((Value::Seq(items), end + 1)),
                    _ => return Err("unterminated flow sequence".into()),
                }
            }
        }
        Some(b'\'' | b'"') => quoted(text, at).map(|(value, end)| (Value::Scalar(value), end)),
        None => Ok((Value::Null, at)),
        // A plain scalar runs to the end of the text.
        Some(_) => Ok((Value::Scalar(text[at..].trim().to_owned()), text.len())),
    }
}

/// An item of a flow collection: nested collection, quoted or plain scalar up to `stops`.
fn flow_item(text: &str, at: usize, stops: &[u8]) -> Result<(Value, usize), String> {
    let at = skip_spaces(text, at);
    match text.as_bytes().get(at) {
        Some(b'{' | b'[' | b'\'' | b'"') => flow(text, at),
        _ => {
            let end = text[at..].find(|c: char| c.is_ascii() && stops.contains(&(c as u8))).map(|end| end + at).unwrap_or(text.len());
            let scalar = text[at..end].trim();
            Ok((if scalar.is_empty() { Value::Null } else { Value::Scalar(scalar.to_owned()) }, end))
        }
    }
}

/// A quoted scalar starting at `at` (a quote): its text and the index after the closing quote.
pub(super) fn quoted(text: &str, at: usize) -> Result<(String, usize), String> {
    let quote = text.as_bytes()[at];
    let mut out = String::new();
    let mut chars = text[at + 1..].char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        let index = at + 1 + offset;
        if quote == b'\'' && c == '\'' {
            if chars.peek().map(|(_, next)| *next) == Some('\'') {
                chars.next();
                out.push('\'');
                continue;
            }
            return Ok((out, index + 1));
        }
        if quote == b'"' && c == '"' {
            return Ok((out, index + 1));
        }
        if quote == b'"' && c == '\\' {
            match chars.next().map(|(_, escaped)| escaped) {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let hex: String = (0..4).filter_map(|_| chars.next().map(|(_, digit)| digit)).collect();
                    out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                }
                Some(other) => out.push(other),
                None => break,
            }
            continue;
        }
        out.push(c);
    }
    Err("unterminated quoted scalar".into())
}

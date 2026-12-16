//! Lossless text VDF scalar edits. Unrelated bytes are preserved.
//! Map keys and lookup paths are ASCII case-insensitive, as in Steam KeyValues.
use crate::{Result, fail};
use std::{collections::BTreeMap, ops::Range};

const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Map(BTreeMap<String, Value>),
}
#[derive(Clone)]
struct Token {
    text: String,
    start: usize,
    end: usize,
    quoted: bool,
}
struct Scalar {
    key: Range<usize>,
    value: Range<usize>,
}
pub struct Vdf {
    pub data: Value,
    text: String,
    sections: BTreeMap<Vec<String>, usize>,
    scalars: BTreeMap<Vec<String>, Scalar>,
}
fn tokens(text: &str) -> Result<Vec<Token>> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut result = Vec::new();
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        if b[i] == b'{' || b[i] == b'}' {
            result.push(Token {
                text: (b[i] as char).to_string(),
                start,
                end: i + 1,
                quoted: false,
            });
            i += 1;
            continue;
        }
        if b[i] != b'"' {
            return fail("A Steam file uses a layout this version does not understand.");
        }
        i += 1;
        let mut bytes = Vec::new();
        let mut closed = false;
        while i < b.len() {
            if b[i] == b'"' {
                i += 1;
                closed = true;
                break;
            }
            if b[i] == b'\\' {
                i += 1;
                if i >= b.len() {
                    return fail("A Steam file ends in the middle of an escaped text value.");
                }
                match b[i] {
                    b'n' => bytes.push(b'\n'),
                    b't' => bytes.push(b'\t'),
                    b'"' | b'\\' => bytes.push(b[i]),
                    _ => {
                        bytes.push(b'\\');
                        bytes.push(b[i]);
                    }
                }
            } else {
                bytes.push(b[i]);
            }
            i += 1;
        }
        if !closed {
            return fail("A Steam file has an unfinished text value. It may be incomplete.");
        }
        result.push(Token {
            text: String::from_utf8(bytes)?,
            start,
            end: i,
            quoted: true,
        });
    }
    Ok(result)
}
impl Vdf {
    pub fn parse(text: String) -> Result<Self> {
        let items = tokens(&text)?;
        let mut this = Self {
            data: Value::Map(BTreeMap::new()),
            text,
            sections: BTreeMap::new(),
            scalars: BTreeMap::new(),
        };
        let mut position = 0;
        this.data = this.section(&items, &mut position, vec![])?;
        if position != items.len() {
            return fail("A Steam file has unexpected data after its settings.");
        }
        Ok(this)
    }
    fn section(&mut self, t: &[Token], i: &mut usize, path: Vec<String>) -> Result<Value> {
        if path.len() > MAX_DEPTH {
            return fail(
                "A Steam file has more nested settings than this version can safely read.",
            );
        }
        let mut out = BTreeMap::new();
        while *i < t.len() {
            let key = &t[*i];
            if !key.quoted && key.text == "}" {
                if path.is_empty() {
                    return fail("A Steam file has an unexpected closing '}' character.");
                }
                self.sections.insert(path, key.start);
                *i += 1;
                return Ok(Value::Map(out));
            }
            if !key.quoted || *i + 1 >= t.len() {
                return fail("A Steam file has a setting with a missing name or value.");
            }
            let name = key.text.to_ascii_lowercase();
            if out.contains_key(&name) {
                return fail(
                    "A Steam file contains duplicate setting names. The tool cannot choose one safely.",
                );
            }
            let value = &t[*i + 1];
            *i += 2;
            let mut child = path.clone();
            child.push(name.clone());
            let parsed = if !value.quoted && value.text == "{" {
                self.section(t, i, child)?
            } else if value.quoted {
                self.scalars.insert(
                    child,
                    Scalar {
                        key: key.start..key.end,
                        value: value.start..value.end,
                    },
                );
                Value::Text(value.text.clone())
            } else {
                return fail("A Steam setting has a value this version cannot safely read.");
            };
            out.insert(name, parsed);
        }
        if !path.is_empty() {
            return fail("A Steam file is missing a closing '}' character. It may be incomplete.");
        }
        self.sections.insert(path, self.text.len());
        Ok(Value::Map(out))
    }
    pub fn get(&self, path: &[&str]) -> Option<&Value> {
        let mut v = &self.data;
        for part in path {
            if let Value::Map(m) = v {
                v = m.get(&part.to_ascii_lowercase())?;
            } else {
                return None;
            }
        }
        Some(v)
    }
    pub fn text(&self, path: &[&str]) -> Option<&str> {
        if let Some(Value::Text(t)) = self.get(path) {
            Some(t)
        } else {
            None
        }
    }
    pub fn into_text(self) -> String {
        self.text
    }

    /// Apply distinct scalar edits to the original text. `None` removes a setting.
    /// Reject ambiguous paths and validate the combined result before returning it.
    pub fn set_many(&self, changes: &[(&[&str], Option<&str>)]) -> Result<String> {
        if changes.is_empty() {
            return Ok(self.text.clone());
        }
        let mut ordered = Vec::with_capacity(changes.len());
        for &(path, value) in changes {
            if path.len() > MAX_DEPTH + 1 {
                return fail("The Steam setting to edit is nested too deeply.");
            }
            let key: Vec<_> = path.iter().map(|s| s.to_ascii_lowercase()).collect();
            ordered.push((key, path, value));
        }
        ordered.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if ordered
            .windows(2)
            .any(|pair| pair[1].0.starts_with(&pair[0].0))
        {
            return fail("The requested Steam setting changes overlap.");
        }

        let mut expected = self.data.clone();
        let mut edits = Vec::new();
        let mut additions = BTreeMap::<usize, Vec<Addition>>::new();
        for (key, path, value) in ordered {
            let (name, parent) = key
                .split_last()
                .ok_or("The tool could not identify the Steam setting to edit.")?;
            if self.sections.contains_key(&key) {
                return fail(
                    "A Steam setting contains a group of settings where text was expected.",
                );
            }
            let scalar = self.scalars.get(&key);
            if scalar.is_none() && value.is_none() {
                continue;
            }
            let fields = setting_group(&mut expected, parent)?;
            if let Some(value) = value {
                if matches!(fields.get(name), Some(Value::Text(old)) if old == value) {
                    continue;
                }
                fields.insert(name.clone(), Value::Text(value.into()));
                if let Some(span) = scalar {
                    edits.push((span.value.clone(), Replacement::Quoted(value)));
                } else {
                    // Insert at the closest existing section's closing brace (or EOF).
                    let mut depth = parent.len();
                    while depth > 0 && !self.sections.contains_key(&parent[..depth]) {
                        depth -= 1;
                    }
                    let at = self.sections[&parent[..depth]];
                    additions.entry(at).or_default().push(Addition {
                        path: &path[depth..],
                        value,
                    });
                }
            } else if let Some(span) = scalar {
                fields.remove(name);
                let gap = &self.text[span.key.end..span.value.start];
                let comment = if gap.contains("//") { gap } else { "" };
                edits.push((span.key.start..span.value.end, Replacement::Raw(comment)));
            }
        }
        for (at, group) in additions {
            edits.push((at..at, Replacement::Insert(group)));
        }
        if edits.is_empty() {
            return Ok(self.text.clone());
        }
        edits.sort_unstable_by_key(|(range, _)| range.start);
        let mut new = String::with_capacity(self.text.len());
        let mut cursor = 0;
        for (range, replacement) in edits {
            new.push_str(&self.text[cursor..range.start]);
            match replacement {
                Replacement::Quoted(value) => quote(&mut new, value),
                Replacement::Raw(text) => new.push_str(text),
                Replacement::Insert(group) => {
                    new.push('\n');
                    add_settings(&mut new, &group, 0);
                }
            }
            cursor = range.end;
        }
        new.push_str(&self.text[cursor..]);
        let parsed = Self::parse(new)?;
        if parsed.data != expected {
            return fail(
                "Editing this game setting would change other Steam settings. The update was refused.",
            );
        }
        Ok(parsed.into_text())
    }
}

fn setting_group<'a>(
    node: &'a mut Value,
    path: &[String],
) -> Result<&'a mut BTreeMap<String, Value>> {
    let Value::Map(fields) = node else {
        return fail("The Steam setting to edit is inside an unexpected text value.");
    };
    let Some((name, rest)) = path.split_first() else {
        return Ok(fields);
    };
    let child = fields
        .entry(name.clone())
        .or_insert_with(|| Value::Map(BTreeMap::new()));
    setting_group(child, rest)
}

enum Replacement<'a> {
    Quoted(&'a str),
    Raw(&'a str),
    Insert(Vec<Addition<'a>>),
}

struct Addition<'a> {
    path: &'a [&'a str],
    value: &'a str,
}

fn add_settings(out: &mut String, additions: &[Addition<'_>], depth: usize) {
    // Case-folded path order keeps every missing section's descendants together.
    for group in additions.chunk_by(|a, b| a.path[depth].eq_ignore_ascii_case(b.path[depth])) {
        let first = &group[0];
        quote(out, first.path[depth]);
        if depth + 1 == first.path.len() {
            out.push_str("\t\t");
            quote(out, first.value);
        } else {
            out.push_str("\n{\n");
            add_settings(out, group, depth + 1);
            out.push('}');
        }
        out.push('\n');
    }
}

fn quote(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::Vdf;

    #[test]
    fn replaces_only_value_tokens_and_keeps_comments_on_removal() {
        let source = "\"apps\" {\r\n\t\"LaUnChOpTiOnS\"  // keep æ\r\n  \"old\" // trailing\r\n\
                      \"other\" // keep too\n \"remove\"\t\"untouched\" \"old\" }";
        let doc = Vdf::parse(source.into()).unwrap();
        let changed = doc
            .set_many(&[
                (&["apps", "other"], None),
                (&["APPS", "LaunchOptions"], Some("new")),
            ])
            .unwrap();
        assert_eq!(
            changed,
            source
                .replacen("\"old\"", "\"new\"", 1)
                .replace("\"other\"", "")
                .replace("\"remove\"", "")
        );
    }

    #[test]
    fn batches_missing_games_under_shared_sections_and_edits_existing_games() {
        let source = "\"Apps\" { \"42\" { \"Keep\" \"x\" } \"43\" { \"LaunchOptions\" \"old\" } }";
        let doc = Vdf::parse(source.into()).unwrap();
        let value = "run \"café\" \\ \t\n%command%";
        let ids: Vec<_> = (100..300).rev().map(|n| n.to_string()).collect();
        let paths: Vec<_> = ids
            .iter()
            .map(|id| ["apps", id.as_str(), "LaunchOptions"])
            .collect();
        let mut changes: Vec<_> = paths.iter().map(|p| (p.as_slice(), Some(value))).collect();
        changes.extend_from_slice(&[
            (&["Apps", "42", "LaunchOptions"], Some(value)),
            (&["Apps", "43", "LaunchOptions"], Some("updated")),
            (&["Apps", "100", "Extra"], Some("sibling")),
            (&["New", "One", "key"], Some("first")),
            (&["new", "Two", "key"], Some("second")),
            (&["missing", "ignored"], None),
        ]);
        let result = Vdf::parse(doc.set_many(&changes).unwrap()).unwrap();
        for (path, expected) in changes {
            assert_eq!(result.text(path), expected);
        }
        assert_eq!(result.text(&["apps", "42", "Keep"]), Some("x"));
        assert!(result.get(&["missing"]).is_none());
    }

    #[test]
    fn rejects_ambiguous_targets_without_replacing_sections() {
        let doc = Vdf::parse("\"apps\" { \"42\" \"text\" }".into()).unwrap();
        assert!(doc.set_many(&[(&["apps"], None)]).is_err());
        assert!(
            doc.set_many(&[(&["apps", "42", "key"], Some("x"))])
                .is_err()
        );
        assert!(
            doc.set_many(&[(&["apps", "42"], None), (&["Apps", "42"], Some("x"))])
                .is_err()
        );
        assert!(
            doc.set_many(&[
                (&["apps", "42", "child"], Some("y")),
                (&["APPS", "42"], None),
            ])
            .is_err()
        );
    }
}

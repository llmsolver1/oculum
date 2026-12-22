//! Writes sizes and digests of the shipped mesh files into every `models.json`.
use crate::blend::Result;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

pub fn gunzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = vec![];
    flate2::read::GzDecoder::new(data).read_to_end(&mut out)?;
    Ok(out)
}

pub fn hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn stamp(root: &Path, row: &mut Map<String, Value>) -> Result<()> {
    let file = row["file"].as_str().ok_or("file is not text")?;
    let data = fs::read(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let (sha256, inflated) = (hex(&data), hex(&gunzip(&data)?));
    row.insert("bytes".into(), data.len().into());
    row.insert("sha256".into(), sha256.into());
    row.insert("inflated".into(), inflated.into());
    Ok(())
}

/// The entries of an optional list. Indexing with `[]` would insert a missing key.
fn rows<'a>(v: &'a mut Value, key: &str) -> &'a mut [Value] {
    v.get_mut(key)
        .and_then(Value::as_array_mut)
        .map_or(&mut [], |a| &mut a[..])
}

fn model(root: &Path, row: &mut Map<String, Value>) -> Result<()> {
    if row.contains_key("file") {
        stamp(root, row)?;
    }
    if let Some(s) = row.get_mut("surface") {
        if let Some(file) = s.as_str() {
            *s = json!({ "file": file });
        }
        stamp(root, s.as_object_mut().ok_or("bad surface")?)?;
    }
    for f in row
        .get_mut("files")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        model(root, f.as_object_mut().ok_or("bad file entry")?)?;
    }
    Ok(())
}

/// One model or file per line, so a rebuilt mesh shows up as a one-line change.
fn print(v: &Value, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth + 1);
    let end = "  ".repeat(depth);
    let nested = |v: &Value| match v {
        Value::Array(a) => a.iter().any(Value::is_object),
        Value::Object(o) => o
            .values()
            .any(|v| matches!(v, Value::Array(a) if a.iter().any(Value::is_object))),
        _ => false,
    };
    match v {
        Value::Array(a) if nested(v) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad);
                print(x, depth + 1, out);
                out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
            }
            out.push_str(&format!("{end}]"));
        }
        Value::Object(o) if nested(v) => {
            out.push_str("{\n");
            for (i, (k, x)) in o.iter().enumerate() {
                out.push_str(&format!("{pad}{}: ", json!(k)));
                print(x, depth + 1, out);
                out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
            }
            out.push_str(&format!("{end}}}"));
        }
        _ => out.push_str(&v.to_string()),
    }
}

pub fn run(web: &Path) -> Result<()> {
    for folder in fs::read_dir(web.join("packs"))? {
        let dir = folder?.path();
        let path = dir.join("models.json");
        if !path.is_file() {
            continue;
        }
        let before = fs::read_to_string(&path)?;
        let mut doc: Value = serde_json::from_str(&before)?;
        let root = if doc["order"] == 0 {
            web.join("anatomy")
        } else {
            dir
        };
        for c in rows(&mut doc, "composites") {
            stamp(&root, c.as_object_mut().ok_or("bad composite")?)?;
        }
        for s in rows(&mut doc, "sources") {
            for m in rows(s, "models") {
                model(&root, m.as_object_mut().ok_or("bad model")?)?;
            }
        }
        let mut text = String::new();
        print(&doc, 0, &mut text);
        text.push('\n');
        if text != before {
            fs::write(&path, text)?;
            println!("updated {}", path.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_list_stays_missing() {
        let mut v = json!({"schema": 1});
        assert!(rows(&mut v, "composites").is_empty());
        assert_eq!(v, json!({"schema": 1}));
    }

    #[test]
    fn printing_keeps_the_content() {
        let v = json!({"schema": 1, "sources": [{"catalog": "a", "models": [{"slot": 1, "bounds": [1, 2]}]}]});
        let mut s = String::new();
        print(&v, 0, &mut s);
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap(), v);
        assert!(s.contains(r#"      {"slot":1,"bounds":[1,2]}"#), "{s}");
    }
}

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Key, Text, TextTable};

/// The newest manifest schema this build understands. Packs with a higher `schema` are refused.
pub const SCHEMA: u32 = 1;

/// The fixed part of every `pack.json`. All other top-level fields are typed sections.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Header {
    pub schema: u32,
    pub id: Key,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    /// Other packs this one refers to (`"core-body"`); checked when the pack is installed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<Key>,
    /// Binary assets the pack ships (meshes, volumes, shaders), for loaders and integrity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub licences: Vec<Licence>,
}

/// One file of a pack, relative to the pack folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
}

/// Attribution for a set of files; the Credits sheet is built from these.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Licence {
    pub files: Vec<String>,
    pub spdx: String,
    pub attribution: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<String>,
}

/// A pack as text: its `pack.json` and its `(lang, text/<lang>.json)` tables.
#[derive(Clone, Copy, Debug)]
pub struct PackSource<'a> {
    pub pack: &'a str,
    pub texts: &'a [(&'a str, &'a str)],
}

/// A pack compiled into the binary by `build.rs`.
pub(crate) struct Embedded {
    pub folder: &'static str,
    pub pack: &'static str,
    pub texts: &'static [(&'static str, &'static str)],
}

/// A parsed pack: header, raw sections (typed on demand) and text tables.
#[derive(Debug)]
pub(crate) struct Loaded {
    pub header: Header,
    pub sections: Map<String, Value>,
    pub texts: Vec<TextTable>,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(flatten)]
    header: Header,
    #[serde(flatten)]
    sections: Map<String, Value>,
}

impl Loaded {
    pub fn parse(src: PackSource<'_>) -> Result<Self, String> {
        let raw: Raw = serde_json::from_str(src.pack).map_err(|e| format!("pack.json: {e}"))?;
        if raw.header.schema != SCHEMA {
            return Err(format!(
                "pack {} needs schema {}, this build reads up to {SCHEMA}",
                raw.header.id, raw.header.schema
            ));
        }
        let texts = src
            .texts
            .iter()
            .map(|(lang, json)| TextTable::parse(lang, json).map_err(|e| format!("text/{lang}.json: {e}")))
            .collect::<Result<_, _>>()?;
        Ok(Self { header: raw.header, sections: raw.sections, texts })
    }
}

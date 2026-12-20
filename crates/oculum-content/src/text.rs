use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Key;

/// A piece of reader-facing text: a key into the text tables, or a literal.
///
/// In JSON, `"@heart.title"` is a key and any other string is literal. A literal that must
/// start with `@` is written `"@@..."`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    Key(Key),
    Lit(String),
}

impl Text {
    pub fn key(k: impl AsRef<str>) -> Self {
        Self::Key(Key::new(k))
    }
    pub fn lit(s: impl Into<String>) -> Self {
        Self::Lit(s.into())
    }
    fn parse(s: String) -> Self {
        match s.strip_prefix('@') {
            Some(rest) if rest.starts_with('@') => Self::Lit(rest.to_string()),
            Some(rest) => Self::Key(Key::new(rest)),
            None => Self::Lit(s),
        }
    }
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Key(k) => s.serialize_str(&format!("@{k}")),
            Self::Lit(l) if l.starts_with('@') => s.serialize_str(&format!("@{l}")),
            Self::Lit(l) => s.serialize_str(l),
        }
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Self::parse)
    }
}

/// Where text keys resolve. Implementations compose: [`TextTable`] is one language's table,
/// and the registry layers the reader's language over the fallback language.
pub trait Locale {
    fn lang(&self) -> &str;
    fn get(&self, key: &str) -> Option<&str>;
}

/// One language's flat `key → text` table (`text/<lang>.json`).
#[derive(Clone, Debug, Default)]
pub struct TextTable {
    lang: String,
    entries: HashMap<String, String>,
}

impl TextTable {
    pub fn new(lang: impl Into<String>) -> Self {
        Self { lang: lang.into(), entries: HashMap::new() }
    }

    pub fn parse(lang: &str, json: &str) -> Result<Self, serde_json::Error> {
        Ok(Self { lang: lang.to_string(), entries: serde_json::from_str(json)? })
    }

    /// Adds `other`'s entries; returns the keys both tables define (left unchanged).
    pub fn merge(&mut self, other: TextTable) -> Vec<String> {
        other
            .entries
            .into_iter()
            .filter_map(|(k, v)| match self.entries.entry(k) {
                std::collections::hash_map::Entry::Occupied(o) => Some(o.key().clone()),
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(v);
                    None
                }
            })
            .collect()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Locale for TextTable {
    fn lang(&self) -> &str {
        &self.lang
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }
}

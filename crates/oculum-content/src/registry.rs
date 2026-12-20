use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::pack::{Embedded, Header, Licence, Loaded, PackSource};
use crate::{Key, Locale, Text, TextTable};

include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

/// The language every pack must cover; other languages fall back to it key by key.
pub const FALLBACK_LANG: &str = "en";

/// A problem with content. Loading never panics on bad content: bad packs or items are left
/// out and reported here, and tests assert that the shipped packs report nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentError {
    /// A pack could not be read at all (bad JSON, unsupported schema).
    Pack { pack: String, message: String },
    /// A pack's section did not match its item type.
    Section { pack: Key, section: &'static str, message: String },
    DuplicatePack(Key),
    DuplicateItem { section: &'static str, key: String, first: Key, again: Key },
    DuplicateText { pack: Key, lang: String, key: String },
    MissingText { pack: Key, key: String },
    MissingPack { pack: Key, requires: Key },
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pack { pack, message } => write!(f, "pack {pack}: {message}"),
            Self::Section { pack, section, message } => write!(f, "pack {pack}, {section}: {message}"),
            Self::DuplicatePack(p) => write!(f, "pack {p} is loaded twice"),
            Self::DuplicateItem { section, key, first, again } => {
                write!(f, "{section} {key:?} is defined by {first} and again by {again}")
            }
            Self::DuplicateText { pack, lang, key } => write!(f, "pack {pack}: text/{lang}.json redefines {key:?}"),
            Self::MissingText { pack, key } => write!(f, "pack {pack}: no {FALLBACK_LANG} text for @{key}"),
            Self::MissingPack { pack, requires } => write!(f, "pack {pack} requires {requires}, which is not loaded"),
        }
    }
}

impl std::error::Error for ContentError {}

/// An immutable set of loaded packs. Adding a pack returns a new registry with a higher
/// [`version`](Registry::version); caches key on that version.
#[derive(Clone, Debug)]
pub struct Registry {
    version: u64,
    lang: String,
    packs: Vec<Arc<Loaded>>,
    text: Arc<HashMap<String, TextTable>>,
    errors: Vec<ContentError>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            version: 0,
            lang: FALLBACK_LANG.to_string(),
            packs: Vec::new(),
            text: Arc::default(),
            errors: Vec::new(),
        }
    }
}

impl Registry {
    /// Every pack compiled into the binary (`apps/web/packs/*`), in load order.
    pub fn embedded() -> Self {
        EMBEDDED.iter().fold(Self::default(), |mut reg, e: &Embedded| {
            let src = PackSource { pack: e.pack, texts: e.texts };
            match reg.append(src) {
                Ok(()) => reg,
                Err(err) => reg.with_error(match err {
                    ContentError::Pack { message, .. } => {
                        ContentError::Pack { pack: e.folder.to_string(), message }
                    }
                    other => other,
                }),
            }
        })
    }

    /// A new registry with `src` added. Errors if the pack cannot be read or is already loaded;
    /// smaller problems (duplicate text keys) are recorded in [`errors`](Registry::errors).
    pub fn add(&self, src: PackSource<'_>) -> Result<Self, ContentError> {
        let mut next = self.clone();
        next.append(src)?;
        Ok(next)
    }

    // At boot there are no readers yet. Build in place so adding the next
    // language table never copies all earlier text in every WebAssembly worker.
    fn append(&mut self, src: PackSource<'_>) -> Result<(), ContentError> {
        let mut pack = Loaded::parse(src)
            .map_err(|message| ContentError::Pack { pack: "(unknown)".into(), message })?;
        let id = pack.header.id.clone();
        if self.packs.iter().any(|p| p.header.id == id) {
            return Err(ContentError::DuplicatePack(id));
        }
        let text = Arc::make_mut(&mut self.text);
        for table in std::mem::take(&mut pack.texts) {
            let lang = table.lang().to_string();
            let clashes = text.entry(lang.clone()).or_insert_with(|| TextTable::new(&lang)).merge(table);
            self.errors.extend(clashes.into_iter().map(|key| ContentError::DuplicateText {
                pack: id.clone(),
                lang: lang.clone(),
                key,
            }));
        }
        self.packs.push(Arc::new(pack));
        self.version += 1;
        Ok(())
    }

    fn with_error(mut self, e: ContentError) -> Self {
        self.errors.push(e);
        self
    }

    /// A copy that reads text in `lang`, falling back to English key by key.
    pub fn with_lang(&self, lang: &str) -> Self {
        Self { lang: lang.to_string(), ..self.clone() }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn packs(&self) -> impl Iterator<Item = &Header> {
        self.packs.iter().map(|p| &p.header)
    }

    pub fn pack(&self, id: &str) -> Option<&Header> {
        self.packs().find(|h| h.id.as_str() == id)
    }

    /// Every licence of every loaded pack, with the pack it belongs to.
    pub fn licences(&self) -> impl Iterator<Item = (&Key, &Licence)> {
        self.packs.iter().flat_map(|p| p.header.licences.iter().map(move |l| (&p.header.id, l)))
    }

    /// The raw JSON of one section in each pack that has it, in load order.
    pub fn sections<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (&'a Key, &'a Value)> + 'a {
        self.packs.iter().filter_map(move |p| p.sections.get(name).map(|v| (&p.header.id, v)))
    }

    /// Looks a text key up in the reader's language, then in English.
    pub fn get(&self, key: &str) -> Option<&str> {
        let table = |lang: &str| self.text.get(lang).and_then(|t| t.get(key));
        table(&self.lang).or_else(|| table(FALLBACK_LANG))
    }

    /// The words for `t`. A missing key shows as the key itself (and [`check`](Self::check)
    /// reports it), so a gap is visible instead of fatal.
    pub fn text<'a>(&'a self, t: &'a Text) -> &'a str {
        match t {
            Text::Lit(s) => s,
            Text::Key(k) => self.get(k.as_str()).unwrap_or(k.as_str()),
        }
    }

    /// Problems recorded while packs were added.
    pub fn errors(&self) -> &[ContentError] {
        &self.errors
    }

    /// Everything wrong with the loaded content that can be found without knowing item types:
    /// recorded errors, missing required packs and `@text` references without English text.
    /// Item-level checks (duplicate keys, schema) are on [`Catalogue::errors`](crate::Catalogue).
    pub fn check(&self) -> Vec<ContentError> {
        let missing_packs = self.packs.iter().flat_map(|p| {
            p.header
                .requires
                .iter()
                .filter(|r| self.pack(r.as_str()).is_none())
                .map(|r| ContentError::MissingPack { pack: p.header.id.clone(), requires: r.clone() })
        });
        let english = self.text.get(FALLBACK_LANG);
        let missing_text = self.packs.iter().flat_map(|p| {
            let mut refs = Vec::new();
            if let Some(Text::Key(k)) = &p.header.title {
                refs.push(k.as_str().to_string());
            }
            p.sections.values().for_each(|v| text_refs(v, &mut refs));
            refs.into_iter()
                .filter(|k| english.and_then(|t| t.get(k)).is_none())
                .map(|key| ContentError::MissingText { pack: p.header.id.clone(), key })
        });
        self.errors.iter().cloned().chain(missing_packs).chain(missing_text).collect()
    }
}

/// Collects every `"@key"` string (not `"@@literal"`) inside a JSON value.
fn text_refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            if let Some(k) = s.strip_prefix('@').filter(|k| !k.starts_with('@')) {
                out.push(k.to_string());
            }
        }
        Value::Array(a) => a.iter().for_each(|v| text_refs(v, out)),
        Value::Object(o) => o.values().for_each(|v| text_refs(v, out)),
        _ => {}
    }
}

static CURRENT: Mutex<Option<&'static Registry>> = Mutex::new(None);

/// The current registry: the embedded packs plus everything [`install`]ed since.
pub fn registry() -> &'static Registry {
    let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    *current.get_or_insert_with(|| Box::leak(Box::new(Registry::embedded())))
}

/// Adds a pack (for example one fetched after boot) and publishes a new registry version.
/// Earlier versions stay valid for anyone still holding them.
pub fn install(src: PackSource<'_>) -> Result<u64, ContentError> {
    let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    let base = current.get_or_insert_with(|| Box::leak(Box::new(Registry::embedded())));
    let next = base.add(src)?;
    if let Some(problem) = next.check().into_iter().next() {
        return Err(problem);
    }
    let version = next.version;
    *current = Some(Box::leak(Box::new(next)));
    Ok(version)
}

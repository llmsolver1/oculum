use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Mutex;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{ContentError, Key, Registry, registry};

/// A kind of item that packs can contribute: its schema (via serde), the `pack.json` section
/// that lists it, and its stable key.
///
/// ```ignore
/// #[derive(serde::Deserialize)]
/// struct Organ { key: String, title: Text, system: String }
/// impl Content for Organ {
///     const SECTION: &'static str = "organs";
///     fn key(&self) -> &str { &self.key }
/// }
/// let heart = catalogue::<Organ>().get("heart");
/// ```
pub trait Content: DeserializeOwned + Send + Sync + 'static {
    const SECTION: &'static str;
    fn key(&self) -> &str;
}

/// All items of one kind across every loaded pack, in load order, indexed by key.
#[derive(Debug)]
pub struct Catalogue<T> {
    items: Vec<T>,
    from: Vec<Key>,
    index: HashMap<String, usize>,
    errors: Vec<ContentError>,
}

impl<T: Content> Catalogue<T> {
    /// Merges `T::SECTION` from every pack. A pack whose section does not parse is skipped and
    /// reported; a repeated key keeps the first definition and is reported.
    pub fn build(reg: &Registry) -> Self {
        let mut out = Self { items: Vec::new(), from: Vec::new(), index: HashMap::new(), errors: Vec::new() };
        for (pack, section) in reg.sections(T::SECTION) {
            match Vec::<T>::deserialize(section) {
                Ok(items) => items.into_iter().for_each(|item| out.push(pack, item)),
                Err(e) => out.errors.push(ContentError::Section {
                    pack: pack.clone(),
                    section: T::SECTION,
                    message: e.to_string(),
                }),
            }
        }
        out
    }

    fn push(&mut self, pack: &Key, item: T) {
        let key = item.key().to_string();
        if let Some(&first) = self.index.get(&key) {
            self.errors.push(ContentError::DuplicateItem {
                section: T::SECTION,
                key,
                first: self.from[first].clone(),
                again: pack.clone(),
            });
            return;
        }
        self.index.insert(key, self.items.len());
        self.items.push(item);
        self.from.push(pack.clone());
    }

    pub fn get(&self, key: &str) -> Option<&T> {
        self.index.get(key).map(|&i| &self.items[i])
    }

    pub fn position(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The pack that contributed item `i`.
    pub fn pack_of(&self, i: usize) -> &Key {
        &self.from[i]
    }

    pub fn errors(&self) -> &[ContentError] {
        &self.errors
    }
}

impl<'a, T> IntoIterator for &'a Catalogue<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

/// The merged catalogue of `T` for the current registry version, built once per version.
pub fn catalogue<T: Content>() -> &'static Catalogue<T> {
    derive(Catalogue::<T>::build)
}

type Cache = HashMap<TypeId, (u64, &'static (dyn Any + Send + Sync))>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// A value computed from the registry, cached per registry version and per type `T`.
///
/// Use a dedicated type for each derived table (`struct EyeTables { … }`), since the cache is
/// keyed by type. The builder may itself call [`catalogue`] or `derive`.
pub fn derive<T: Any + Send + Sync>(build: impl FnOnce(&'static Registry) -> T) -> &'static T {
    let reg = registry();
    let id = TypeId::of::<T>();
    let hit = |cache: &mut Option<Cache>| {
        cache
            .get_or_insert_with(HashMap::new)
            .get(&id)
            .filter(|(v, _)| *v == reg.version())
            .and_then(|(_, any)| any.downcast_ref::<T>())
    };
    if let Some(found) = hit(&mut CACHE.lock().unwrap_or_else(|e| e.into_inner())) {
        return found;
    }
    // Built without holding the lock, so builders can use other catalogues.
    let built = build(reg);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = hit(&mut cache) {
        return found;
    }
    let built: &'static T = Box::leak(Box::new(built));
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.get(&id).is_none_or(|(v,_)| *v < reg.version()) {
        cache.insert(id, (reg.version(), built));
    }
    built
}

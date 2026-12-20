//! Content packs for OCULUM.
//!
//! Everything a reader sees (names, descriptions, notes, rails, explore chains, tours) and every
//! asset a view needs (meshes, volumes, shaders) is *content*. Code keeps the behaviour and the
//! typed keys it branches on; content lives in packs:
//!
//! ```text
//! apps/web/packs/<id>/pack.json        header + typed sections ("eye_structures": [...], ...)
//! apps/web/packs/<id>/text/<lang>.json flat map of text keys to prose
//! ```
//!
//! A field written `"@eye.sclera.name"` is a [`Text`] reference into the text tables; any other
//! string is literal. Each kind of item implements [`Content`], which names its section, and
//! [`catalogue`] merges that section across all loaded packs into a typed, indexed
//! [`Catalogue`]. The [`Registry`] is an immutable snapshot: [`install`] adds a pack (for
//! example one downloaded after boot) by publishing a new version, and catalogues rebuild on
//! their next use.
//!
//! The crate depends on serde only, so the app, tests and offline tools share one schema.

mod catalogue;
mod key;
mod pack;
mod registry;
mod text;
#[cfg(test)]
mod tests;

pub use catalogue::{Catalogue, Content, catalogue, derive};
pub use key::Key;
pub use pack::{FileRef, Header, Licence, PackSource, SCHEMA};
pub use registry::{ContentError, Registry, install, registry};
pub use text::{Locale, Text, TextTable};

/// Resolves a text reference held in a catalogue against the current registry.
pub fn tr(t: &'static Text) -> &'static str {
    registry().text(t)
}

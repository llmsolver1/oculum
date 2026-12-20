//! Nested slices for the domain records built inside `oculum_content::derive`. Like the
//! enclosing table, these stay valid for readers holding an older registry version.

use oculum_content::{Registry, Text};

pub(crate) fn slice<T>(items: impl IntoIterator<Item = T>) -> &'static [T] {
    items.into_iter().collect::<Vec<_>>().leak()
}

pub(crate) fn texts(reg: &'static Registry, items: &'static [Text]) -> &'static [&'static str] {
    slice(items.iter().map(|t| reg.text(t)))
}

pub(crate) fn keys(items: &'static [String]) -> &'static [&'static str] {
    slice(items.iter().map(String::as_str))
}

#[cfg(test)]
pub(crate) fn check_section<T: oculum_content::Content>(expected: &[&str]) {
    let items = oculum_content::catalogue::<T>();
    assert!(items.errors().is_empty(), "{:?}", items.errors());
    assert_eq!(items.iter().map(T::key).collect::<Vec<_>>(), expected, "{}", T::SECTION);
}

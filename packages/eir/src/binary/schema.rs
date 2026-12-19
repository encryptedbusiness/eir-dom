//! Client-shared schema vocabulary used by the binary codec.
//!
//! These tags and node opcodes are compiled into the EIR library on both the
//! encoder and decoder side, so they cost zero bytes on the wire.

/// Built-in HTML tag vocabulary shared with the content contract. Known tags
/// are encoded as a 5-bit element tag code; anything else uses an escaped
/// string reference.
pub(crate) const BUILTIN_TAGS: &[&str] = &[
    "html", "body", "div", "p", "span", "a", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li",
    "section", "article", "header", "footer", "main", "nav", "aside", "strong", "em", "b", "i",
    "br", "img", "table", "tr", "td",
];

/// Escape code for element tags outside [`BUILTIN_TAGS`].
pub(crate) const BUILTIN_TAG_ESCAPE: u64 = 31;

/// Returns the compact built-in code for a tag, if it is part of the shared
/// vocabulary.
pub(crate) fn builtin_tag_code(tag: &str) -> Option<u64> {
    BUILTIN_TAGS
        .iter()
        .position(|candidate| *candidate == tag)
        .map(|index| index as u64)
}

/// Resolves a built-in tag code back to its tag name.
pub(crate) fn builtin_tag_name(code: u64) -> Option<&'static str> {
    usize::try_from(code)
        .ok()
        .and_then(|index| BUILTIN_TAGS.get(index).copied())
}

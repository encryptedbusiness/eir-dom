//! CommonMark in, fragment layout out.
//!
//! Chat messages stay CommonMark. [`Typesetter`] walks the parser events once
//! and lays each block out with Parley, producing the fragment page the client
//! painter already consumes. [`append_markdown`] is the single-document twin:
//! it appends real element nodes to a Blitz document for callers that already
//! own one. Neither path builds an HTML string or runs `html5ever`.
//!
//! Style is the closed chat set, not a cascade: 14 px Inter, 1.5 line height,
//! semibold bold, italic, strike, a mono code face, a quote bar and 16 px of
//! indent per list level.

mod dom;
pub mod page;
pub mod parse;
pub mod typeset;

pub use dom::append_markdown;
pub use page::{Edges, HitKind, HitRegion, Page, PageBox, PageRun};
pub use parse::{Block, Inline, parse};
pub use typeset::{Palette, Typesetter};

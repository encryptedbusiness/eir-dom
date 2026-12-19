//! Encryb Intermediate Representation (EIR).
//!
//! EIR is an immutable, reflowable compiled document model. This crate owns
//! the document model, its canonical binary codec, canonical JSON mirror,
//! HTML/CSS compiler, reflow layout/text engine, and custom-widget layout.
//!
//! The crate intentionally has no dependency on `blitz-*` crates or `stylo`.

#![forbid(unsafe_code)]

#[macro_use]
mod macros;

pub mod binary;
pub mod compiler;
mod error;
pub(crate) mod json;
pub mod layout;
pub mod model;

pub use binary::{FORMAT_VERSION, MAGIC};
pub use compiler::{
    CompileError, CompileHost, CompileOptions, CompileReport, DefaultCompileHost, USER_AGENT_CSS,
    compile, compile_report, compile_report_with_options,
};
pub use error::{DecodeError, EncodeError, JsonError, ValidationError};
pub use layout::{
    AccessibilityEntry, FontFace, Fragment, FragmentBackground, FragmentBox, FragmentBoxKind,
    FragmentRect, FragmentViewport, GalleryItemLayout, Glyph, GlyphRun, HitRegion, HitTarget,
    ImageLayout, LayoutError, LayoutOptions, PaintOp, TableCellLayout, TextLayout, TextLine,
    WidgetLayout, layout,
};
pub use model::*;

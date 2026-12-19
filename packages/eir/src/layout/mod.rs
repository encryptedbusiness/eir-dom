//! Reflow layout and text engine (Phase 3) and custom-widget layout (Phase 4).
//!
//! [`layout`] evaluates compiled conditions, resolves style constraints against
//! the supplied [`LayoutOptions`], performs box layout with Taffy, shapes and
//! breaks text (with host-provided fonts through Parley when supplied, or a
//! deterministic metric fallback otherwise), lays out built-in custom widgets,
//! and returns a deterministic [`Fragment`] paint snapshot.

mod accessibility;
mod condition;
mod fragment;
mod image;
mod inline;
mod options;
mod style;
mod taffy;
mod tree;
mod units;
mod widgets;

pub use fragment::{
    AccessibilityEntry, Fragment, FragmentBackground, FragmentBox, FragmentBoxKind, FragmentRect,
    FragmentViewport, GalleryItemLayout, Glyph, GlyphRun, HitRegion, HitTarget, ImageLayout,
    PaintOp, TableCellLayout, TextLayout, TextLine, WidgetLayout,
};
pub use options::{FontFace, LayoutError, LayoutOptions};

use crate::model::EirDocument;
use units::LayoutEnv;

/// Lays out an immutable compiled document for the supplied inputs.
///
/// Container queries are evaluated iteratively: the first pass evaluates
/// container conditions without previous sizes (so container queries match
/// nothing), records container content-box sizes, and subsequent passes
/// re-evaluate against the previous pass's sizes until they stabilize or
/// [`LayoutOptions::max_container_iterations`] is reached.
pub fn layout(document: &EirDocument, options: &LayoutOptions) -> Result<Fragment, LayoutError> {
    options::validate_options(options)?;
    document
        .validate()
        .map_err(|error| LayoutError::LayoutFailed(format!("invalid document: {error}")))?;

    let env = LayoutEnv::new(options);
    let mut flat = tree::flatten_document(document);
    let mut previous_container_sizes: Vec<Option<(f32, f32)>> = vec![None; flat.len()];
    let mut engine = taffy::Engine::new(env, &flat);

    let max_iterations = options.max_container_iterations.max(1) as usize;
    for _ in 0..max_iterations {
        style::resolve_styles(&mut flat, &env, &previous_container_sizes);
        engine.reset_boxes(&flat);
        engine.layout(&flat)?;
        let new_sizes = engine.container_sizes.clone();
        let stable = new_sizes == previous_container_sizes;
        previous_container_sizes = new_sizes;
        if stable {
            break;
        }
    }

    let boxes = taffy::fragment_boxes(&engine, &flat);
    let paint = accessibility::build_paint(&boxes, &flat, &env);
    let hit_regions = accessibility::build_hit_regions(&boxes, &flat);
    let accessibility = accessibility::build_accessibility(&boxes, &flat);

    Ok(Fragment {
        viewport: taffy::fragment_viewport(&env),
        boxes,
        paint,
        hit_regions,
        accessibility,
    })
}

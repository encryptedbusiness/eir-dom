//! Length, font-size, and line-height resolution helpers.

use crate::layout::options::LayoutOptions;
use crate::model::{Fixed256, Length, LineHeight};

/// Immutable layout environment derived from [`LayoutOptions`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayoutEnv<'a> {
    pub options: &'a LayoutOptions,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub zoom: f32,
    pub font_scale: f32,
}

impl<'a> LayoutEnv<'a> {
    pub(crate) fn new(options: &'a LayoutOptions) -> Self {
        Self {
            options,
            viewport_width: options.viewport_width,
            viewport_height: options.viewport_height,
            zoom: options.zoom,
            font_scale: options.font_scale,
        }
    }

    /// Initial font size used at the root / initial containing block.
    pub(crate) fn initial_font_size(&self) -> f32 {
        16.0 * self.zoom * self.font_scale
    }

    pub(crate) fn viewport_unit(&self, length: Length) -> Option<f32> {
        match length {
            Length::Vw(value) => Some(self.viewport_width * value.to_number() / 100.0),
            Length::Vh(value) => Some(self.viewport_height * value.to_number() / 100.0),
            Length::Vmin(value) => {
                Some(self.viewport_width.min(self.viewport_height) * value.to_number() / 100.0)
            }
            Length::Vmax(value) => {
                Some(self.viewport_width.max(self.viewport_height) * value.to_number() / 100.0)
            }
            _ => None,
        }
    }
}

/// Resolved font metrics for a node used when resolving font-relative lengths.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UnitContext {
    /// Computed font size of the node (already includes zoom and font scale).
    pub font_size: f32,
    /// Computed font size of the root node (already includes zoom and font scale).
    pub root_font_size: f32,
}

impl UnitContext {
    pub(crate) fn new(font_size: f32, root_font_size: f32) -> Self {
        Self {
            font_size,
            root_font_size,
        }
    }
}

/// Resolves a CSS length against a percentage base.
///
/// Percentages are stored as CSS number × 256 (`50%` = `12800`).
pub(crate) fn resolve_length(
    env: &LayoutEnv<'_>,
    ctx: UnitContext,
    length: Length,
    percent_base: f32,
) -> f32 {
    let resolved = match length {
        Length::Px(value) => value.to_number() * env.zoom,
        Length::Percent(value) => value.to_number() / 100.0 * percent_base,
        Length::Em(value) => value.to_number() * ctx.font_size,
        Length::Rem(value) => value.to_number() * ctx.root_font_size,
        Length::Ch(value) => value.to_number() * 0.5 * ctx.font_size,
        Length::Vw(_) | Length::Vh(_) | Length::Vmin(_) | Length::Vmax(_) => {
            env.viewport_unit(length).unwrap_or(0.0) * env.zoom
        }
    };
    if resolved.is_finite() { resolved } else { 0.0 }
}

/// Percentages for Taffy are represented as a fraction in `0.0..=1.0`.
pub(crate) fn percent_fraction(value: Fixed256) -> f32 {
    value.raw() as f32 / 25_600.0
}

/// Computes a node's font size from its declared length and its parent context.
///
/// Inherited font sizes are detected by raw equality with the parent's declared
/// font size: the compiler copies inherited declarations into descendant
/// styles, so an `em` value that merely repeats the parent's raw value must use
/// the parent's already-computed size rather than compounding again.
pub(crate) fn compute_font_size(
    env: &LayoutEnv<'_>,
    declared: Length,
    parent_declared: Option<Length>,
    parent_computed: Option<f32>,
    root_computed: Option<f32>,
) -> f32 {
    if let (Some(parent_declared), Some(parent_computed)) = (parent_declared, parent_computed)
        && declared == parent_declared
    {
        return parent_computed;
    }

    let initial = env.initial_font_size();
    let parent = parent_computed.unwrap_or(initial);
    let root = root_computed.unwrap_or(initial);

    let resolved = match declared {
        Length::Px(value) => value.to_number() * env.zoom * env.font_scale,
        Length::Percent(value) => value.to_number() / 100.0 * parent,
        Length::Em(value) => value.to_number() * parent,
        Length::Rem(value) => value.to_number() * root,
        Length::Ch(value) => value.to_number() * 0.5 * parent,
        Length::Vw(_) | Length::Vh(_) | Length::Vmin(_) | Length::Vmax(_) => {
            env.viewport_unit(declared).unwrap_or(0.0) * env.zoom * env.font_scale
        }
    };
    if resolved.is_finite() && resolved > 0.0 {
        resolved
    } else {
        initial
    }
}

/// Resolves a `line-height` value for a node with computed font size.
pub(crate) fn resolve_line_height(
    env: &LayoutEnv<'_>,
    ctx: UnitContext,
    line_height: LineHeight,
) -> f32 {
    let resolved = match line_height {
        LineHeight::Normal => 1.2 * ctx.font_size,
        LineHeight::Number(value) => value.to_number() * ctx.font_size,
        LineHeight::Length(length) => resolve_length(env, ctx, length, ctx.font_size),
    };
    if resolved.is_finite() && resolved >= 0.0 {
        resolved
    } else {
        1.2 * ctx.font_size
    }
}

/// Clamps a finite f32 into the `Fixed256` range and quantizes it.
pub(crate) fn quantize_px(value: f32) -> Fixed256 {
    if !value.is_finite() {
        return Fixed256::ZERO;
    }
    let max = i32::MAX as f32 / 256.0;
    let min = i32::MIN as f32 / 256.0;
    Fixed256::from_px(value.clamp(min, max))
}

/// Quantizes an f32 CSS number into `Fixed256`.
pub(crate) fn quantize_number(value: f32) -> Fixed256 {
    if !value.is_finite() {
        return Fixed256::ZERO;
    }
    let max = i32::MAX as f32 / 256.0;
    let min = i32::MIN as f32 / 256.0;
    Fixed256::from_number(value.clamp(min, max))
}

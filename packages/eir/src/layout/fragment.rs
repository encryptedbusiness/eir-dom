//! Layout result types: the reflowable `Fragment` paint snapshot.
//!
//! A `Fragment` is deterministic and serializable to canonical JSON: every
//! geometry value is quantized with [`Fixed256`] and no floating point values
//! appear in the serialized form.

use serde::{Deserialize, Serialize};

use crate::error::JsonError;
use crate::model::{
    BackgroundRepeat, BackgroundSize, BorderStyle, Color, Control, Corners, Edges, Fixed256,
    FontStyle, ImageRendering, MediaType, ObjectFit, Position2D, Size2D, TextAlign,
};

/// Result of laying out an [`crate::EirDocument`] for a concrete set of inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fragment {
    pub viewport: FragmentViewport,
    /// One box per EIR node, in preorder document order.
    pub boxes: Vec<FragmentBox>,
    /// Paint commands in deterministic back-to-front order.
    pub paint: Vec<PaintOp>,
    /// Geometry-dependent hit regions derived from semantic metadata and
    /// custom-widget item links.
    pub hit_regions: Vec<HitRegion>,
    /// Accessibility entries derived from node metadata, content, and widget
    /// payloads.
    pub accessibility: Vec<AccessibilityEntry>,
}

impl Fragment {
    /// Serializes compact canonical fragment JSON.
    pub fn to_json(&self) -> Result<String, JsonError> {
        serde_json::to_string(self).map_err(JsonError::Serialize)
    }

    /// Serializes pretty-printed fragment JSON for debugging.
    pub fn to_json_pretty(&self) -> Result<String, JsonError> {
        serde_json::to_string_pretty(self).map_err(JsonError::Serialize)
    }

    /// Parses fragment JSON.
    pub fn from_json(json: &str) -> Result<Self, JsonError> {
        serde_json::from_str(json).map_err(JsonError::Parse)
    }
}

/// Resolved layout inputs recorded on the fragment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragmentViewport {
    pub width: Fixed256,
    pub height: Fixed256,
    pub device_pixel_ratio: Fixed256,
    pub zoom: Fixed256,
    pub font_scale: Fixed256,
    pub media_type: MediaType,
}

/// A rectangle in fragment coordinates (CSS px quantized to 1/256 px).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragmentRect {
    pub x: Fixed256,
    pub y: Fixed256,
    pub width: Fixed256,
    pub height: Fixed256,
}

impl FragmentRect {
    pub const ZERO: Self = Self {
        x: Fixed256::ZERO,
        y: Fixed256::ZERO,
        width: Fixed256::ZERO,
        height: Fixed256::ZERO,
    };

    pub(crate) fn from_f32(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x: Fixed256::from_px(finite_or_zero(x)),
            y: Fixed256::from_px(finite_or_zero(y)),
            width: Fixed256::from_px(finite_or_zero(width).max(0.0)),
            height: Fixed256::from_px(finite_or_zero(height).max(0.0)),
        }
    }

    pub(crate) fn right(self) -> f32 {
        self.x.to_px() + self.width.to_px()
    }

    pub(crate) fn bottom(self) -> f32 {
        self.y.to_px() + self.height.to_px()
    }

    pub(crate) fn is_empty(self) -> bool {
        self.width.raw() <= 0 || self.height.raw() <= 0
    }

    pub(crate) fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x = self.x.to_px().min(other.x.to_px());
        let y = self.y.to_px().min(other.y.to_px());
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self::from_f32(x, y, right - x, bottom - y)
    }
}

pub(crate) fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// Node kind reflected on a fragment box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FragmentBoxKind {
    Element,
    Text,
    Image,
    Custom,
}

/// Resolved background information for a box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragmentBackground {
    pub color: Color,
    pub image: Option<String>,
    pub repeat: BackgroundRepeat,
    pub position: Position2D,
    pub size: BackgroundSize,
}

/// Resolved geometry and content for one EIR node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragmentBox {
    /// Preorder node index in the source EIR document (root is `0`).
    pub node: u32,
    pub kind: FragmentBoxKind,
    pub border_rect: FragmentRect,
    pub content_rect: FragmentRect,
    pub visible: bool,
    pub opacity: Fixed256,
    pub background: FragmentBackground,
    pub text: Option<TextLayout>,
    pub image: Option<ImageLayout>,
    pub widget: Option<WidgetLayout>,
}

/// Lined text belonging to one text leaf node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextLayout {
    /// Text after text-transform and whitespace processing.
    pub text: String,
    pub lines: Vec<TextLine>,
}

/// A contiguous visual line segment of one text node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextLine {
    pub x: Fixed256,
    pub y: Fixed256,
    pub width: Fixed256,
    pub height: Fixed256,
    pub baseline: Fixed256,
    pub runs: Vec<GlyphRun>,
}

/// A run of glyphs sharing one style and baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlyphRun {
    /// Absolute x origin of the run within the fragment.
    pub x: Fixed256,
    /// Absolute top of the line box.
    pub y: Fixed256,
    /// Absolute baseline y.
    pub baseline: Fixed256,
    pub font_size: Fixed256,
    pub color: Color,
    pub weight: u16,
    pub style: FontStyle,
    pub underline: bool,
    pub strikethrough: bool,
    pub glyphs: Vec<Glyph>,
}

/// One positioned glyph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glyph {
    pub glyph_id: u32,
    /// Absolute glyph origin x.
    pub x: Fixed256,
    /// Absolute glyph origin y (the baseline).
    pub y: Fixed256,
    pub advance: Fixed256,
}

/// Resolved image placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageLayout {
    pub source: String,
    pub alt: String,
    /// Natural image size in layout px (intrinsic size scaled by zoom), when known.
    pub intrinsic_size: Option<Size2D>,
    /// Destination rectangle inside the image box content box.
    pub dest: FragmentRect,
    pub fit: ObjectFit,
    pub position: Position2D,
    pub rendering: ImageRendering,
    /// Portion of the source image sampled, in source pixels.
    pub source_crop: FragmentRect,
}

/// Custom-widget layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WidgetLayout {
    Gallery {
        columns: u16,
        gap: Fixed256,
        items: Vec<GalleryItemLayout>,
    },
    Table {
        column_widths: Vec<Fixed256>,
        row_heights: Vec<Fixed256>,
        header_row_count: u16,
        cells: Vec<TableCellLayout>,
    },
    Fallback {
        type_id: String,
        schema_version: u32,
        accessible_text: String,
        description: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryItemLayout {
    pub index: u32,
    pub rect: FragmentRect,
    pub image: ImageLayout,
    pub caption: Option<TextLayout>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableCellLayout {
    pub row: u32,
    pub column: u32,
    pub row_span: u16,
    pub column_span: u16,
    pub header: bool,
    pub align: TextAlign,
    pub rect: FragmentRect,
    pub text: TextLayout,
}

/// A paint command referencing either a node box or explicit geometry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaintOp {
    Fill {
        node: u32,
        rect: FragmentRect,
        color: Color,
        radius: Corners<Fixed256>,
    },
    Border {
        node: u32,
        rect: FragmentRect,
        widths: Edges<Fixed256>,
        colors: Edges<Color>,
        styles: Edges<BorderStyle>,
        radius: Corners<Fixed256>,
    },
    Text {
        node: u32,
    },
    Image {
        node: u32,
    },
    Widget {
        node: u32,
    },
}

/// A geometry-dependent interaction target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HitRegion {
    pub node: u32,
    pub rect: FragmentRect,
    pub target: HitTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HitTarget {
    Link { href: String },
    Control { control: Control },
    WidgetItem { item: u32, href: Option<String> },
}

/// One accessibility entry. Synthetic entries derived from custom-widget
/// payload items carry an `id` while referencing the owning custom node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessibilityEntry {
    pub node: u32,
    pub id: Option<String>,
    pub role: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub hidden: bool,
    pub rect: FragmentRect,
    pub text: Option<String>,
}

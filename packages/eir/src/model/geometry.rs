//! Geometry, lengths, and color types shared by the document model.

use serde::{Deserialize, Serialize};

/// Signed fixed-point value with 1/256 unit precision.
///
/// Lengths and quantized geometry use this type. The JSON mirror encodes the
/// raw integer (for example `256` is `1.0px`, `12800` is `50%`).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Fixed256(pub i32);

impl Fixed256 {
    /// Zero.
    pub const ZERO: Self = Self(0);
    /// One whole unit (`1.0`, or `1px` in px contexts).
    pub const ONE: Self = Self(256);

    pub const fn new(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i32 {
        self.0
    }

    /// Quantizes a CSS number (`1.0` becomes `256`) with round-to-nearest.
    pub fn from_number(value: f32) -> Self {
        Self((value * 256.0).round() as i32)
    }

    /// Quantizes a CSS px value (`1.0` becomes `256`).
    pub fn from_px(px: f32) -> Self {
        Self::from_number(px)
    }

    /// Quantizes a whole px value without floating point.
    pub fn from_whole_px(px: i32) -> Self {
        Self(px.saturating_mul(256))
    }

    /// Converts back to a floating-point number.
    pub fn to_number(self) -> f32 {
        self.0 as f32 / 256.0
    }

    /// Converts back to floating-point px.
    pub fn to_px(self) -> f32 {
        self.to_number()
    }
}

/// A CSS length in the compiled model.
///
/// Percentages, font-relative lengths, and viewport units are retained as
/// constraints and evaluated against layout inputs at reflow time. Their raw
/// values use [`Fixed256`], e.g. `100%` is `Length::Percent(Fixed256(25600))`
/// and `50vw` is `Length::Vw(Fixed256(12800))`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Length {
    Px(Fixed256),
    Percent(Fixed256),
    Em(Fixed256),
    Rem(Fixed256),
    Ch(Fixed256),
    Vw(Fixed256),
    Vh(Fixed256),
    Vmin(Fixed256),
    Vmax(Fixed256),
}

impl Length {
    pub const fn px_fixed(px: Fixed256) -> Self {
        Self::Px(px)
    }

    pub fn px(px: f32) -> Self {
        Self::Px(Fixed256::from_px(px))
    }

    pub fn percent(percent: f32) -> Self {
        Self::Percent(Fixed256::from_number(percent))
    }

    pub const fn zero() -> Self {
        Self::Px(Fixed256::ZERO)
    }
}

impl Default for Length {
    fn default() -> Self {
        Self::zero()
    }
}

/// A width/height/inset value, either `auto` or a [`Length`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Dimension {
    #[default]
    Auto,
    Length(Length),
}

impl Dimension {
    pub const fn length(length: Length) -> Self {
        Self::Length(length)
    }

    pub const fn px_fixed(px: Fixed256) -> Self {
        Self::Length(Length::px_fixed(px))
    }
}

/// Four-sided edge values in CSS order: top, right, bottom, left.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edges<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T> Edges<T> {
    pub const fn new(top: T, right: T, bottom: T, left: T) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub fn splat(value: T) -> Self
    where
        T: Clone,
    {
        Self {
            top: value.clone(),
            right: value.clone(),
            bottom: value.clone(),
            left: value,
        }
    }
}

impl<T: Default> Default for Edges<T> {
    fn default() -> Self {
        Self {
            top: T::default(),
            right: T::default(),
            bottom: T::default(),
            left: T::default(),
        }
    }
}

/// Four corner values: top-left, top-right, bottom-right, bottom-left.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corners<T> {
    pub top_left: T,
    pub top_right: T,
    pub bottom_right: T,
    pub bottom_left: T,
}

impl<T> Corners<T> {
    pub const fn new(top_left: T, top_right: T, bottom_right: T, bottom_left: T) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    pub fn splat(value: T) -> Self
    where
        T: Clone,
    {
        Self {
            top_left: value.clone(),
            top_right: value.clone(),
            bottom_right: value.clone(),
            bottom_left: value,
        }
    }
}

impl<T: Default> Default for Corners<T> {
    fn default() -> Self {
        Self {
            top_left: T::default(),
            top_right: T::default(),
            bottom_right: T::default(),
            bottom_left: T::default(),
        }
    }
}

/// Straight sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::TRANSPARENT
    }
}

/// A font weight in the CSS `1..=1000` range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FontWeight(pub u16);

impl FontWeight {
    pub const NORMAL: Self = Self(400);
    pub const BOLD: Self = Self(700);
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// A 2D position expressed as vertical/horizontal [`Length`] components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position2D {
    pub x: Length,
    pub y: Length,
}

impl Position2D {
    pub const fn center() -> Self {
        Self {
            x: Length::Percent(Fixed256::new(12_800)),
            y: Length::Percent(Fixed256::new(12_800)),
        }
    }
}

impl Default for Position2D {
    fn default() -> Self {
        Self::center()
    }
}

/// A pair of quantized pixel dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size2D {
    pub width: Fixed256,
    pub height: Fixed256,
}

impl Size2D {
    pub const fn new(width: Fixed256, height: Fixed256) -> Self {
        Self { width, height }
    }
}

/// An intrinsic aspect ratio (`width:height`). Both sides must be non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AspectRatio {
    pub width: u32,
    pub height: u32,
}

impl AspectRatio {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

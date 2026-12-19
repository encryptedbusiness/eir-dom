//! Image leaf content. EIR stores references and intrinsic metadata only; it
//! never fetches image bytes.

use serde::{Deserialize, Serialize};

use super::geometry::{Position2D, Size2D};

fieldless_enum! {
    pub enum ObjectFit {
        Fill,
        Contain,
        Cover,
        None,
        ScaleDown,
    }
}

fieldless_enum! {
    pub enum ImageRendering {
        Auto,
        Smooth,
        HighQuality,
        Pixelated,
        CrispEdges,
    }
}

/// A compiled image leaf. `source` is an opaque resource reference resolved by
/// the host; `intrinsic_size` may have been resolved through the host image
/// lookup at compile time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageNode {
    pub source: String,
    pub alt: String,
    pub intrinsic_size: Option<Size2D>,
    pub object_fit: ObjectFit,
    pub object_position: Position2D,
    pub image_rendering: ImageRendering,
}

impl ImageNode {
    pub fn new(source: impl Into<String>, alt: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            alt: alt.into(),
            intrinsic_size: None,
            object_fit: ObjectFit::Fill,
            object_position: Position2D::center(),
            image_rendering: ImageRendering::Auto,
        }
    }
}

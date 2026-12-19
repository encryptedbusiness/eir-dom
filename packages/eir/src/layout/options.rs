//! Layout inputs and options.

use crate::model::{MediaType, PreferredColorScheme, ReducedMotionPreference};

/// A host-provided font face registered with the text engine for layout.
///
/// The bytes must be a valid OpenType/TrueType font collection. EIR never
/// downloads fonts; hosts pass the faces deterministically so shaping does not
/// depend on system fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFace {
    /// CSS family name this face is registered under.
    pub family: String,
    /// Raw font file bytes.
    pub data: Vec<u8>,
}

impl FontFace {
    pub fn new(family: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        Self {
            family: family.into(),
            data: data.into(),
        }
    }
}

/// Inputs that control reflow.
///
/// The same immutable document can be laid out repeatedly with different
/// options; no recompilation or re-encoding is involved.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// Viewport width in CSS px.
    pub viewport_width: f32,
    /// Viewport height in CSS px.
    pub viewport_height: f32,
    /// Device pixel ratio used for `resolution` media features.
    pub device_pixel_ratio: f32,
    /// Page zoom multiplier applied to resolved absolute lengths.
    pub zoom: f32,
    /// User font-size preference multiplier applied to computed font sizes.
    pub font_scale: f32,
    /// Active media type.
    pub media_type: MediaType,
    /// Preferred color scheme for `prefers-color-scheme`.
    pub prefers_color_scheme: PreferredColorScheme,
    /// Reduced-motion preference for `prefers-reduced-motion`.
    pub prefers_reduced_motion: ReducedMotionPreference,
    /// Host font faces available to the text engine. When empty, a
    /// deterministic metric fallback is used so layout never depends on
    /// installed system fonts.
    pub fonts: Vec<FontFace>,
    /// Maximum number of container-query relayout iterations.
    pub max_container_iterations: u8,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            viewport_width: 1024.0,
            viewport_height: 768.0,
            device_pixel_ratio: 1.0,
            zoom: 1.0,
            font_scale: 1.0,
            media_type: MediaType::Screen,
            prefers_color_scheme: PreferredColorScheme::NoPreference,
            prefers_reduced_motion: ReducedMotionPreference::NoPreference,
            fonts: Vec::new(),
            max_container_iterations: 8,
        }
    }
}

impl LayoutOptions {
    pub fn with_viewport(mut self, width: f32, height: f32) -> Self {
        self.viewport_width = width;
        self.viewport_height = height;
        self
    }

    pub fn with_fonts(mut self, fonts: Vec<FontFace>) -> Self {
        self.fonts = fonts;
        self
    }
}

/// Errors that prevent a layout pass from running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// Viewport or option values are not finite or are outside valid bounds.
    InvalidOptions(String),
    /// Taffy failed to construct or compute the box tree.
    LayoutFailed(String),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidOptions(message) => write!(f, "invalid layout options: {message}"),
            Self::LayoutFailed(message) => write!(f, "layout failed: {message}"),
        }
    }
}

impl std::error::Error for LayoutError {}

pub(crate) fn validate_options(options: &LayoutOptions) -> Result<(), LayoutError> {
    let finite_positive = [
        ("viewport_width", options.viewport_width),
        ("viewport_height", options.viewport_height),
        ("device_pixel_ratio", options.device_pixel_ratio),
        ("zoom", options.zoom),
        ("font_scale", options.font_scale),
    ];
    for (name, value) in finite_positive {
        if !value.is_finite() || value <= 0.0 {
            return Err(LayoutError::InvalidOptions(format!(
                "{name} must be a finite positive number"
            )));
        }
    }
    for (i, face) in options.fonts.iter().enumerate() {
        if face.data.is_empty() {
            return Err(LayoutError::InvalidOptions(format!(
                "font face {i} has no data"
            )));
        }
    }
    Ok(())
}

//! The fragment page this crate emits.
//!
//! The field names and shapes match the client's `Fragment` JSON exactly, so a
//! consumer deserializes this page into its own type without a mapping step.
//! Coordinates are CSS pixels from the top-left of the page.

use serde::{Deserialize, Serialize};

/// One finished message layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub background: Option<[u8; 4]>,
    pub boxes: Vec<PageBox>,
    pub runs: Vec<PageRun>,
    #[serde(default)]
    pub images: Vec<serde_json::Value>,
    #[serde(default)]
    pub controls: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<HitRegion>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub background: Option<[u8; 4]>,
    pub border: Edges,
    pub border_color: Option<[u8; 4]>,
    pub radius: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageRun {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub text: String,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    pub color: [u8; 4],
    pub family: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HitRegion {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub kind: HitKind,
    pub order: u32,
}

impl HitRegion {
    pub fn link(x: f32, y: f32, width: f32, height: f32, href: &str) -> Self {
        Self {
            x,
            y,
            width,
            height,
            kind: HitKind::Link {
                href: href.to_string(),
            },
            order: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitKind {
    Link { href: String },
}

fn is_false(value: &bool) -> bool {
    !*value
}

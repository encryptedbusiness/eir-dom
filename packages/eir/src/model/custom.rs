//! Typed, versioned custom widget nodes.
//!
//! On the wire every custom widget is an envelope of `(type_id, schema_version,
//! payload bytes, fallback)`. Known `(type_id, schema_version)` pairs decode
//! into typed payloads; unknown pairs preserve the raw payload bytes and use the
//! layout-participating fallback. See `docs/custom-components.md` in this
//! package.

use serde::{Deserialize, Serialize};

use super::geometry::{AspectRatio, Fixed256, Length};
use super::image::ImageNode;
use super::style::TextAlign;

/// Stable type ID for the built-in gallery widget.
pub const GALLERY_TYPE_ID: &str = "encryb.gallery";
/// Current schema version for the built-in gallery widget payload.
pub const GALLERY_SCHEMA_VERSION: u32 = 1;
/// Stable type ID for the built-in table widget.
pub const TABLE_TYPE_ID: &str = "encryb.table";
/// Current schema version for the built-in table widget payload.
pub const TABLE_SCHEMA_VERSION: u32 = 1;

/// Layout-participating fallback used when a consumer or the EIR engine does
/// not know a custom widget type or schema version.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomFallback {
    /// Accessible text announced for the placeholder.
    pub accessible_text: String,
    pub description: Option<String>,
    /// Reserved width in px when the node's style does not resolve one.
    pub reserved_width: Option<Fixed256>,
    /// Reserved height in px when the node's style does not resolve one.
    pub reserved_height: Option<Fixed256>,
    /// Reserved aspect ratio when one dimension is auto.
    pub aspect_ratio: Option<AspectRatio>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryItem {
    pub image: ImageNode,
    pub caption: Option<String>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableColumn {
    pub header: String,
    pub width: Option<Length>,
    pub align: TextAlign,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableCell {
    pub text: String,
    pub colspan: u16,
    pub rowspan: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
}

/// The typed payload carried by a custom widget envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WidgetPayload {
    Gallery {
        columns: u16,
        gap: Length,
        items: Vec<GalleryItem>,
    },
    Table {
        columns: Vec<TableColumn>,
        rows: Vec<TableRow>,
        header_row_count: u16,
    },
    Opaque {
        #[serde(with = "crate::json::hex_bytes")]
        bytes: Vec<u8>,
    },
}

/// A typed, versioned custom layout node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomWidget {
    pub type_id: String,
    pub schema_version: u32,
    pub payload: WidgetPayload,
    pub fallback: CustomFallback,
}

//! The root EIR document type and model validation.

use serde::{Deserialize, Serialize};

use super::condition::ConditionalStyle;
use super::custom::{
    CustomWidget, GALLERY_SCHEMA_VERSION, GALLERY_TYPE_ID, TABLE_SCHEMA_VERSION, TABLE_TYPE_ID,
    WidgetPayload,
};
use super::geometry::AspectRatio;
use super::meta::DocumentMetadata;
use super::node::{Node, NodeKind};
use super::style::{Style, StyleProperty};
use crate::error::{DecodeError, EncodeError, JsonError, ValidationError};

/// An immutable, reflowable compiled document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EirDocument {
    pub metadata: DocumentMetadata,
    pub root: Node,
}

impl EirDocument {
    /// Validates structural invariants before encoding or after decoding.
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_node(&self.root)
    }

    /// Encodes the document into canonical EIR binary.
    pub fn encode(&self) -> Result<Vec<u8>, EncodeError> {
        crate::binary::encode(self)
    }

    /// Decodes canonical EIR binary.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        crate::binary::decode(bytes)
    }

    /// Serializes the canonical EIR JSON mirror.
    pub fn to_json(&self) -> Result<String, JsonError> {
        crate::json::to_json(self)
    }

    /// Parses canonical EIR JSON.
    pub fn from_json(json: &str) -> Result<Self, JsonError> {
        crate::json::from_json(json)
    }

    /// Serializes pretty-printed EIR JSON for human debugging.
    pub fn to_json_pretty(&self) -> Result<String, JsonError> {
        crate::json::to_json_pretty(self)
    }
}

fn validate_node(node: &Node) -> Result<(), ValidationError> {
    validate_style(&node.style)?;
    for conditional in &node.conditional_styles {
        validate_conditional(conditional)?;
    }
    match &node.kind {
        NodeKind::Element(element) => {
            for child in &element.children {
                validate_node(child)?;
            }
        }
        NodeKind::Text(_) | NodeKind::Image(_) => {}
        NodeKind::Custom(widget) => validate_custom_widget(widget)?,
    }
    Ok(())
}

fn validate_style(style: &Style) -> Result<(), ValidationError> {
    if !(0..=256).contains(&style.opacity.raw()) {
        return Err(ValidationError::InvalidOpacity(style.opacity.raw()));
    }
    if let Some(ratio) = style.aspect_ratio {
        validate_aspect_ratio(ratio)?;
    }
    Ok(())
}

fn validate_conditional(conditional: &ConditionalStyle) -> Result<(), ValidationError> {
    for declaration in &conditional.declarations {
        if let StyleProperty::AspectRatio(Some(ratio)) = declaration {
            validate_aspect_ratio(*ratio)?;
        }
        if let StyleProperty::Opacity(opacity) = declaration
            && !(0..=256).contains(&opacity.raw())
        {
            return Err(ValidationError::InvalidOpacity(opacity.raw()));
        }
    }
    Ok(())
}

fn validate_aspect_ratio(ratio: AspectRatio) -> Result<(), ValidationError> {
    if ratio.width == 0 || ratio.height == 0 {
        return Err(ValidationError::InvalidAspectRatio {
            width: ratio.width,
            height: ratio.height,
        });
    }
    Ok(())
}

fn validate_custom_widget(widget: &CustomWidget) -> Result<(), ValidationError> {
    let known_gallery =
        widget.type_id == GALLERY_TYPE_ID && widget.schema_version == GALLERY_SCHEMA_VERSION;
    let known_table =
        widget.type_id == TABLE_TYPE_ID && widget.schema_version == TABLE_SCHEMA_VERSION;

    match &widget.payload {
        WidgetPayload::Gallery { columns, .. } => {
            if !known_gallery {
                return Err(ValidationError::WidgetPayloadMismatch {
                    type_id: widget.type_id.clone(),
                    schema_version: widget.schema_version,
                });
            }
            if *columns == 0 {
                return Err(ValidationError::InvalidGalleryColumns(*columns));
            }
        }
        WidgetPayload::Table {
            rows,
            header_row_count,
            ..
        } => {
            if !known_table {
                return Err(ValidationError::WidgetPayloadMismatch {
                    type_id: widget.type_id.clone(),
                    schema_version: widget.schema_version,
                });
            }
            if usize::from(*header_row_count) > rows.len() {
                return Err(ValidationError::TableHeaderRowsOutOfRange {
                    header_row_count: *header_row_count,
                    row_count: rows.len(),
                });
            }
            for (row_index, row) in rows.iter().enumerate() {
                for (cell_index, cell) in row.cells.iter().enumerate() {
                    if cell.colspan == 0 || cell.rowspan == 0 {
                        let span = if cell.colspan == 0 {
                            cell.colspan
                        } else {
                            cell.rowspan
                        };
                        return Err(ValidationError::InvalidTableCellSpan {
                            row: row_index,
                            cell: cell_index,
                            span,
                        });
                    }
                }
            }
        }
        WidgetPayload::Opaque { .. } => {
            if known_gallery || known_table {
                return Err(ValidationError::WidgetPayloadMismatch {
                    type_id: widget.type_id.clone(),
                    schema_version: widget.schema_version,
                });
            }
        }
    }
    Ok(())
}

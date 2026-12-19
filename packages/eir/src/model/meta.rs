//! Immutable document metadata, accessibility, and interaction descriptors.
//!
//! Runtime state (carousel position, table drag state, caret/selection, form
//! edits, hover/focus/active) is not stored here; it belongs to the client.

use serde::{Deserialize, Serialize};

use super::style::Direction;

/// Document-level metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentMetadata {
    pub title: Option<String>,
    pub language: Option<String>,
    pub direction: Direction,
}

impl Default for DocumentMetadata {
    fn default() -> Self {
        Self {
            title: None,
            language: None,
            direction: Direction::Ltr,
        }
    }
}

/// Accessibility metadata attached to a node.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accessibility {
    pub role: Option<String>,
    pub label: Option<String>,
    pub description: Option<String>,
    pub hidden: bool,
}

fieldless_enum! {
    pub enum ControlKind {
        Button,
        Submit,
        Reset,
        TextInput,
        TextArea,
        Checkbox,
        Radio,
        Select,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlOption {
    pub label: String,
    pub value: String,
    pub selected: bool,
}

/// Immutable form-control descriptor. The client owns live edits and focus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub kind: ControlKind,
    pub name: Option<String>,
    pub initial_value: Option<String>,
    pub placeholder: Option<String>,
    pub checked: bool,
    pub disabled: bool,
    pub read_only: bool,
    pub required: bool,
    pub options: Vec<ControlOption>,
}

/// A semantic interaction attached to a node. Geometry-dependent hit regions
/// are produced by layout from these descriptors, not stored in EIR itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Interaction {
    Link { href: String },
    Control { control: Control },
}

/// Metadata common to every node.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeMeta {
    pub accessibility: Accessibility,
    pub interaction: Option<Interaction>,
    pub anchor: Option<String>,
}

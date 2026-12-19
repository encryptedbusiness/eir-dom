//! Compiled conditional rules for reflow: media queries, container queries,
//! and style overrides attached to nodes.

use serde::{Deserialize, Serialize};

use super::geometry::{AspectRatio, Fixed256, Length};
use super::style::StyleProperty;

fieldless_enum! {
    pub enum CompareOp {
        Less,
        LessOrEqual,
        Equal,
        GreaterOrEqual,
        Greater,
    }
}

fieldless_enum! {
    pub enum Orientation {
        Portrait,
        Landscape,
    }
}

fieldless_enum! {
    pub enum MediaType {
        Screen,
        Print,
    }
}

fieldless_enum! {
    pub enum PreferredColorScheme {
        Light,
        Dark,
        NoPreference,
    }
}

fieldless_enum! {
    pub enum ReducedMotionPreference {
        NoPreference,
        Reduce,
    }
}

/// A compiled media query. All features are ANDed; use
/// [`Condition::Any`]/[`Condition::Not`] at the condition level for boolean
/// combinations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaQuery {
    pub media_type: Option<MediaType>,
    pub features: Vec<MediaFeature>,
}

/// A width/device feature compiled into a comparison against layout inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MediaFeature {
    Width { op: CompareOp, value: Fixed256 },
    Height { op: CompareOp, value: Fixed256 },
    AspectRatio { op: CompareOp, ratio: AspectRatio },
    Orientation { orientation: Orientation },
    Resolution { op: CompareOp, dppx: Fixed256 },
    PrefersColorScheme { scheme: PreferredColorScheme },
    PrefersReducedMotion { preference: ReducedMotionPreference },
}

/// A compiled container query. `name` selects a named container (from
/// `container-name`); `None` selects the nearest ancestor with an applicable
/// container type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerQuery {
    pub name: Option<String>,
    pub features: Vec<ContainerFeature>,
}

/// A container feature comparison against the queried container's size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContainerFeature {
    Width { op: CompareOp, value: Length },
    Height { op: CompareOp, value: Length },
    InlineSize { op: CompareOp, value: Length },
    BlockSize { op: CompareOp, value: Length },
    AspectRatio { op: CompareOp, ratio: AspectRatio },
    Orientation { orientation: Orientation },
}

/// A boolean environment condition. Conditions are evaluated by the EIR
/// layout engine against viewport inputs, DPR/zoom, and ancestor container
/// sizes; the receiver never executes selectors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Condition {
    Always,
    Not(Box<Condition>),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Media(MediaQuery),
    Container(ContainerQuery),
}

/// Resolved style overrides that apply when `condition` holds. Declarations
/// are applied in order; the compiler emits the final resolved declaration for
/// each property so overlapping conditions never require selector matching on
/// the receiver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionalStyle {
    pub condition: Condition,
    pub declarations: Vec<StyleProperty>,
}

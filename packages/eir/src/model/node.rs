//! Document tree nodes.

use serde::{Deserialize, Serialize};

use super::condition::ConditionalStyle;
use super::custom::CustomWidget;
use super::image::ImageNode;
use super::meta::NodeMeta;
use super::style::Style;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementNode {
    /// Semantic element name retained for debugging and accessibility mapping.
    pub tag: String,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextNode {
    pub text: String,
}

/// The content carried by a node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum NodeKind {
    Element(ElementNode),
    Text(TextNode),
    Image(ImageNode),
    Custom(CustomWidget),
}

/// A node in the reflowable compiled document tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub kind: NodeKind,
    /// Base resolved style. Defaults are omitted from the binary style table.
    pub style: Style,
    /// Conditional style overrides for viewport/container-dependent rules.
    pub conditional_styles: Vec<ConditionalStyle>,
    pub meta: NodeMeta,
}

impl Node {
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            style: Style::default(),
            conditional_styles: Vec::new(),
            meta: NodeMeta::default(),
        }
    }

    pub fn element(tag: impl Into<String>, children: Vec<Node>) -> Self {
        Self::new(NodeKind::Element(ElementNode {
            tag: tag.into(),
            children,
        }))
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new(NodeKind::Text(TextNode { text: text.into() }))
    }

    pub fn image(image: ImageNode) -> Self {
        Self::new(NodeKind::Image(image))
    }

    pub fn custom(widget: CustomWidget) -> Self {
        Self::new(NodeKind::Custom(widget))
    }

    pub fn with_style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn with_conditional_styles(mut self, styles: Vec<ConditionalStyle>) -> Self {
        self.conditional_styles = styles;
        self
    }

    pub fn with_meta(mut self, meta: NodeMeta) -> Self {
        self.meta = meta;
        self
    }
}

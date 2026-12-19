//! Flattened EIR tree with per-pass resolved styles.

use crate::model::{Display, EirDocument, Node, NodeKind, Style};

use super::units::UnitContext;

/// One node in the preorder-flattened document tree.
#[derive(Debug, Clone)]
pub(crate) struct FlatNode<'a> {
    pub node: &'a Node,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// Style resolved for the current layout pass after conditionals.
    pub style: Style,
    /// Computed font size in layout px (zoom and font scale applied).
    pub font_size: f32,
    /// Computed font size of the root node.
    pub root_font_size: f32,
    /// True when this node or an ancestor has `display: none`.
    pub hidden: bool,
}

impl FlatNode<'_> {
    pub(crate) fn unit_ctx(&self) -> UnitContext {
        UnitContext::new(self.font_size, self.root_font_size)
    }
}

/// Flattens the document into preorder with parent/child links.
///
/// Every node (including hidden ones) receives an index so fragment boxes map
/// one-to-one to `FlatNode` entries.
pub(crate) fn flatten_document(document: &EirDocument) -> Vec<FlatNode<'_>> {
    let mut flat = Vec::new();
    push_node(&document.root, None, &mut flat);
    flat
}

fn push_node<'a>(node: &'a Node, parent: Option<usize>, flat: &mut Vec<FlatNode<'a>>) -> usize {
    let index = flat.len();
    flat.push(FlatNode {
        node,
        parent,
        children: Vec::new(),
        style: node.style.clone(),
        font_size: 0.0,
        root_font_size: 0.0,
        hidden: node.style.display == Display::None,
    });
    if let NodeKind::Element(element) = &node.kind {
        let mut children = Vec::with_capacity(element.children.len());
        for child in &element.children {
            children.push(push_node(child, Some(index), flat));
        }
        flat[index].children = children;
    }
    index
}

/// Returns whether a display value generates an inline-level element that is
/// atomic (does not flatten its children into the parent's inline context).
pub(crate) fn is_atomic_inline_display(display: Display) -> bool {
    matches!(
        display,
        Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable
    )
}

/// Returns whether a display value is one of the inline-level display types.
pub(crate) fn is_inline_display(display: Display) -> bool {
    matches!(
        display,
        Display::Inline
            | Display::InlineBlock
            | Display::InlineFlex
            | Display::InlineGrid
            | Display::InlineTable
    )
}

/// Returns whether a node participates as an inline-level box in a block
/// container's inline formatting context.
///
/// An `inline` element containing block-level children is laid out as a block
/// container (there is no CSS 2.1 block-in-inline split).
pub(crate) fn is_inline_level(flat: &[FlatNode<'_>], index: usize) -> bool {
    let entry = &flat[index];
    if entry.hidden || entry.style.display == Display::None {
        return false;
    }
    match &entry.node.kind {
        NodeKind::Text(_) => true,
        NodeKind::Image(_) | NodeKind::Custom(_) => is_inline_display(entry.style.display),
        NodeKind::Element(_) => match entry.style.display {
            Display::Inline => !entry
                .children
                .iter()
                .any(|child| !flat[*child].hidden && !is_inline_level(flat, *child)),
            display => is_atomic_inline_display(display),
        },
    }
}

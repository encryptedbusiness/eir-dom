//! Paint command, hit-region, and accessibility derivation from boxes.

use crate::model::{ControlKind, Fixed256, Interaction, NodeKind, WidgetPayload};

use super::fragment::{
    AccessibilityEntry, FragmentBox, GalleryItemLayout, HitRegion, HitTarget, PaintOp,
    TableCellLayout, WidgetLayout,
};
use super::style::effective_border_widths;
use super::tree::FlatNode;
use super::units::{LayoutEnv, quantize_px, resolve_length};

/// Derives deterministic paint commands from the resolved boxes.
pub(crate) fn build_paint(
    boxes: &[FragmentBox],
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
) -> Vec<PaintOp> {
    let mut ops = Vec::new();
    for (index, fragment_box) in boxes.iter().enumerate() {
        let entry = &flat[index];
        if !fragment_box.visible || fragment_box.opacity.raw() <= 0 {
            continue;
        }
        let node = fragment_box.node;
        if fragment_box.background.color.a > 0 && !fragment_box.border_rect.is_empty() {
            let radius = resolve_radius(entry, env, fragment_box.border_rect);
            ops.push(PaintOp::Fill {
                node,
                rect: fragment_box.border_rect,
                color: fragment_box.background.color,
                radius,
            });
        }
        let style = &entry.style;
        let border_widths = effective_border_widths(style, env, entry.unit_ctx());
        let any_border = border_widths.top > 0.0
            || border_widths.right > 0.0
            || border_widths.bottom > 0.0
            || border_widths.left > 0.0;
        let any_border_color = style.border_color.top.a > 0
            || style.border_color.right.a > 0
            || style.border_color.bottom.a > 0
            || style.border_color.left.a > 0;
        if any_border && any_border_color && !fragment_box.border_rect.is_empty() {
            let width_fixed = |value: f32| quantize_px(value.max(0.0));
            let radius = resolve_radius(entry, env, fragment_box.border_rect);
            ops.push(PaintOp::Border {
                node,
                rect: fragment_box.border_rect,
                widths: crate::model::Edges::new(
                    width_fixed(border_widths.top),
                    width_fixed(border_widths.right),
                    width_fixed(border_widths.bottom),
                    width_fixed(border_widths.left),
                ),
                colors: style.border_color.clone(),
                styles: style.border_style.clone(),
                radius,
            });
        }
        if fragment_box.image.is_some() {
            ops.push(PaintOp::Image { node });
        } else if fragment_box.widget.is_some() {
            ops.push(PaintOp::Widget { node });
        } else if fragment_box
            .text
            .as_ref()
            .is_some_and(|text| !text.text.is_empty() || !text.lines.is_empty())
        {
            ops.push(PaintOp::Text { node });
        }
    }
    ops
}

fn resolve_radius(
    entry: &FlatNode<'_>,
    env: &LayoutEnv<'_>,
    rect: super::fragment::FragmentRect,
) -> crate::model::Corners<Fixed256> {
    let ctx = entry.unit_ctx();
    let style = &entry.style;
    let base = rect.width.to_px().min(rect.height.to_px()).max(0.0);
    let corner = |length: crate::model::Length| -> Fixed256 {
        quantize_px(resolve_length(env, ctx, length, base).max(0.0))
    };
    crate::model::Corners::new(
        corner(style.border_radius.top_left),
        corner(style.border_radius.top_right),
        corner(style.border_radius.bottom_right),
        corner(style.border_radius.bottom_left),
    )
}

fn interaction_rect(fragment_box: &FragmentBox) -> super::fragment::FragmentRect {
    if !fragment_box.border_rect.is_empty() {
        fragment_box.border_rect
    } else {
        fragment_box.content_rect
    }
}

/// Derives geometry-dependent hit regions from semantic interaction metadata
/// and gallery item links.
pub(crate) fn build_hit_regions(boxes: &[FragmentBox], flat: &[FlatNode<'_>]) -> Vec<HitRegion> {
    let mut regions = Vec::new();
    for (index, fragment_box) in boxes.iter().enumerate() {
        if !fragment_box.visible {
            continue;
        }
        if let Some(interaction) = &flat[index].node.meta.interaction {
            let rect = interaction_rect(fragment_box);
            let target = match interaction {
                Interaction::Link { href } => HitTarget::Link { href: href.clone() },
                Interaction::Control { control } => HitTarget::Control {
                    control: control.clone(),
                },
            };
            regions.push(HitRegion {
                node: fragment_box.node,
                rect,
                target,
            });
        }
        if let Some(WidgetLayout::Gallery { items, .. }) = &fragment_box.widget {
            for item in items {
                if let Some(href) = &item.link {
                    regions.push(HitRegion {
                        node: fragment_box.node,
                        rect: item.rect,
                        target: HitTarget::WidgetItem {
                            item: item.index,
                            href: Some(href.clone()),
                        },
                    });
                }
            }
        }
    }
    regions
}

fn default_role_for_tag(tag: &str, flat_node: &FlatNode<'_>) -> &'static str {
    match tag {
        "a" => "link",
        "article" => "article",
        "aside" => "complementary",
        "br" => "linebreak",
        "button" => "button",
        "caption" => "caption",
        "code" => "code",
        "em" => "emphasis",
        "figcaption" => "caption",
        "figure" => "figure",
        "footer" => "contentinfo",
        "form" => "form",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "header" => "banner",
        "hr" => "separator",
        "label" => "label",
        "li" => "listitem",
        "main" => "main",
        "nav" => "navigation",
        "ol" | "ul" => "list",
        "p" => "paragraph",
        "pre" => "pre",
        "section" => "region",
        "strong" | "b" => "strong",
        "table" => "table",
        "tbody" | "thead" | "tfoot" => "rowgroup",
        "td" => "cell",
        "th" => "columnheader",
        "tr" => "row",
        "input" | "select" | "textarea" => match &flat_node.node.meta.interaction {
            Some(Interaction::Control { control }) => match control.kind {
                ControlKind::Button | ControlKind::Submit | ControlKind::Reset => "button",
                ControlKind::Checkbox => "checkbox",
                ControlKind::Radio => "radio",
                ControlKind::Select => "combobox",
                ControlKind::TextInput | ControlKind::TextArea => "textbox",
            },
            _ => "textbox",
        },
        _ => "generic",
    }
}

fn role_for_node(flat: &[FlatNode<'_>], index: usize) -> String {
    let entry = &flat[index];
    if let Some(role) = &entry.node.meta.accessibility.role
        && !role.is_empty()
    {
        return role.clone();
    }
    match &entry.node.kind {
        NodeKind::Text(_) => "text".to_string(),
        NodeKind::Image(_) => "img".to_string(),
        NodeKind::Custom(widget) => match &widget.payload {
            WidgetPayload::Gallery { .. } => "group".to_string(),
            WidgetPayload::Table { .. } => "table".to_string(),
            WidgetPayload::Opaque { .. } => "group".to_string(),
        },
        NodeKind::Element(element) => {
            default_role_for_tag(&element.tag.to_ascii_lowercase(), entry).to_string()
        }
    }
}

fn join_text_layout(layout: &super::fragment::TextLayout) -> Option<String> {
    if layout.text.is_empty() {
        None
    } else {
        Some(layout.text.clone())
    }
}

fn gallery_entries(
    node: u32,
    hidden: bool,
    items: &[GalleryItemLayout],
    out: &mut Vec<AccessibilityEntry>,
) {
    for item in items {
        let caption_text = item.caption.as_ref().and_then(join_text_layout);
        let label = if !item.image.alt.is_empty() {
            Some(item.image.alt.clone())
        } else {
            caption_text.clone()
        };
        out.push(AccessibilityEntry {
            node,
            id: Some(format!("gallery-item-{}", item.index)),
            role: if item.link.is_some() {
                "link".to_string()
            } else {
                "img".to_string()
            },
            label,
            description: caption_text.clone(),
            hidden,
            rect: item.rect,
            text: caption_text,
        });
    }
}

fn table_entries(
    node: u32,
    hidden: bool,
    cells: &[TableCellLayout],
    out: &mut Vec<AccessibilityEntry>,
) {
    for cell in cells {
        let text = if cell.text.text.is_empty() {
            None
        } else {
            Some(cell.text.text.clone())
        };
        out.push(AccessibilityEntry {
            node,
            id: Some(format!("table-cell-{}-{}", cell.row, cell.column)),
            role: if cell.header {
                "columnheader".to_string()
            } else {
                "cell".to_string()
            },
            label: text.clone(),
            description: None,
            hidden,
            rect: cell.rect,
            text,
        });
    }
}

/// Derives accessibility entries for every node plus synthetic widget item and
/// table cell entries.
pub(crate) fn build_accessibility(
    boxes: &[FragmentBox],
    flat: &[FlatNode<'_>],
) -> Vec<AccessibilityEntry> {
    let mut entries = Vec::new();
    for (index, fragment_box) in boxes.iter().enumerate() {
        let entry = &flat[index];
        let meta = &entry.node.meta;
        let hidden = meta.accessibility.hidden || !fragment_box.visible || entry.hidden;
        let role = role_for_node(flat, index);
        let mut label = meta.accessibility.label.clone();
        let mut description = meta.accessibility.description.clone();
        let mut text: Option<String> = None;

        match &entry.node.kind {
            NodeKind::Text(text_node) => {
                text = fragment_box
                    .text
                    .as_ref()
                    .map(|layout| layout.text.clone())
                    .or_else(|| Some(text_node.text.clone()));
            }
            NodeKind::Image(image) => {
                if label.is_none() && !image.alt.is_empty() {
                    label = Some(image.alt.clone());
                }
            }
            NodeKind::Custom(widget) => {
                if label.is_none() && !widget.fallback.accessible_text.is_empty() {
                    label = Some(widget.fallback.accessible_text.clone());
                }
                if description.is_none() {
                    description = widget.fallback.description.clone();
                }
            }
            NodeKind::Element(_) => {}
        }

        entries.push(AccessibilityEntry {
            node: fragment_box.node,
            id: meta.anchor.clone(),
            role,
            label,
            description,
            hidden,
            rect: fragment_box.border_rect,
            text,
        });

        if let Some(widget) = &fragment_box.widget {
            match widget {
                WidgetLayout::Gallery { items, .. } => {
                    gallery_entries(fragment_box.node, hidden, items, &mut entries);
                }
                WidgetLayout::Table { cells, .. } => {
                    table_entries(fragment_box.node, hidden, cells, &mut entries);
                }
                WidgetLayout::Fallback { .. } => {}
            }
        }
    }
    entries
}

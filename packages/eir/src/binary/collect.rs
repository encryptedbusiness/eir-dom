//! Deterministic collection of every string needed by the string table.

use crate::model::condition::{Condition, ConditionalStyle};
use crate::model::custom::{CustomWidget, WidgetPayload};
use crate::model::document::EirDocument;
use crate::model::image::ImageNode;
use crate::model::meta::{Interaction, NodeMeta};
use crate::model::node::{Node, NodeKind};
use crate::model::style::{FontFamily, Style, StyleProperty};

pub(crate) fn collect_document_strings(document: &EirDocument, out: &mut Vec<String>) {
    if let Some(title) = &document.metadata.title {
        out.push(title.clone());
    }
    if let Some(language) = &document.metadata.language {
        out.push(language.clone());
    }
    collect_node_strings(&document.root, out);
}

fn collect_node_strings(node: &Node, out: &mut Vec<String>) {
    collect_style_strings(&node.style, out);
    for conditional in &node.conditional_styles {
        collect_conditional_strings(conditional, out);
    }
    collect_meta_strings(&node.meta, out);
    match &node.kind {
        NodeKind::Element(element) => {
            let implicit = super::implicit_inherited_text_child(node);
            let omit_tag = if implicit {
                matches!(element.tag.as_str(), "p" | "span" | "a")
            } else {
                super::schema::builtin_tag_code(&element.tag).is_some()
            };
            if !omit_tag {
                out.push(element.tag.clone());
            }
            for child in &element.children {
                collect_node_strings(child, out);
            }
        }
        NodeKind::Text(text) => out.push(text.text.clone()),
        NodeKind::Image(image) => collect_image_strings(image, out),
        NodeKind::Custom(widget) => collect_custom_widget_strings(widget, out),
    }
}

fn collect_style_strings(style: &Style, out: &mut Vec<String>) {
    for property in style.non_default_properties() {
        collect_property_strings(&property, out);
    }
}

fn collect_property_strings(property: &StyleProperty, out: &mut Vec<String>) {
    match property {
        StyleProperty::FontFamily(families) => {
            for family in families {
                if let FontFamily::Named(name) = family {
                    out.push(name.clone());
                }
            }
        }
        StyleProperty::BackgroundImage(Some(source)) => out.push(source.clone()),
        StyleProperty::ContainerName(Some(name)) => out.push(name.clone()),
        _ => {}
    }
}

fn collect_conditional_strings(conditional: &ConditionalStyle, out: &mut Vec<String>) {
    collect_condition_strings(&conditional.condition, out);
    for declaration in &conditional.declarations {
        collect_property_strings(declaration, out);
    }
}

fn collect_condition_strings(condition: &Condition, out: &mut Vec<String>) {
    match condition {
        Condition::Always => {}
        Condition::Not(inner) => collect_condition_strings(inner, out),
        Condition::All(conditions) | Condition::Any(conditions) => {
            for inner in conditions {
                collect_condition_strings(inner, out);
            }
        }
        Condition::Media(_) => {}
        Condition::Container(query) => {
            if let Some(name) = &query.name {
                out.push(name.clone());
            }
        }
    }
}

fn collect_meta_strings(meta: &NodeMeta, out: &mut Vec<String>) {
    if let Some(role) = &meta.accessibility.role {
        out.push(role.clone());
    }
    if let Some(label) = &meta.accessibility.label {
        out.push(label.clone());
    }
    if let Some(description) = &meta.accessibility.description {
        out.push(description.clone());
    }
    if let Some(anchor) = &meta.anchor {
        out.push(anchor.clone());
    }
    if let Some(interaction) = &meta.interaction {
        match interaction {
            Interaction::Link { href } => out.push(href.clone()),
            Interaction::Control { control } => {
                if let Some(name) = &control.name {
                    out.push(name.clone());
                }
                if let Some(value) = &control.initial_value {
                    out.push(value.clone());
                }
                if let Some(placeholder) = &control.placeholder {
                    out.push(placeholder.clone());
                }
                for option in &control.options {
                    out.push(option.label.clone());
                    out.push(option.value.clone());
                }
            }
        }
    }
}

fn collect_image_strings(image: &ImageNode, out: &mut Vec<String>) {
    out.push(image.source.clone());
    if !image.alt.is_empty() {
        out.push(image.alt.clone());
    }
}

fn collect_custom_widget_strings(widget: &CustomWidget, out: &mut Vec<String>) {
    out.push(widget.type_id.clone());
    out.push(widget.fallback.accessible_text.clone());
    if let Some(description) = &widget.fallback.description {
        out.push(description.clone());
    }
    match &widget.payload {
        WidgetPayload::Gallery { items, .. } => {
            for item in items {
                collect_image_strings(&item.image, out);
                if let Some(caption) = &item.caption {
                    out.push(caption.clone());
                }
                if let Some(link) = &item.link {
                    out.push(link.clone());
                }
            }
        }
        WidgetPayload::Table { columns, rows, .. } => {
            for column in columns {
                out.push(column.header.clone());
            }
            for row in rows {
                for cell in &row.cells {
                    out.push(cell.text.clone());
                }
            }
        }
        WidgetPayload::Opaque { .. } => {}
    }
}

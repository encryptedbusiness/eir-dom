//! Canonical EIR binary format, version 1.
//!
//! Layout:
//! `magic (4 bytes "EIR\0")`, `major version (u16 little-endian)`, then
//! canonical tables (strings, styles, conditions, conditional styles),
//! document metadata, and the root node. All counts and integers use minimal
//! LEB128 varints; signed fixed-point values use zigzag encoding. See
//! `SPEC.md` for the full field-by-field format.

pub(crate) mod collect;
pub(crate) mod reader;
pub(crate) mod schema;
pub(crate) mod tables;
pub(crate) mod wire;
pub(crate) mod writer;

use std::collections::{BTreeMap, BTreeSet};

use collect::collect_document_strings;
use reader::{MAX_ITEMS, Reader};
use tables::{StringIndex, StringTable, decode_string_table, encode_string_table};
use wire::Wire;
use writer::Writer;

use crate::error::{DecodeError, EncodeError};
use crate::model::condition::{Condition, ConditionalStyle};
use crate::model::custom::{
    CustomFallback, CustomWidget, GALLERY_SCHEMA_VERSION, GALLERY_TYPE_ID, GalleryItem,
    TABLE_SCHEMA_VERSION, TABLE_TYPE_ID, TableColumn, TableRow, WidgetPayload,
};
use crate::model::document::EirDocument;
use crate::model::geometry::{Fixed256, Length};
use crate::model::image::ImageNode;
use crate::model::meta::{DocumentMetadata, NodeMeta};
use crate::model::node::{ElementNode, Node, NodeKind, TextNode};
use crate::model::style::{Direction, Style, StyleProperty};

/// Four-byte file magic: ASCII `EIR` followed by a NUL byte.
pub const MAGIC: [u8; 4] = *b"EIR\0";
/// Major format version encoded by this crate and the only version accepted
/// by this decoder.
pub const FORMAT_VERSION: u16 = 1;

struct EncodeTables<'a> {
    strings: StringIndex<'a>,
    style_refs: BTreeMap<Vec<u8>, u64>,
    condition_refs: BTreeMap<Vec<u8>, u64>,
    override_refs: BTreeMap<Vec<u8>, u64>,
}

struct DecodeTables {
    styles: Vec<Style>,
    overrides: Vec<ConditionalStyle>,
}

/// Encodes a document into canonical EIR binary.
pub fn encode(document: &EirDocument) -> Result<Vec<u8>, EncodeError> {
    document.validate().map_err(EncodeError::InvalidDocument)?;

    let mut strings = Vec::new();
    collect_document_strings(document, &mut strings);
    strings.sort();
    strings.dedup();
    if strings.len() > MAX_ITEMS {
        return Err(EncodeError::LimitExceeded("string table"));
    }
    let string_index = StringIndex::new(&strings);

    let mut style_set = BTreeSet::new();
    let mut condition_set = BTreeSet::new();
    collect_node_tables(
        &document.root,
        None,
        &string_index,
        &mut style_set,
        &mut condition_set,
    )?;
    if style_set.len() > MAX_ITEMS {
        return Err(EncodeError::LimitExceeded("style table"));
    }
    if condition_set.len() > MAX_ITEMS {
        return Err(EncodeError::LimitExceeded("condition table"));
    }
    let (style_entries, style_refs) = index_entries(style_set);
    let (condition_entries, condition_refs) = index_entries(condition_set);

    let mut override_set = BTreeSet::new();
    collect_node_overrides(
        &document.root,
        &string_index,
        &condition_refs,
        &mut override_set,
    )?;
    if override_set.len() > MAX_ITEMS {
        return Err(EncodeError::LimitExceeded("conditional style table"));
    }
    let (override_entries, override_refs) = index_entries(override_set);

    let mut writer = Writer::new();
    writer.write_bytes(&MAGIC);
    writer.write_bytes(&FORMAT_VERSION.to_le_bytes());

    encode_string_table(&strings, &mut writer)?;

    writer.length(style_entries.len(), "style table")?;
    for entry in &style_entries {
        writer.write_bytes(entry);
    }

    writer.length(condition_entries.len(), "condition table")?;
    for entry in &condition_entries {
        writer.write_bytes(entry);
    }

    writer.length(override_entries.len(), "conditional style table")?;
    for entry in &override_entries {
        writer.write_bytes(entry);
    }

    encode_metadata(&document.metadata, &mut writer, &string_index)?;

    let context = EncodeTables {
        strings: string_index,
        style_refs,
        condition_refs,
        override_refs,
    };
    encode_node(&document.root, None, &mut writer, &context)?;
    Ok(writer.into_bytes())
}

/// Decodes canonical EIR binary. Rejects unknown format versions, malformed
/// input, trailing bytes, and invalid documents.
pub fn decode(bytes: &[u8]) -> Result<EirDocument, DecodeError> {
    let mut reader = Reader::new(bytes);
    let magic_bytes = reader.read_bytes(4)?;
    let magic = [
        magic_bytes[0],
        magic_bytes[1],
        magic_bytes[2],
        magic_bytes[3],
    ];
    if magic != MAGIC {
        return Err(DecodeError::InvalidMagic(magic));
    }
    let version_bytes = reader.read_bytes(2)?;
    let version = u16::from_le_bytes([version_bytes[0], version_bytes[1]]);
    if version != FORMAT_VERSION {
        return Err(DecodeError::UnsupportedVersion(version));
    }

    let strings = decode_string_table(&mut reader)?;
    let styles = decode_style_table(&mut reader, &strings)?;
    let conditions = decode_condition_table(&mut reader, &strings)?;
    let overrides = decode_override_table(&mut reader, &strings, &conditions)?;
    let metadata = decode_metadata(&mut reader, &strings)?;

    let tables = DecodeTables { styles, overrides };
    let root = *decode_node(&mut reader, &strings, &tables, None)?;
    reader.ensure_end()?;

    let document = EirDocument { metadata, root };
    document.validate().map_err(DecodeError::InvalidDocument)?;
    Ok(document)
}

fn index_entries(entries: BTreeSet<Vec<u8>>) -> (Vec<Vec<u8>>, BTreeMap<Vec<u8>, u64>) {
    let mut ordered = Vec::with_capacity(entries.len());
    let mut index = BTreeMap::new();
    for (position, entry) in entries.into_iter().enumerate() {
        index.insert(entry.clone(), position as u64);
        ordered.push(entry);
    }
    (ordered, index)
}

fn encode_style_bytes(style: &Style, strings: &StringIndex) -> Result<Vec<u8>, EncodeError> {
    let properties = style.non_default_properties();
    let mut sparse_writer = Writer::new();
    sparse_writer.varint((properties.len() as u64) << 1);
    for property in &properties {
        property.encode(&mut sparse_writer, strings)?;
    }
    let sparse = sparse_writer.into_bytes();

    let Some(max_tag) = properties
        .iter()
        .map(|property| property.tag() as usize)
        .max()
    else {
        return Ok(sparse);
    };
    let bitmap_len = max_tag / 8 + 1;
    if bitmap_len == 0 || bitmap_len > StyleProperty::NAMES.len().div_ceil(8) {
        return Ok(sparse);
    }
    let mut bitmap = vec![0u8; bitmap_len];
    for property in &properties {
        let index = property.tag() as usize;
        bitmap[index / 8] |= 1 << (index % 8);
    }
    let mut dense_writer = Writer::new();
    dense_writer.varint(((bitmap_len as u64) << 1) | 1);
    dense_writer.write_bytes(&bitmap);
    for property in &properties {
        property.encode_value(&mut dense_writer, strings)?;
    }
    let dense = dense_writer.into_bytes();
    if dense.len() < sparse.len() {
        Ok(dense)
    } else {
        Ok(sparse)
    }
}

fn encode_condition_bytes(
    condition: &Condition,
    strings: &StringIndex,
) -> Result<Vec<u8>, EncodeError> {
    let mut writer = Writer::new();
    condition.encode(&mut writer, strings)?;
    Ok(writer.into_bytes())
}

fn encode_override_bytes(
    conditional: &ConditionalStyle,
    condition_index: u64,
    strings: &StringIndex,
) -> Result<Vec<u8>, EncodeError> {
    let mut writer = Writer::new();
    writer.varint(condition_index);
    writer.length(conditional.declarations.len(), "style declarations")?;
    for declaration in &conditional.declarations {
        declaration.encode(&mut writer, strings)?;
    }
    Ok(writer.into_bytes())
}

fn lookup_condition_index(
    conditional: &ConditionalStyle,
    strings: &StringIndex,
    condition_refs: &BTreeMap<Vec<u8>, u64>,
) -> Result<u64, EncodeError> {
    let bytes = encode_condition_bytes(&conditional.condition, strings)?;
    condition_refs
        .get(&bytes)
        .copied()
        .ok_or(EncodeError::Internal("condition table"))
}

fn node_style_mode(node: &Node, parent_style: Option<&Style>) -> u64 {
    if node.style.is_default() {
        0
    } else if parent_style.is_some_and(|parent| node.style == Style::inherited_from(parent)) {
        2
    } else {
        1
    }
}

/// Returns true for an element with a single text child whose style is exactly
/// the inherited projection of the element's style and whose metadata and
/// conditional styles are empty. The wire format folds this common pattern into
/// one compact node kind.
fn implicit_inherited_text_child(node: &Node) -> bool {
    let NodeKind::Element(element) = &node.kind else {
        return false;
    };
    let [child] = element.children.as_slice() else {
        return false;
    };
    matches!(child.kind, NodeKind::Text(_))
        && child.conditional_styles.is_empty()
        && child.meta == NodeMeta::default()
        && child.style == Style::inherited_from(&node.style)
}

fn implicit_text_kind(node: &Node) -> Option<u64> {
    if !implicit_inherited_text_child(node) {
        return None;
    }
    let NodeKind::Element(element) = &node.kind else {
        return None;
    };
    Some(match element.tag.as_str() {
        "p" => 4,
        "span" => 5,
        "a" => 6,
        _ => 7,
    })
}

fn collect_node_tables(
    node: &Node,
    parent_style: Option<&Style>,
    strings: &StringIndex,
    styles: &mut BTreeSet<Vec<u8>>,
    conditions: &mut BTreeSet<Vec<u8>>,
) -> Result<(), EncodeError> {
    if node_style_mode(node, parent_style) == 1 {
        styles.insert(encode_style_bytes(&node.style, strings)?);
    }
    for conditional in &node.conditional_styles {
        conditions.insert(encode_condition_bytes(&conditional.condition, strings)?);
    }
    if implicit_inherited_text_child(node) {
        return Ok(());
    }
    if let NodeKind::Element(element) = &node.kind {
        for child in &element.children {
            collect_node_tables(child, Some(&node.style), strings, styles, conditions)?;
        }
    }
    Ok(())
}

fn collect_node_overrides(
    node: &Node,
    strings: &StringIndex,
    condition_refs: &BTreeMap<Vec<u8>, u64>,
    overrides: &mut BTreeSet<Vec<u8>>,
) -> Result<(), EncodeError> {
    for conditional in &node.conditional_styles {
        let condition_index = lookup_condition_index(conditional, strings, condition_refs)?;
        overrides.insert(encode_override_bytes(
            conditional,
            condition_index,
            strings,
        )?);
    }
    if let NodeKind::Element(element) = &node.kind {
        for child in &element.children {
            collect_node_overrides(child, strings, condition_refs, overrides)?;
        }
    }
    Ok(())
}

fn encode_metadata(
    metadata: &DocumentMetadata,
    writer: &mut Writer,
    strings: &StringIndex,
) -> Result<(), EncodeError> {
    let mut flags = 0u64;
    if metadata.title.is_some() {
        flags |= 1 << 0;
    }
    if metadata.language.is_some() {
        flags |= 1 << 1;
    }
    if metadata.direction != Direction::Ltr {
        flags |= 1 << 2;
    }
    writer.varint(flags);
    if let Some(title) = &metadata.title {
        title.encode(writer, strings)?;
    }
    if let Some(language) = &metadata.language {
        language.encode(writer, strings)?;
    }
    if metadata.direction != Direction::Ltr {
        metadata.direction.encode(writer, strings)?;
    }
    Ok(())
}

fn decode_metadata(
    reader: &mut Reader<'_>,
    strings: &StringTable,
) -> Result<DocumentMetadata, DecodeError> {
    let flags = reader.varint()?;
    if flags & !0b111 != 0 {
        return Err(DecodeError::UnknownFlags {
            context: "document metadata",
            flags,
        });
    }
    Ok(DocumentMetadata {
        title: if flags & 1 != 0 {
            Some(String::decode(reader, strings)?)
        } else {
            None
        },
        language: if flags & 2 != 0 {
            Some(String::decode(reader, strings)?)
        } else {
            None
        },
        direction: if flags & 4 != 0 {
            Direction::decode(reader, strings)?
        } else {
            Direction::Ltr
        },
    })
}

fn decode_style_table(
    reader: &mut Reader<'_>,
    strings: &StringTable,
) -> Result<Vec<Style>, DecodeError> {
    let count = reader.read_len("style table")?;
    let mut styles = Vec::with_capacity(count);
    for _ in 0..count {
        let mut style = Style::default();
        let header = reader.varint()?;
        if header & 1 == 0 {
            let property_count = reader.check_len(header >> 1, "style properties")?;
            let mut last_tag: Option<u64> = None;
            for _ in 0..property_count {
                let tag = reader.varint()?;
                if let Some(last) = last_tag
                    && tag <= last
                {
                    return Err(DecodeError::NonCanonicalStyleOrder(tag));
                }
                last_tag = Some(tag);
                let property = StyleProperty::decode_with_tag(tag, reader, strings)?;
                style.set_property(property);
            }
        } else {
            let bitmap_len = usize::try_from(header >> 1)
                .map_err(|_| DecodeError::LimitExceeded("style bitmap"))?;
            if bitmap_len == 0 || bitmap_len > StyleProperty::NAMES.len().div_ceil(8) {
                return Err(DecodeError::LimitExceeded("style bitmap"));
            }
            let bitmap = reader.read_bytes(bitmap_len)?;
            for (byte_index, &byte) in bitmap.iter().enumerate() {
                if byte == 0 {
                    continue;
                }
                for bit in 0..8 {
                    if byte & (1 << bit) == 0 {
                        continue;
                    }
                    let index = byte_index * 8 + bit;
                    if index >= StyleProperty::NAMES.len() {
                        return Err(DecodeError::UnknownStyleProperty(index as u64));
                    }
                    let property = StyleProperty::decode_with_tag(index as u64, reader, strings)?;
                    style.set_property(property);
                }
            }
        }
        styles.push(style);
    }
    Ok(styles)
}

fn decode_condition_table(
    reader: &mut Reader<'_>,
    strings: &StringTable,
) -> Result<Vec<Condition>, DecodeError> {
    let count = reader.read_len("condition table")?;
    let mut conditions = Vec::with_capacity(count);
    for _ in 0..count {
        conditions.push(Condition::decode(reader, strings)?);
    }
    Ok(conditions)
}

fn decode_override_table(
    reader: &mut Reader<'_>,
    strings: &StringTable,
    conditions: &[Condition],
) -> Result<Vec<ConditionalStyle>, DecodeError> {
    let count = reader.read_len("conditional style table")?;
    let mut overrides = Vec::with_capacity(count);
    for _ in 0..count {
        let condition_index = reader.varint()?;
        let condition = usize::try_from(condition_index)
            .ok()
            .and_then(|index| conditions.get(index))
            .cloned()
            .ok_or(DecodeError::BadReference {
                table: "condition",
                index: condition_index,
            })?;
        let declaration_count = reader.read_len("style declarations")?;
        let mut declarations = Vec::with_capacity(declaration_count);
        for _ in 0..declaration_count {
            declarations.push(StyleProperty::decode(reader, strings)?);
        }
        overrides.push(ConditionalStyle {
            condition,
            declarations,
        });
    }
    Ok(overrides)
}

fn encode_node(
    node: &Node,
    parent_style: Option<&Style>,
    writer: &mut Writer,
    context: &EncodeTables<'_>,
) -> Result<(), EncodeError> {
    let implicit_kind = implicit_text_kind(node);
    let kind_tag = if let Some(kind) = implicit_kind {
        kind
    } else {
        match &node.kind {
            NodeKind::Element(_) => 0u64,
            NodeKind::Text(_) => 1u64,
            NodeKind::Image(_) => 2u64,
            NodeKind::Custom(_) => 3u64,
        }
    };
    let style_mode = node_style_mode(node, parent_style);
    let meta_present = node.meta != NodeMeta::default();
    let conditionals_present = !node.conditional_styles.is_empty();
    // Compact one-byte node header: kind/opcode (bits 0..2), metadata present
    // (bit 3), conditionals present (bit 4), style mode (bits 5..6).
    let header = kind_tag
        | (u64::from(meta_present) << 3)
        | (u64::from(conditionals_present) << 4)
        | (style_mode << 5);
    writer.varint(header);

    if style_mode == 1 {
        let bytes = encode_style_bytes(&node.style, &context.strings)?;
        let index = context
            .style_refs
            .get(&bytes)
            .copied()
            .ok_or(EncodeError::Internal("style table"))?;
        writer.varint(index);
    }
    if conditionals_present {
        writer.length(node.conditional_styles.len(), "conditional styles")?;
        for conditional in &node.conditional_styles {
            let condition_index =
                lookup_condition_index(conditional, &context.strings, &context.condition_refs)?;
            let bytes = encode_override_bytes(conditional, condition_index, &context.strings)?;
            let index = context
                .override_refs
                .get(&bytes)
                .copied()
                .ok_or(EncodeError::Internal("conditional style table"))?;
            writer.varint(index);
        }
    }
    if meta_present {
        node.meta.encode(writer, &context.strings)?;
    }

    if let Some(kind) = implicit_kind {
        if let NodeKind::Element(element) = &node.kind {
            if kind == 7 {
                element.tag.encode(writer, &context.strings)?;
            }
            if let Some(child) = element.children.first()
                && let NodeKind::Text(text) = &child.kind
            {
                text.text.encode(writer, &context.strings)?;
            }
        }
        return Ok(());
    }

    match &node.kind {
        NodeKind::Element(element) => {
            let tag_code = schema::builtin_tag_code(&element.tag);
            let code = tag_code.unwrap_or(schema::BUILTIN_TAG_ESCAPE);
            let child_count = u64::try_from(element.children.len())
                .map_err(|_| EncodeError::LimitExceeded("children"))?;
            writer.varint((child_count << 5) | code);
            if tag_code.is_none() {
                element.tag.encode(writer, &context.strings)?;
            }
            for child in &element.children {
                encode_node(child, Some(&node.style), writer, context)?;
            }
        }
        NodeKind::Text(text) => {
            text.text.encode(writer, &context.strings)?;
        }
        NodeKind::Image(image) => {
            image.encode(writer, &context.strings)?;
        }
        NodeKind::Custom(widget) => {
            encode_custom_widget(widget, writer, &context.strings)?;
        }
    }
    Ok(())
}

#[inline(never)]
fn decode_node_style(
    reader: &mut Reader<'_>,
    tables: &DecodeTables,
    parent_style: Option<&Style>,
    style_mode: u64,
) -> Result<Style, DecodeError> {
    match style_mode {
        0 => Ok(Style::default()),
        1 => {
            let index = reader.varint()?;
            usize::try_from(index)
                .ok()
                .and_then(|index| tables.styles.get(index))
                .cloned()
                .ok_or(DecodeError::BadReference {
                    table: "style",
                    index,
                })
        }
        2 => {
            let parent = parent_style.ok_or(DecodeError::InvalidStyleInheritance)?;
            Ok(Style::inherited_from(parent))
        }
        _ => Err(DecodeError::UnknownFlags {
            context: "node style mode",
            flags: style_mode,
        }),
    }
}

#[inline(never)]
fn decode_node_conditionals(
    reader: &mut Reader<'_>,
    tables: &DecodeTables,
) -> Result<Vec<ConditionalStyle>, DecodeError> {
    let count = reader.read_len("conditional styles")?;
    let mut overrides = Vec::with_capacity(count);
    for _ in 0..count {
        let index = reader.varint()?;
        let conditional = usize::try_from(index)
            .ok()
            .and_then(|index| tables.overrides.get(index))
            .cloned()
            .ok_or(DecodeError::BadReference {
                table: "conditional style",
                index,
            })?;
        overrides.push(conditional);
    }
    Ok(overrides)
}

fn decode_node(
    reader: &mut Reader<'_>,
    strings: &StringTable,
    tables: &DecodeTables,
    parent_style: Option<&Style>,
) -> Result<Box<Node>, DecodeError> {
    reader.nested(|reader| {
        reader.bump_node()?;
        let header = reader.varint()?;
        if header & !0x7f != 0 {
            return Err(DecodeError::UnknownFlags {
                context: "node header",
                flags: header,
            });
        }
        let kind_tag = header & 0b111;
        let meta_present = header & (1 << 3) != 0;
        let conditionals_present = header & (1 << 4) != 0;
        let style_mode = (header >> 5) & 0b11;
        let style = decode_node_style(reader, tables, parent_style, style_mode)?;
        let conditional_styles = if conditionals_present {
            decode_node_conditionals(reader, tables)?
        } else {
            Vec::new()
        };
        let meta = if meta_present {
            NodeMeta::decode(reader, strings)?
        } else {
            NodeMeta::default()
        };
        let kind = match kind_tag {
            0 => {
                let packed = reader.varint()?;
                let tag_code = packed & schema::BUILTIN_TAG_ESCAPE;
                let child_count = reader.check_len(packed >> 5, "children")?;
                let tag = if tag_code == schema::BUILTIN_TAG_ESCAPE {
                    String::decode(reader, strings)?
                } else {
                    schema::builtin_tag_name(tag_code)
                        .ok_or(DecodeError::UnknownNodeKind(tag_code))?
                        .to_string()
                };
                let mut children = Vec::with_capacity(child_count);
                for _ in 0..child_count {
                    let child = *decode_node(reader, strings, tables, Some(&style))?;
                    children.push(child);
                }
                NodeKind::Element(ElementNode { tag, children })
            }
            1 => NodeKind::Text(TextNode {
                text: String::decode(reader, strings)?,
            }),
            2 => NodeKind::Image(ImageNode::decode(reader, strings)?),
            3 => NodeKind::Custom(decode_custom_widget(reader, strings)?),
            4..=7 => {
                reader.bump_node()?;
                let tag = match kind_tag {
                    4 => "p".to_string(),
                    5 => "span".to_string(),
                    6 => "a".to_string(),
                    _ => String::decode(reader, strings)?,
                };
                let text = String::decode(reader, strings)?;
                let child = Node {
                    kind: NodeKind::Text(TextNode { text }),
                    style: Style::inherited_from(&style),
                    conditional_styles: Vec::new(),
                    meta: NodeMeta::default(),
                };
                NodeKind::Element(ElementNode {
                    tag,
                    children: vec![child],
                })
            }
            tag => return Err(DecodeError::UnknownNodeKind(tag)),
        };
        Ok(Box::new(Node {
            kind,
            style,
            conditional_styles,
            meta,
        }))
    })
}

fn encode_custom_widget(
    widget: &CustomWidget,
    writer: &mut Writer,
    strings: &StringIndex,
) -> Result<(), EncodeError> {
    widget.type_id.encode(writer, strings)?;
    widget.schema_version.encode(writer, strings)?;
    let payload_bytes = match &widget.payload {
        WidgetPayload::Gallery {
            columns,
            gap,
            items,
        } => {
            let mut payload = Writer::new();
            columns.encode(&mut payload, strings)?;
            gap.encode(&mut payload, strings)?;
            items.encode(&mut payload, strings)?;
            payload.into_bytes()
        }
        WidgetPayload::Table {
            columns,
            rows,
            header_row_count,
        } => {
            let mut payload = Writer::new();
            columns.encode(&mut payload, strings)?;
            rows.encode(&mut payload, strings)?;
            header_row_count.encode(&mut payload, strings)?;
            payload.into_bytes()
        }
        WidgetPayload::Opaque { bytes } => bytes.clone(),
    };
    writer.blob(&payload_bytes, "widget payload")?;
    encode_fallback(&widget.fallback, writer, strings)
}

fn decode_custom_widget(
    reader: &mut Reader<'_>,
    strings: &StringTable,
) -> Result<CustomWidget, DecodeError> {
    let type_id = String::decode(reader, strings)?;
    let schema_version = u32::decode(reader, strings)?;
    let payload_len = reader.read_blob_len("widget payload")?;
    let payload_bytes = reader.read_bytes(payload_len)?;
    let payload = if type_id == GALLERY_TYPE_ID && schema_version == GALLERY_SCHEMA_VERSION {
        let mut payload = Reader::new(payload_bytes);
        let columns = u16::decode(&mut payload, strings)?;
        let gap = Length::decode(&mut payload, strings)?;
        let items = Vec::<GalleryItem>::decode(&mut payload, strings)?;
        payload.ensure_end()?;
        WidgetPayload::Gallery {
            columns,
            gap,
            items,
        }
    } else if type_id == TABLE_TYPE_ID && schema_version == TABLE_SCHEMA_VERSION {
        let mut payload = Reader::new(payload_bytes);
        let columns = Vec::<TableColumn>::decode(&mut payload, strings)?;
        let rows = Vec::<TableRow>::decode(&mut payload, strings)?;
        let header_row_count = u16::decode(&mut payload, strings)?;
        payload.ensure_end()?;
        WidgetPayload::Table {
            columns,
            rows,
            header_row_count,
        }
    } else {
        WidgetPayload::Opaque {
            bytes: payload_bytes.to_vec(),
        }
    };
    let fallback = decode_fallback(reader, strings)?;
    Ok(CustomWidget {
        type_id,
        schema_version,
        payload,
        fallback,
    })
}

fn encode_fallback(
    fallback: &CustomFallback,
    writer: &mut Writer,
    strings: &StringIndex,
) -> Result<(), EncodeError> {
    fallback.accessible_text.encode(writer, strings)?;
    let mut flags = 0u64;
    if fallback.description.is_some() {
        flags |= 1 << 0;
    }
    if fallback.reserved_width.is_some() {
        flags |= 1 << 1;
    }
    if fallback.reserved_height.is_some() {
        flags |= 1 << 2;
    }
    if fallback.aspect_ratio.is_some() {
        flags |= 1 << 3;
    }
    writer.varint(flags);
    if let Some(description) = &fallback.description {
        description.encode(writer, strings)?;
    }
    if let Some(width) = fallback.reserved_width {
        width.encode(writer, strings)?;
    }
    if let Some(height) = fallback.reserved_height {
        height.encode(writer, strings)?;
    }
    if let Some(ratio) = fallback.aspect_ratio {
        ratio.encode(writer, strings)?;
    }
    Ok(())
}

fn decode_fallback(
    reader: &mut Reader<'_>,
    strings: &StringTable,
) -> Result<CustomFallback, DecodeError> {
    let accessible_text = String::decode(reader, strings)?;
    let flags = reader.varint()?;
    if flags & !0b1111 != 0 {
        return Err(DecodeError::UnknownFlags {
            context: "custom widget fallback",
            flags,
        });
    }
    Ok(CustomFallback {
        accessible_text,
        description: if flags & 1 != 0 {
            Some(String::decode(reader, strings)?)
        } else {
            None
        },
        reserved_width: if flags & 2 != 0 {
            Some(Fixed256::decode(reader, strings)?)
        } else {
            None
        },
        reserved_height: if flags & 4 != 0 {
            Some(Fixed256::decode(reader, strings)?)
        } else {
            None
        },
        aspect_ratio: if flags & 8 != 0 {
            Some(crate::model::geometry::AspectRatio::decode(
                reader, strings,
            )?)
        } else {
            None
        },
    })
}

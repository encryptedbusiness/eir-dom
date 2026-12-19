//! CSS property value parsing. Shorthands expand to typed longhand entries;
//! unsupported or malformed declarations are dropped with a warning.

use crate::model::{
    BackgroundRepeat, BackgroundSize, BorderStyle, Color, ContainerType, Corners, Dimension,
    Direction, Display, Edges, Fixed256, FlexDirection, FlexWrap, FontStyle, FontWeight,
    GridAutoFlow, GridPlacement, GridTrack, ImageRendering, JustifyContent, Length, LineHeight,
    ObjectFit, Overflow, OverflowWrap, Position, Position2D, TextAlign, TextTransform,
    VerticalAlign, Visibility, WhiteSpace, WordBreak,
};

use super::{EntryValue, KEYS, LonghandValue, ParsedProperty, PropertyEntry, WideKeyword};
use crate::compiler::values::{
    self, ColorValue, Tok, parse_color, parse_dimension, parse_edges, parse_font_families,
    parse_length, parse_number, parse_number_or_percentage, parse_percentage, parse_position,
    significant, split_commas,
};

type EntryList = Vec<(&'static str, LonghandValue)>;

fn push(out: &mut EntryList, key: &'static str, value: LonghandValue) {
    out.push((key, value));
}

fn known_key_for(name: &str) -> Option<&'static str> {
    KEYS.iter().copied().find(|key| *key == name)
}

fn shorthand_longhands(name: &str) -> Option<Vec<&'static str>> {
    let keys: &[&'static str] = match name {
        "margin" => &["margin-top", "margin-right", "margin-bottom", "margin-left"],
        "padding" => &[
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ],
        "inset" => &["top", "right", "bottom", "left"],
        "border" => &[
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
        ],
        "border-top" => &["border-top-width", "border-top-style", "border-top-color"],
        "border-right" => &[
            "border-right-width",
            "border-right-style",
            "border-right-color",
        ],
        "border-bottom" => &[
            "border-bottom-width",
            "border-bottom-style",
            "border-bottom-color",
        ],
        "border-left" => &[
            "border-left-width",
            "border-left-style",
            "border-left-color",
        ],
        "border-width" => &[
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
        ],
        "border-style" => &[
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
        ],
        "border-color" => &[
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
        ],
        "border-radius" => &[
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
        ],
        "overflow" => &["overflow-x", "overflow-y"],
        "gap" => &["row-gap", "column-gap"],
        "flex" => &["flex-grow", "flex-shrink", "flex-basis"],
        "grid-column" => &["grid-column-start", "grid-column-end"],
        "grid-row" => &["grid-row-start", "grid-row-end"],
        "font" => &[
            "font-family",
            "font-size",
            "font-weight",
            "font-style",
            "line-height",
        ],
        "text-decoration" => &[
            "text-decoration-underline",
            "text-decoration-overline",
            "text-decoration-line-through",
            "text-decoration-color",
        ],
        "background" => &[
            "background-color",
            "background-image",
            "background-repeat",
            "background-position-x",
            "background-position-y",
            "background-size",
        ],
        "background-position" => &["background-position-x", "background-position-y"],
        "container" => &["container-type", "container-name"],
        "object-position" => &["object-position-x", "object-position-y"],
        "place-content" => &["align-content", "justify-content"],
        "place-items" => &["align-items"],
        "place-self" => &["align-self"],
        _ => return None,
    };
    Some(keys.to_vec())
}

fn all_longhands(name: &str) -> Option<Vec<&'static str>> {
    if let Some(key) = known_key_for(name) {
        return Some(vec![key]);
    }
    shorthand_longhands(name)
}

fn wide_keyword(name: &str) -> Option<WideKeyword> {
    Some(match name {
        "inherit" => WideKeyword::Inherit,
        "initial" => WideKeyword::Initial,
        "unset" => WideKeyword::Unset,
        "revert" | "revert-layer" => WideKeyword::Revert,
        _ => return None,
    })
}

/// Parses a CSS declaration into typed longhand entries.
pub(crate) fn parse_property(name: &str, tokens: &[Tok]) -> ParsedProperty {
    let name = name.to_ascii_lowercase();
    let mut out = ParsedProperty::new();
    let sig = significant(tokens);
    if sig.is_empty() {
        return out;
    }
    if name.starts_with("--") {
        return out;
    }
    let Some(keys) = all_longhands(&name) else {
        out.warn(format!("unsupported CSS property `{name}`"));
        return out;
    };

    if sig.len() == 1
        && let Some(keyword) = sig[0].ident().and_then(wide_keyword)
    {
        for key in keys {
            out.push_wide(key, keyword);
        }
        return out;
    }

    match parse_entries(&name, &sig) {
        Some(entries) => {
            for (key, value) in entries {
                out.entries.push(PropertyEntry {
                    key,
                    value: EntryValue::Value(value),
                });
            }
        }
        None => out.warn(format!("invalid value for `{name}`")),
    }
    out
}

fn parse_entries(name: &str, sig: &[&Tok]) -> Option<EntryList> {
    let mut out: EntryList = Vec::new();
    match name {
        "display" => parse_display(sig, &mut out)?,
        "position" => {
            let value = ident_match(sig, |name| match name {
                "static" => Some(Position::Static),
                "relative" => Some(Position::Relative),
                "absolute" => Some(Position::Absolute),
                "fixed" => Some(Position::Fixed),
                "sticky" => Some(Position::Sticky),
                _ => None,
            })?;
            push(&mut out, "position", LonghandValue::Position(value));
        }
        "box-sizing" => {
            let value = ident_match(sig, |name| match name {
                "content-box" => Some(crate::model::BoxSizing::ContentBox),
                "border-box" => Some(crate::model::BoxSizing::BorderBox),
                _ => None,
            })?;
            push(&mut out, "box-sizing", LonghandValue::BoxSizing(value));
        }
        "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height" => {
            let value = single_dimension(sig)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("width"),
                LonghandValue::Dimension(value),
            );
        }
        "top" | "right" | "bottom" | "left" => {
            let value = single_dimension(sig)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("top"),
                LonghandValue::Dimension(value),
            );
        }
        "inset" => {
            let sides = parse_edges(sig, parse_dimension_or_auto)?;
            push_edges_dimension(&mut out, sides, InsetsOrMargins::Insets);
        }
        "margin" => {
            let sides = parse_edges(sig, parse_dimension_or_auto)?;
            push_edges_dimension(&mut out, sides, InsetsOrMargins::Margins);
        }
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
            let value = single_dimension(sig)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("margin-top"),
                LonghandValue::Dimension(value),
            );
        }
        "padding" => {
            let sides = parse_edges(sig, parse_length)?;
            push_edges_length(&mut out, sides, PaddingOrBorder::Padding);
        }
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
            let value = single_value(sig, parse_length)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("padding-top"),
                LonghandValue::Length(value),
            );
        }
        "border" => {
            let (width, style, color) = parse_border(sig)?;
            for side in ["top", "right", "bottom", "left"] {
                push_border_side(&mut out, side, width, style, color.clone());
            }
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let side = name.strip_prefix("border-").unwrap_or("top");
            let (width, style, color) = parse_border(sig)?;
            push_border_side(&mut out, side, width, style, color);
        }
        "border-width" => {
            let sides = parse_edges(sig, parse_border_width)?;
            for (key, value) in side_border_width_entries(sides) {
                push(&mut out, key, LonghandValue::Length(value));
            }
        }
        "border-style" => {
            let sides = parse_edges(sig, parse_border_style)?;
            for (key, value) in side_border_style_entries(sides) {
                push(&mut out, key, LonghandValue::BorderStyle(value));
            }
        }
        "border-color" => {
            let sides = parse_edges(sig, parse_border_color_value)?;
            for (key, value) in side_border_color_entries(sides) {
                push(&mut out, key, value);
            }
        }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            let value = single_value(sig, parse_border_width)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("border-top-width"),
                LonghandValue::Length(value),
            );
        }
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            let value = single_value(sig, parse_border_style)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("border-top-style"),
                LonghandValue::BorderStyle(value),
            );
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            let value = single_value(sig, parse_border_color_value)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("border-top-color"),
                value,
            );
        }
        "border-radius" => {
            let first = before_slash(sig);
            if first.is_empty() {
                return None;
            }
            let values: Vec<&Tok> = first.to_vec();
            // Reject elliptical radii (`a / b`) instead of silently dropping
            // the vertical radius.
            if has_top_level_delim(sig, '/') {
                return None;
            }
            let corners = parse_corners_from(&values, parse_length)?;
            push_corners_length(&mut out, corners, CornerKind::Radius);
        }
        "border-top-left-radius"
        | "border-top-right-radius"
        | "border-bottom-right-radius"
        | "border-bottom-left-radius" => {
            let value = single_value(before_slash(sig), parse_length)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("border-top-left-radius"),
                LonghandValue::Length(value),
            );
        }
        "overflow" => match sig {
            [single] => {
                let value = parse_overflow(single)?;
                push(&mut out, "overflow-x", LonghandValue::Overflow(value));
                push(&mut out, "overflow-y", LonghandValue::Overflow(value));
            }
            [x, y] => {
                let x = parse_overflow(x)?;
                let y = parse_overflow(y)?;
                push(&mut out, "overflow-x", LonghandValue::Overflow(x));
                push(&mut out, "overflow-y", LonghandValue::Overflow(y));
            }
            _ => return None,
        },
        "overflow-x" | "overflow-y" => {
            let value = single_value(sig, parse_overflow)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("overflow-x"),
                LonghandValue::Overflow(value),
            );
        }
        "visibility" => {
            let value = ident_match(sig, |name| match name {
                "visible" => Some(Visibility::Visible),
                "hidden" => Some(Visibility::Hidden),
                "collapse" => Some(Visibility::Collapse),
                _ => None,
            })?;
            push(&mut out, "visibility", LonghandValue::Visibility(value));
        }
        "opacity" => {
            let value = single_value(sig, parse_number_or_percentage)?;
            push(
                &mut out,
                "opacity",
                LonghandValue::Fixed256(Fixed256::from_number(value.clamp(0.0, 1.0))),
            );
        }
        "z-index" => {
            let value = if sig.len() == 1 && sig[0].ident() == Some("auto") {
                None
            } else {
                Some(single_value(sig, parse_integer)?)
            };
            push(&mut out, "z-index", LonghandValue::OptionI32(value));
        }
        "flex-direction" => {
            let value = ident_match(sig, |name| match name {
                "row" => Some(FlexDirection::Row),
                "row-reverse" => Some(FlexDirection::RowReverse),
                "column" => Some(FlexDirection::Column),
                "column-reverse" => Some(FlexDirection::ColumnReverse),
                _ => None,
            })?;
            push(
                &mut out,
                "flex-direction",
                LonghandValue::FlexDirection(value),
            );
        }
        "flex-wrap" => {
            let value = ident_match(sig, |name| match name {
                "nowrap" => Some(FlexWrap::NoWrap),
                "wrap" => Some(FlexWrap::Wrap),
                "wrap-reverse" => Some(FlexWrap::WrapReverse),
                _ => None,
            })?;
            push(&mut out, "flex-wrap", LonghandValue::FlexWrap(value));
        }
        "justify-content" => {
            let value = single_ident(sig).and_then(parse_justify_content)?;
            push(
                &mut out,
                "justify-content",
                LonghandValue::JustifyContent(value),
            );
        }
        "align-items" => {
            let value = single_ident(sig).and_then(parse_align_items)?;
            push(&mut out, "align-items", LonghandValue::AlignItems(value));
        }
        "align-self" => {
            let value = single_ident(sig).and_then(parse_align_self)?;
            push(&mut out, "align-self", LonghandValue::AlignSelf(value));
        }
        "align-content" => {
            let value = single_ident(sig).and_then(parse_align_content)?;
            push(
                &mut out,
                "align-content",
                LonghandValue::AlignContent(value),
            );
        }
        "place-content" | "place-items" | "place-self" => {
            // Only the single-value form maps cleanly onto EIR's one-axis
            // alignment properties; ignore the two-axis form with a warning.
            if sig.len() != 1 {
                return None;
            }
            let (first, second, kind) = match name {
                "place-content" => ("align-content", "justify-content", 0),
                "place-items" => ("align-items", "align-items", 1),
                _ => ("align-self", "align-self", 2),
            };
            let value = single_ident(sig)?;
            match kind {
                0 => {
                    let align = parse_align_content(value)?;
                    let justify = parse_justify_content(value)?;
                    push(&mut out, first, LonghandValue::AlignContent(align));
                    push(&mut out, second, LonghandValue::JustifyContent(justify));
                }
                1 => {
                    let items = parse_align_items(value)?;
                    push(&mut out, first, LonghandValue::AlignItems(items));
                }
                _ => {
                    let align = parse_align_self(value)?;
                    push(&mut out, first, LonghandValue::AlignSelf(align));
                }
            }
        }
        "row-gap" | "column-gap" => {
            let value = single_value(sig, parse_gap)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("row-gap"),
                LonghandValue::Length(value),
            );
        }
        "gap" => match sig {
            [single] => {
                let value = parse_gap(single)?;
                push(&mut out, "row-gap", LonghandValue::Length(value));
                push(&mut out, "column-gap", LonghandValue::Length(value));
            }
            [row, column] => {
                let row = parse_gap(row)?;
                let column = parse_gap(column)?;
                push(&mut out, "row-gap", LonghandValue::Length(row));
                push(&mut out, "column-gap", LonghandValue::Length(column));
            }
            _ => return None,
        },
        "flex-grow" | "flex-shrink" => {
            let value = single_value(sig, parse_number)?;
            if value < 0.0 {
                return None;
            }
            push(
                &mut out,
                known_key_for(name).unwrap_or("flex-grow"),
                LonghandValue::Fixed256(Fixed256::from_number(value)),
            );
        }
        "flex-basis" => {
            let value = if sig.len() == 1 && matches!(sig[0].ident(), Some("auto" | "content")) {
                Dimension::Auto
            } else {
                single_dimension(sig)?
            };
            push(&mut out, "flex-basis", LonghandValue::Dimension(value));
        }
        "flex" => parse_flex(sig, &mut out)?,
        "order" => {
            let value = single_value(sig, parse_integer)?;
            push(&mut out, "order", LonghandValue::OptionI32(Some(value)));
        }
        "grid-template-columns" | "grid-template-rows" => {
            let tracks = parse_grid_tracks(sig)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("grid-template-columns"),
                LonghandValue::GridTracks(tracks),
            );
        }
        "grid-auto-flow" => {
            let mut row = None;
            let mut dense = false;
            for token in sig {
                match token.ident() {
                    Some("row") => row = Some(true),
                    Some("column") => row = Some(false),
                    Some("dense") => dense = true,
                    _ => return None,
                }
            }
            let flow = match (row.unwrap_or(true), dense) {
                (true, false) => GridAutoFlow::Row,
                (true, true) => GridAutoFlow::RowDense,
                (false, false) => GridAutoFlow::Column,
                (false, true) => GridAutoFlow::ColumnDense,
            };
            push(
                &mut out,
                "grid-auto-flow",
                LonghandValue::GridAutoFlow(flow),
            );
        }
        "grid-column" | "grid-row" => {
            let parts = split_delim(sig, '/');
            if parts.is_empty() || parts.len() > 2 {
                return None;
            }
            let start = parse_grid_placement(parts[0])?;
            let end = match parts.get(1) {
                Some(part) => parse_grid_placement(part)?,
                None => GridPlacement::Auto,
            };
            let prefix = if name == "grid-column" {
                "grid-column"
            } else {
                "grid-row"
            };
            let start_key = if prefix == "grid-column" {
                "grid-column-start"
            } else {
                "grid-row-start"
            };
            let end_key = if prefix == "grid-column" {
                "grid-column-end"
            } else {
                "grid-row-end"
            };
            push(&mut out, start_key, LonghandValue::GridPlacement(start));
            push(&mut out, end_key, LonghandValue::GridPlacement(end));
        }
        "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end" => {
            let value = parse_grid_placement(sig)?;
            push(
                &mut out,
                known_key_for(name).unwrap_or("grid-column-start"),
                LonghandValue::GridPlacement(value),
            );
        }
        "float" => {
            let value = ident_match(sig, |name| match name {
                "none" => Some(crate::model::Float::None),
                "left" => Some(crate::model::Float::Left),
                "right" => Some(crate::model::Float::Right),
                "inline-start" => Some(crate::model::Float::InlineStart),
                "inline-end" => Some(crate::model::Float::InlineEnd),
                _ => None,
            })?;
            push(&mut out, "float", LonghandValue::Float(value));
        }
        "clear" => {
            let value = ident_match(sig, |name| match name {
                "none" => Some(crate::model::Clear::None),
                "left" => Some(crate::model::Clear::Left),
                "right" => Some(crate::model::Clear::Right),
                "both" => Some(crate::model::Clear::Both),
                "inline-start" => Some(crate::model::Clear::InlineStart),
                "inline-end" => Some(crate::model::Clear::InlineEnd),
                _ => None,
            })?;
            push(&mut out, "clear", LonghandValue::Clear(value));
        }
        "aspect-ratio" => {
            let value = values::parse_aspect_ratio(&tokens_to_vec(sig))?;
            push(
                &mut out,
                "aspect-ratio",
                LonghandValue::OptionAspectRatio(value),
            );
        }
        "font-family" => {
            let families = parse_font_families(&tokens_to_vec(sig))?;
            push(
                &mut out,
                "font-family",
                LonghandValue::FontFamilies(families),
            );
        }
        "font-size" => {
            let value = single_value(sig, parse_font_size)?;
            push(&mut out, "font-size", LonghandValue::Length(value));
        }
        "font-weight" => {
            let value = single_value(sig, parse_font_weight)?;
            push(&mut out, "font-weight", LonghandValue::FontWeight(value));
        }
        "font-style" => {
            let value = ident_match(sig, |name| match name {
                "normal" => Some(FontStyle::Normal),
                "italic" => Some(FontStyle::Italic),
                "oblique" => Some(FontStyle::Oblique),
                _ => None,
            })?;
            push(&mut out, "font-style", LonghandValue::FontStyle(value));
        }
        "line-height" => {
            let value = single_value(sig, parse_line_height)?;
            push(&mut out, "line-height", LonghandValue::LineHeight(value));
        }
        "font" => parse_font_shorthand(sig, &mut out)?,
        "letter-spacing" | "word-spacing" => {
            let value = if sig.len() == 1 && sig[0].ident() == Some("normal") {
                Length::zero()
            } else {
                single_value(sig, parse_length)?
            };
            push(
                &mut out,
                known_key_for(name).unwrap_or("letter-spacing"),
                LonghandValue::Length(value),
            );
        }
        "text-align" => {
            let value = ident_match(sig, |name| match name {
                "start" => Some(TextAlign::Start),
                "end" => Some(TextAlign::End),
                "left" => Some(TextAlign::Left),
                "right" => Some(TextAlign::Right),
                "center" => Some(TextAlign::Center),
                "justify" => Some(TextAlign::Justify),
                _ => None,
            })?;
            push(&mut out, "text-align", LonghandValue::TextAlign(value));
        }
        "text-decoration" => parse_text_decoration(sig, &mut out)?,
        "text-decoration-line" => {
            let mut underline = false;
            let mut overline = false;
            let mut line_through = false;
            for token in sig {
                match token.ident() {
                    Some("none") => {}
                    Some("underline") => underline = true,
                    Some("overline") => overline = true,
                    Some("line-through") => line_through = true,
                    _ => return None,
                }
            }
            push(
                &mut out,
                "text-decoration-underline",
                LonghandValue::Bool(underline),
            );
            push(
                &mut out,
                "text-decoration-overline",
                LonghandValue::Bool(overline),
            );
            push(
                &mut out,
                "text-decoration-line-through",
                LonghandValue::Bool(line_through),
            );
        }
        "text-decoration-color" => {
            let value = single_value(sig, parse_color)?;
            let color = match value {
                ColorValue::Color(color) => Some(color),
                ColorValue::CurrentColor => None,
            };
            push(
                &mut out,
                "text-decoration-color",
                LonghandValue::OptionColor(color),
            );
        }
        "text-transform" => {
            let value = ident_match(sig, |name| match name {
                "none" => Some(TextTransform::None),
                "capitalize" => Some(TextTransform::Capitalize),
                "uppercase" => Some(TextTransform::Uppercase),
                "lowercase" => Some(TextTransform::Lowercase),
                _ => None,
            })?;
            push(
                &mut out,
                "text-transform",
                LonghandValue::TextTransform(value),
            );
        }
        "white-space" => {
            let value = ident_match(sig, |name| match name {
                "normal" => Some(WhiteSpace::Normal),
                "nowrap" => Some(WhiteSpace::NoWrap),
                "pre" => Some(WhiteSpace::Pre),
                "pre-wrap" => Some(WhiteSpace::PreWrap),
                "pre-line" => Some(WhiteSpace::PreLine),
                "break-spaces" => Some(WhiteSpace::BreakSpaces),
                _ => None,
            })?;
            push(&mut out, "white-space", LonghandValue::WhiteSpace(value));
        }
        "word-break" => {
            let value = ident_match(sig, |name| match name {
                "normal" => Some(WordBreak::Normal),
                "break-all" => Some(WordBreak::BreakAll),
                "keep-all" => Some(WordBreak::KeepAll),
                "break-word" => Some(WordBreak::BreakWord),
                _ => None,
            })?;
            push(&mut out, "word-break", LonghandValue::WordBreak(value));
        }
        "overflow-wrap" => {
            let value = ident_match(sig, |name| match name {
                "normal" => Some(OverflowWrap::Normal),
                "break-word" => Some(OverflowWrap::BreakWord),
                "anywhere" => Some(OverflowWrap::Anywhere),
                _ => None,
            })?;
            push(
                &mut out,
                "overflow-wrap",
                LonghandValue::OverflowWrap(value),
            );
        }
        "direction" => {
            let value = ident_match(sig, |name| match name {
                "ltr" => Some(Direction::Ltr),
                "rtl" => Some(Direction::Rtl),
                _ => None,
            })?;
            push(&mut out, "direction", LonghandValue::Direction(value));
        }
        "text-indent" => {
            let value = single_value(sig, parse_length)?;
            push(&mut out, "text-indent", LonghandValue::Length(value));
        }
        "vertical-align" => {
            let value = single_value(sig, parse_vertical_align)?;
            push(
                &mut out,
                "vertical-align",
                LonghandValue::VerticalAlign(value),
            );
        }
        "color" => {
            let value = single_value(sig, parse_color)?;
            push(
                &mut out,
                "color",
                match value {
                    ColorValue::Color(color) => LonghandValue::Color(color),
                    ColorValue::CurrentColor => LonghandValue::CurrentColor,
                },
            );
        }
        "background-color" => {
            let value = single_value(sig, parse_color)?;
            push(
                &mut out,
                "background-color",
                match value {
                    ColorValue::Color(color) => LonghandValue::Color(color),
                    ColorValue::CurrentColor => LonghandValue::CurrentColor,
                },
            );
        }
        "background-image" => {
            let value = parse_background_image(sig);
            push(
                &mut out,
                "background-image",
                LonghandValue::OptionString(value),
            );
        }
        "background-repeat" => {
            let value = parse_background_repeat(sig)?;
            push(
                &mut out,
                "background-repeat",
                LonghandValue::BackgroundRepeat(value),
            );
        }
        "background-position" => {
            let position = parse_position(&tokens_to_vec(sig))?;
            push(
                &mut out,
                "background-position-x",
                LonghandValue::Length(position.x),
            );
            push(
                &mut out,
                "background-position-y",
                LonghandValue::Length(position.y),
            );
        }
        "background-size" => {
            let value = parse_background_size(sig)?;
            push(
                &mut out,
                "background-size",
                LonghandValue::BackgroundSize(value),
            );
        }
        "background" => parse_background_shorthand(sig, &mut out)?,
        "container-type" => {
            let value = ident_match(sig, |name| match name {
                "normal" => Some(ContainerType::Normal),
                "size" => Some(ContainerType::Size),
                "inline-size" => Some(ContainerType::InlineSize),
                _ => None,
            })?;
            push(
                &mut out,
                "container-type",
                LonghandValue::ContainerType(value),
            );
        }
        "container-name" => {
            let value = if sig.len() == 1 && sig[0].ident() == Some("none") {
                None
            } else if sig.len() == 1 {
                Some(single_ident(sig)?.to_string())
            } else {
                return None;
            };
            push(
                &mut out,
                "container-name",
                LonghandValue::OptionString(value),
            );
        }
        "container" => parse_container_shorthand(sig, &mut out)?,
        "object-fit" => {
            let value = ident_match(sig, |name| match name {
                "fill" => Some(ObjectFit::Fill),
                "contain" => Some(ObjectFit::Contain),
                "cover" => Some(ObjectFit::Cover),
                "none" => Some(ObjectFit::None),
                "scale-down" => Some(ObjectFit::ScaleDown),
                _ => None,
            })?;
            push(&mut out, "object-fit", LonghandValue::ObjectFit(value));
        }
        "object-position" => {
            let position = parse_position(&tokens_to_vec(sig))?;
            push(
                &mut out,
                "object-position-x",
                LonghandValue::Length(position.x),
            );
            push(
                &mut out,
                "object-position-y",
                LonghandValue::Length(position.y),
            );
        }
        "image-rendering" => {
            let value = ident_match(sig, |name| match name {
                "auto" => Some(ImageRendering::Auto),
                "smooth" => Some(ImageRendering::Smooth),
                "high-quality" => Some(ImageRendering::HighQuality),
                "pixelated" | "crisp-edges" => Some(ImageRendering::Pixelated),
                _ => None,
            })?;
            push(
                &mut out,
                "image-rendering",
                LonghandValue::ImageRendering(value),
            );
        }
        _ => return None,
    }
    Some(out)
}

fn tokens_to_vec(sig: &[&Tok]) -> Vec<Tok> {
    sig.iter().map(|token| (*token).clone()).collect()
}

fn single_value<'a, T>(sig: &'a [&'a Tok], parse: impl Fn(&Tok) -> Option<T>) -> Option<T> {
    if sig.len() == 1 { parse(sig[0]) } else { None }
}

fn single_ident<'a>(sig: &[&'a Tok]) -> Option<&'a str> {
    if sig.len() == 1 { sig[0].ident() } else { None }
}

fn ident_match<'a, T>(sig: &'a [&'a Tok], parse: impl Fn(&str) -> Option<T>) -> Option<T> {
    let name = single_ident(sig)?;
    parse(name)
}

fn parse_integer(token: &Tok) -> Option<i32> {
    let value = parse_number(token)?;
    if value.fract() != 0.0 || !value.is_finite() {
        return None;
    }
    Some(value as i32)
}

fn parse_dimension_or_auto(token: &Tok) -> Option<Dimension> {
    if token.ident() == Some("auto") {
        Some(Dimension::Auto)
    } else {
        parse_dimension(token)
    }
}

fn single_dimension(sig: &[&Tok]) -> Option<Dimension> {
    if sig.len() != 1 {
        return None;
    }
    let token = sig[0];
    if matches!(
        token.ident(),
        Some("auto" | "none" | "min-content" | "max-content" | "fit-content")
    ) {
        return Some(Dimension::Auto);
    }
    parse_dimension(token)
}

enum InsetsOrMargins {
    Insets,
    Margins,
}

fn push_edges_dimension(out: &mut EntryList, sides: Edges<Dimension>, kind: InsetsOrMargins) {
    match kind {
        InsetsOrMargins::Insets => {
            push(out, "top", LonghandValue::Dimension(sides.top));
            push(out, "right", LonghandValue::Dimension(sides.right));
            push(out, "bottom", LonghandValue::Dimension(sides.bottom));
            push(out, "left", LonghandValue::Dimension(sides.left));
        }
        InsetsOrMargins::Margins => {
            push(out, "margin-top", LonghandValue::Dimension(sides.top));
            push(out, "margin-right", LonghandValue::Dimension(sides.right));
            push(out, "margin-bottom", LonghandValue::Dimension(sides.bottom));
            push(out, "margin-left", LonghandValue::Dimension(sides.left));
        }
    }
}

enum PaddingOrBorder {
    Padding,
}

fn push_edges_length(out: &mut EntryList, sides: Edges<Length>, kind: PaddingOrBorder) {
    match kind {
        PaddingOrBorder::Padding => {
            push(out, "padding-top", LonghandValue::Length(sides.top));
            push(out, "padding-right", LonghandValue::Length(sides.right));
            push(out, "padding-bottom", LonghandValue::Length(sides.bottom));
            push(out, "padding-left", LonghandValue::Length(sides.left));
        }
    }
}

fn side_border_width_entries(sides: Edges<Length>) -> [(&'static str, Length); 4] {
    [
        ("border-top-width", sides.top),
        ("border-right-width", sides.right),
        ("border-bottom-width", sides.bottom),
        ("border-left-width", sides.left),
    ]
}

fn side_border_style_entries(sides: Edges<BorderStyle>) -> [(&'static str, BorderStyle); 4] {
    [
        ("border-top-style", sides.top),
        ("border-right-style", sides.right),
        ("border-bottom-style", sides.bottom),
        ("border-left-style", sides.left),
    ]
}

fn side_border_color_entries(sides: Edges<LonghandValue>) -> [(&'static str, LonghandValue); 4] {
    [
        ("border-top-color", sides.top),
        ("border-right-color", sides.right),
        ("border-bottom-color", sides.bottom),
        ("border-left-color", sides.left),
    ]
}

fn push_border_side(
    out: &mut EntryList,
    side: &str,
    width: Length,
    style: BorderStyle,
    color: LonghandValue,
) {
    let (width_key, style_key, color_key): (&'static str, &'static str, &'static str) = match side {
        "top" => ("border-top-width", "border-top-style", "border-top-color"),
        "right" => (
            "border-right-width",
            "border-right-style",
            "border-right-color",
        ),
        "bottom" => (
            "border-bottom-width",
            "border-bottom-style",
            "border-bottom-color",
        ),
        _ => (
            "border-left-width",
            "border-left-style",
            "border-left-color",
        ),
    };
    push(out, width_key, LonghandValue::Length(width));
    push(out, style_key, LonghandValue::BorderStyle(style));
    push(out, color_key, color);
}

fn parse_border(sig: &[&Tok]) -> Option<(Length, BorderStyle, LonghandValue)> {
    if sig.is_empty() || sig.len() > 3 {
        return None;
    }
    let mut width = None;
    let mut style = None;
    let mut color = None;
    for token in sig {
        if width.is_none()
            && let Some(value) = parse_border_width(token)
        {
            width = Some(value);
            continue;
        }
        if style.is_none()
            && let Some(value) = parse_border_style(token)
        {
            style = Some(value);
            continue;
        }
        if color.is_none()
            && let Some(value) = parse_color(token)
        {
            color = Some(match value {
                ColorValue::Color(color) => LonghandValue::Color(color),
                ColorValue::CurrentColor => LonghandValue::CurrentColor,
            });
            continue;
        }
        return None;
    }
    Some((
        width.unwrap_or_else(|| Length::px(3.0)),
        style.unwrap_or(BorderStyle::None),
        color.unwrap_or(LonghandValue::CurrentColor),
    ))
}

fn parse_border_width(token: &Tok) -> Option<Length> {
    match token.ident() {
        Some("thin") => Some(Length::px(1.0)),
        Some("medium") => Some(Length::px(3.0)),
        Some("thick") => Some(Length::px(5.0)),
        _ => parse_length(token),
    }
}

fn parse_border_style(token: &Tok) -> Option<BorderStyle> {
    Some(match token.ident()? {
        "none" => BorderStyle::None,
        "hidden" => BorderStyle::Hidden,
        "solid" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        "groove" => BorderStyle::Groove,
        "ridge" => BorderStyle::Ridge,
        "inset" => BorderStyle::Inset,
        "outset" => BorderStyle::Outset,
        _ => return None,
    })
}

fn parse_border_color_value(token: &Tok) -> Option<LonghandValue> {
    parse_color(token).map(|value| match value {
        ColorValue::Color(color) => LonghandValue::Color(color),
        ColorValue::CurrentColor => LonghandValue::CurrentColor,
    })
}

fn before_slash<'a>(sig: &'a [&'a Tok]) -> &'a [&'a Tok] {
    let mut end = sig.len();
    for (index, token) in sig.iter().enumerate() {
        if matches!(token, Tok::Delim('/')) {
            end = index;
            break;
        }
    }
    &sig[..end]
}

fn has_top_level_delim(sig: &[&Tok], delim: char) -> bool {
    sig.iter()
        .any(|token| matches!(token, Tok::Delim(value) if *value == delim))
}

fn parse_corners_from<T: Clone>(
    tokens: &[&Tok],
    parse: impl Fn(&Tok) -> Option<T>,
) -> Option<Corners<T>> {
    let values: Vec<T> = tokens
        .iter()
        .map(|token| parse(token))
        .collect::<Option<_>>()?;
    Some(match values.as_slice() {
        [all] => Corners::splat(all.clone()),
        [first, second] => {
            Corners::new(first.clone(), second.clone(), first.clone(), second.clone())
        }
        [first, second, third] => {
            Corners::new(first.clone(), second.clone(), third.clone(), second.clone())
        }
        [first, second, third, fourth] => {
            Corners::new(first.clone(), second.clone(), third.clone(), fourth.clone())
        }
        _ => return None,
    })
}

enum CornerKind {
    Radius,
}

fn push_corners_length(out: &mut EntryList, corners: Corners<Length>, kind: CornerKind) {
    match kind {
        CornerKind::Radius => {
            push(
                out,
                "border-top-left-radius",
                LonghandValue::Length(corners.top_left),
            );
            push(
                out,
                "border-top-right-radius",
                LonghandValue::Length(corners.top_right),
            );
            push(
                out,
                "border-bottom-right-radius",
                LonghandValue::Length(corners.bottom_right),
            );
            push(
                out,
                "border-bottom-left-radius",
                LonghandValue::Length(corners.bottom_left),
            );
        }
    }
}

fn parse_overflow(token: &Tok) -> Option<Overflow> {
    Some(match token.ident()? {
        "visible" => Overflow::Visible,
        "hidden" => Overflow::Hidden,
        "clip" => Overflow::Clip,
        "scroll" => Overflow::Scroll,
        "auto" => Overflow::Auto,
        _ => return None,
    })
}

fn parse_justify_content(name: &str) -> Option<JustifyContent> {
    Some(match name {
        "flex-start" => JustifyContent::FlexStart,
        "flex-end" => JustifyContent::FlexEnd,
        "center" => JustifyContent::Center,
        "space-between" => JustifyContent::SpaceBetween,
        "space-around" => JustifyContent::SpaceAround,
        "space-evenly" => JustifyContent::SpaceEvenly,
        "start" => JustifyContent::Start,
        "end" => JustifyContent::End,
        "stretch" | "normal" => JustifyContent::FlexStart,
        _ => return None,
    })
}

fn parse_align_items(name: &str) -> Option<crate::model::AlignItems> {
    use crate::model::AlignItems;
    Some(match name {
        "stretch" | "normal" => AlignItems::Stretch,
        "flex-start" => AlignItems::FlexStart,
        "flex-end" => AlignItems::FlexEnd,
        "center" => AlignItems::Center,
        "baseline" => AlignItems::Baseline,
        "start" => AlignItems::Start,
        "end" => AlignItems::End,
        _ => return None,
    })
}

fn parse_align_self(name: &str) -> Option<crate::model::AlignSelf> {
    use crate::model::AlignSelf;
    if name == "auto" {
        return Some(AlignSelf::Auto);
    }
    Some(match name {
        "stretch" | "normal" => AlignSelf::Stretch,
        "flex-start" => AlignSelf::FlexStart,
        "flex-end" => AlignSelf::FlexEnd,
        "center" => AlignSelf::Center,
        "baseline" => AlignSelf::Baseline,
        "start" => AlignSelf::Start,
        "end" => AlignSelf::End,
        _ => return None,
    })
}

fn parse_align_content(name: &str) -> Option<crate::model::AlignContent> {
    use crate::model::AlignContent;
    Some(match name {
        "stretch" | "normal" => AlignContent::Stretch,
        "flex-start" => AlignContent::FlexStart,
        "flex-end" => AlignContent::FlexEnd,
        "center" => AlignContent::Center,
        "space-between" => AlignContent::SpaceBetween,
        "space-around" => AlignContent::SpaceAround,
        "space-evenly" => AlignContent::SpaceEvenly,
        "start" => AlignContent::Start,
        "end" => AlignContent::End,
        _ => return None,
    })
}

fn parse_gap(token: &Tok) -> Option<Length> {
    if token.ident() == Some("normal") {
        Some(Length::zero())
    } else {
        parse_length(token)
    }
}

fn parse_flex(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    if sig.len() == 1 && sig[0].ident() == Some("none") {
        push(out, "flex-grow", LonghandValue::Fixed256(Fixed256::ZERO));
        push(out, "flex-shrink", LonghandValue::Fixed256(Fixed256::ZERO));
        push(out, "flex-basis", LonghandValue::Dimension(Dimension::Auto));
        return Some(());
    }
    if sig.len() == 1 && sig[0].ident() == Some("auto") {
        push(out, "flex-grow", LonghandValue::Fixed256(Fixed256::ONE));
        push(out, "flex-shrink", LonghandValue::Fixed256(Fixed256::ONE));
        push(out, "flex-basis", LonghandValue::Dimension(Dimension::Auto));
        return Some(());
    }
    let mut numbers: Vec<f32> = Vec::new();
    let mut basis: Option<Dimension> = None;
    for token in sig {
        if let Some(value) = parse_number(token) {
            if value < 0.0 {
                return None;
            }
            numbers.push(value);
        } else if token.ident() == Some("auto") || token.ident() == Some("content") {
            basis = Some(Dimension::Auto);
        } else {
            let value = parse_length(token)?;
            basis = Some(Dimension::Length(value));
        }
    }
    if numbers.len() > 2 {
        return None;
    }
    let grow = numbers.first().copied().unwrap_or(1.0);
    let shrink = if numbers.len() >= 2 { numbers[1] } else { 1.0 };
    let basis = basis.unwrap_or_else(|| Dimension::Length(Length::percent(0.0)));
    push(
        out,
        "flex-grow",
        LonghandValue::Fixed256(Fixed256::from_number(grow)),
    );
    push(
        out,
        "flex-shrink",
        LonghandValue::Fixed256(Fixed256::from_number(shrink)),
    );
    push(out, "flex-basis", LonghandValue::Dimension(basis));
    Some(())
}

fn parse_grid_tracks(sig: &[&Tok]) -> Option<Vec<GridTrack>> {
    let mut tracks = Vec::new();
    for token in sig {
        match token {
            Tok::Ident(name) if name == "none" => {
                if sig.len() != 1 {
                    return None;
                }
                return Some(Vec::new());
            }
            Tok::Ident(name) if name == "auto" => tracks.push(GridTrack::Auto),
            Tok::Ident(name) if name == "min-content" => tracks.push(GridTrack::MinContent),
            Tok::Ident(name) if name == "max-content" => tracks.push(GridTrack::MaxContent),
            Tok::Dimension(value, unit) if unit.eq_ignore_ascii_case("fr") => {
                if *value < 0.0 {
                    return None;
                }
                tracks.push(GridTrack::Fr(Fixed256::from_number(*value)));
            }
            Tok::Square(_) => {
                // Line names are not modeled; ignore them.
            }
            Tok::Function(name, args) if name.eq_ignore_ascii_case("repeat") => {
                let args = significant(args);
                let parts = split_commas(&tokens_to_vec(&args));
                if parts.len() != 2 {
                    return None;
                }
                let count_sig = significant(&parts[0]);
                let count = match count_sig.as_slice() {
                    [Tok::Number(value)] if *value >= 1.0 && *value <= 1024.0 => {
                        (*value).round() as usize
                    }
                    [Tok::Ident(name)]
                        if name.eq_ignore_ascii_case("auto-fill")
                            || name.eq_ignore_ascii_case("auto-fit") =>
                    {
                        // Responsive repeats require a width at layout time; use
                        // one track and warn through the caller if needed.
                        1
                    }
                    _ => return None,
                };
                let inner_sig: Vec<&Tok> = significant(&parts[1]);
                let inner = parse_grid_tracks(&inner_sig)?;
                if inner.is_empty() {
                    return None;
                }
                for _ in 0..count {
                    tracks.extend(inner.iter().copied());
                }
            }
            Tok::Function(name, _) if name.eq_ignore_ascii_case("minmax") => {
                return None;
            }
            Tok::Function(name, args) if name.eq_ignore_ascii_case("fit-content") => {
                let args = significant(args);
                if args.len() == 1
                    && let Some(length) = parse_length(args[0])
                {
                    tracks.push(GridTrack::Fixed(length));
                } else {
                    return None;
                }
            }
            _ => {
                let length = parse_length(token)?;
                tracks.push(GridTrack::Fixed(length));
            }
        }
    }
    if tracks.is_empty() {
        return None;
    }
    Some(tracks)
}

fn split_delim<'a>(sig: &'a [&'a Tok], delim: char) -> Vec<&'a [&'a Tok]> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (index, token) in sig.iter().enumerate() {
        if matches!(token, Tok::Delim(value) if *value == delim) {
            parts.push(&sig[start..index]);
            start = index + 1;
        }
    }
    parts.push(&sig[start..]);
    parts
}

fn parse_grid_placement(tokens: &[&Tok]) -> Option<GridPlacement> {
    let sig: Vec<&Tok> = tokens
        .iter()
        .copied()
        .filter(|token| !token.is_trivia())
        .collect();
    match sig.as_slice() {
        [] => Some(GridPlacement::Auto),
        [token] if token.ident() == Some("auto") => Some(GridPlacement::Auto),
        [token] => {
            let value = parse_number(token)?;
            if value == 0.0 || value.fract() != 0.0 {
                return None;
            }
            if !(-32768.0..=32767.0).contains(&value) {
                return None;
            }
            Some(GridPlacement::Line(value as i16))
        }
        [first, second] if first.ident() == Some("span") => {
            let value = parse_number(second)?;
            if value < 1.0 || value.fract() != 0.0 || value > u16::MAX as f32 {
                return None;
            }
            Some(GridPlacement::Span(value as u16))
        }
        _ => None,
    }
}

fn parse_font_size(token: &Tok) -> Option<Length> {
    if let Some(name) = token.ident() {
        return Some(match name {
            "xx-small" => Length::px(9.0),
            "x-small" => Length::px(10.0),
            "small" => Length::px(13.0),
            "medium" => Length::px(16.0),
            "large" => Length::px(18.0),
            "x-large" => Length::px(24.0),
            "xx-large" => Length::px(32.0),
            "xxx-large" => Length::px(48.0),
            "larger" => Length::Em(Fixed256::from_number(1.2)),
            "smaller" => Length::Em(Fixed256::from_number(0.833)),
            _ => return None,
        });
    }
    parse_length(token)
}

fn parse_font_weight(token: &Tok) -> Option<FontWeight> {
    if let Some(name) = token.ident() {
        return Some(match name {
            "normal" => FontWeight::NORMAL,
            "bold" => FontWeight::BOLD,
            "bolder" => FontWeight(700),
            "lighter" => FontWeight(300),
            _ => return None,
        });
    }
    let value = parse_number(token)?;
    if !(1.0..=1000.0).contains(&value) {
        return None;
    }
    Some(FontWeight(value.round() as u16))
}

fn parse_line_height(token: &Tok) -> Option<LineHeight> {
    if token.ident() == Some("normal") {
        return Some(LineHeight::Normal);
    }
    if let Some(value) = parse_number(token) {
        if value < 0.0 {
            return None;
        }
        return Some(LineHeight::Number(Fixed256::from_number(value)));
    }
    if let Some(value) = parse_percentage(token) {
        if value < 0.0 {
            return None;
        }
        return Some(LineHeight::Number(Fixed256::from_number(value / 100.0)));
    }
    parse_length(token).map(LineHeight::Length)
}

fn parse_font_shorthand(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    // `<font-style> <font-weight> <font-size> [/ <line-height>] <font-family>`
    let mut size_index = None;
    for (index, token) in sig.iter().enumerate() {
        let is_size = match token {
            Tok::Dimension(..) | Tok::Percentage(_) => parse_font_size(token).is_some(),
            Tok::Ident(name) => matches!(
                name.as_str(),
                "xx-small"
                    | "x-small"
                    | "small"
                    | "medium"
                    | "large"
                    | "x-large"
                    | "xx-large"
                    | "xxx-large"
                    | "larger"
                    | "smaller"
            ),
            _ => false,
        };
        if is_size {
            size_index = Some(index);
            break;
        }
    }
    let size_index = size_index?;
    let mut style = FontStyle::Normal;
    let mut weight = FontWeight::NORMAL;
    for token in &sig[..size_index] {
        if let Some(value) = parse_font_weight(token) {
            weight = value;
        } else {
            let name = token.ident()?;
            match name {
                "italic" => style = FontStyle::Italic,
                "oblique" => style = FontStyle::Oblique,
                "normal" => style = FontStyle::Normal,
                _ => return None,
            }
        }
    }
    let size = parse_font_size(sig[size_index])?;
    let mut rest = size_index + 1;
    let mut line_height = LineHeight::Normal;
    if rest < sig.len() && matches!(sig[rest], Tok::Delim('/')) {
        rest += 1;
        let token = sig.get(rest)?;
        line_height = parse_line_height(token)?;
        rest += 1;
    }
    if rest >= sig.len() {
        return None;
    }
    let families_tokens = tokens_to_vec(&sig[rest..]);
    let families = parse_font_families(&families_tokens)?;
    push(out, "font-style", LonghandValue::FontStyle(style));
    push(out, "font-weight", LonghandValue::FontWeight(weight));
    push(out, "line-height", LonghandValue::LineHeight(line_height));
    push(out, "font-size", LonghandValue::Length(size));
    push(out, "font-family", LonghandValue::FontFamilies(families));
    Some(())
}

fn parse_vertical_align(token: &Tok) -> Option<VerticalAlign> {
    if let Some(name) = token.ident() {
        return Some(match name {
            "baseline" => VerticalAlign::Baseline,
            "top" => VerticalAlign::Top,
            "middle" => VerticalAlign::Middle,
            "bottom" => VerticalAlign::Bottom,
            "text-top" => VerticalAlign::TextTop,
            "text-bottom" => VerticalAlign::TextBottom,
            "sub" => VerticalAlign::Sub,
            "super" => VerticalAlign::Super,
            _ => return None,
        });
    }
    parse_length(token).map(VerticalAlign::Length)
}

fn parse_text_decoration(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    if sig.is_empty() {
        return None;
    }
    let mut underline = false;
    let mut overline = false;
    let mut line_through = false;
    let mut color: Option<Color> = None;
    let mut color_seen = false;
    for token in sig {
        if let Some(name) = token.ident() {
            match name {
                "none" => {}
                "underline" => underline = true,
                "overline" => overline = true,
                "line-through" => line_through = true,
                "solid" | "double" | "dotted" | "dashed" | "wavy" => {}
                "currentcolor" => {
                    color = None;
                    color_seen = true;
                }
                _ => return None,
            }
        } else {
            let value = parse_color(token)?;
            color = match value {
                ColorValue::Color(color) => Some(color),
                ColorValue::CurrentColor => None,
            };
            color_seen = true;
        }
    }
    push(
        out,
        "text-decoration-underline",
        LonghandValue::Bool(underline),
    );
    push(
        out,
        "text-decoration-overline",
        LonghandValue::Bool(overline),
    );
    push(
        out,
        "text-decoration-line-through",
        LonghandValue::Bool(line_through),
    );
    push(
        out,
        "text-decoration-color",
        LonghandValue::OptionColor(if color_seen { color } else { None }),
    );
    Some(())
}

fn extract_url(sig: &[&Tok]) -> Option<String> {
    if sig.len() != 1 {
        return None;
    }
    match sig[0] {
        Tok::Url(url) => Some(url.clone()),
        Tok::Function(name, args) if name.eq_ignore_ascii_case("url") => {
            let args = significant(args);
            match args.as_slice() {
                [Tok::Str(url) | Tok::Ident(url)] => Some((*url).clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn parse_background_image(sig: &[&Tok]) -> Option<String> {
    if sig.len() == 1 && sig[0].ident() == Some("none") {
        return None;
    }
    extract_url(sig)
}

fn parse_background_repeat(sig: &[&Tok]) -> Option<BackgroundRepeat> {
    if sig.len() != 1 {
        return None;
    }
    Some(match sig[0].ident()? {
        "repeat" => BackgroundRepeat::Repeat,
        "repeat-x" => BackgroundRepeat::RepeatX,
        "repeat-y" => BackgroundRepeat::RepeatY,
        "no-repeat" => BackgroundRepeat::NoRepeat,
        "space" => BackgroundRepeat::Space,
        "round" => BackgroundRepeat::Round,
        _ => return None,
    })
}

fn parse_background_size(sig: &[&Tok]) -> Option<BackgroundSize> {
    match sig {
        [token] if token.ident() == Some("auto") => Some(BackgroundSize::Auto),
        [token] if token.ident() == Some("cover") => Some(BackgroundSize::Cover),
        [token] if token.ident() == Some("contain") => Some(BackgroundSize::Contain),
        [width, height] => {
            let width = parse_length(width)?;
            let height = parse_length(height)?;
            Some(BackgroundSize::Explicit { width, height })
        }
        _ => None,
    }
}

fn parse_background_shorthand(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    let parts = split_delim(sig, '/');
    if parts.len() > 2 {
        return None;
    }
    let before = parts[0];
    let size_part = parts.get(1).copied();
    let mut color = Color::TRANSPARENT;
    let mut image: Option<String> = None;
    let mut repeat = BackgroundRepeat::Repeat;
    let mut position_tokens: Vec<&Tok> = Vec::new();
    let mut seen_repeat = false;
    let mut seen_color = false;

    for token in before {
        match token {
            Tok::Ident(name) if name == "none" => {
                image = None;
            }
            Tok::Url(_) => {
                image = extract_url(&[*token]);
                image.as_ref()?;
            }
            Tok::Function(name, _) if name.eq_ignore_ascii_case("url") => {
                image = extract_url(&[*token]);
                image.as_ref()?;
            }
            Tok::Function(..) => {
                // Gradients and other background images are outside v1.
                return None;
            }
            _ => {
                let mut matched = false;
                if !seen_repeat
                    && let Some(value) = token.ident().and_then(|name| match name {
                        "repeat" => Some(BackgroundRepeat::Repeat),
                        "repeat-x" => Some(BackgroundRepeat::RepeatX),
                        "repeat-y" => Some(BackgroundRepeat::RepeatY),
                        "no-repeat" => Some(BackgroundRepeat::NoRepeat),
                        "space" => Some(BackgroundRepeat::Space),
                        "round" => Some(BackgroundRepeat::Round),
                        _ => None,
                    })
                {
                    repeat = value;
                    seen_repeat = true;
                    matched = true;
                }
                if !matched
                    && !seen_color
                    && let Some(value) = parse_color(token)
                {
                    color = match value {
                        ColorValue::Color(color) => color,
                        ColorValue::CurrentColor => return None,
                    };
                    seen_color = true;
                    matched = true;
                }
                if !matched
                    && (token.ident().is_some_and(|name| {
                        matches!(name, "left" | "right" | "top" | "bottom" | "center")
                    }) || parse_length(token).is_some())
                {
                    position_tokens.push(*token);
                    matched = true;
                }
                if !matched {
                    return None;
                }
            }
        }
    }

    let position = if position_tokens.is_empty() {
        Position2D::center()
    } else {
        parse_position(&tokens_to_vec(&position_tokens))?
    };
    let size = match size_part {
        Some(part) => parse_background_size(part)?,
        None => BackgroundSize::Auto,
    };

    push(out, "background-color", LonghandValue::Color(color));
    push(out, "background-image", LonghandValue::OptionString(image));
    push(
        out,
        "background-repeat",
        LonghandValue::BackgroundRepeat(repeat),
    );
    push(
        out,
        "background-position-x",
        LonghandValue::Length(position.x),
    );
    push(
        out,
        "background-position-y",
        LonghandValue::Length(position.y),
    );
    push(out, "background-size", LonghandValue::BackgroundSize(size));
    Some(())
}

fn parse_container_shorthand(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    let parts = split_delim(sig, '/');
    if parts.len() > 2 {
        return None;
    }
    let name_part = parts[0];
    let type_part = parts.get(1).copied();
    let name = match name_part {
        [] => None,
        [token] if token.ident() == Some("none") => None,
        [token] => Some(token.ident()?.to_string()),
        _ => return None,
    };
    let container_type = match type_part {
        None => ContainerType::Normal,
        Some(part) => {
            if part.len() != 1 {
                return None;
            }
            match part[0].ident()? {
                "normal" => ContainerType::Normal,
                "size" => ContainerType::Size,
                "inline-size" => ContainerType::InlineSize,
                _ => return None,
            }
        }
    };
    push(out, "container-name", LonghandValue::OptionString(name));
    push(
        out,
        "container-type",
        LonghandValue::ContainerType(container_type),
    );
    Some(())
}

fn parse_display(sig: &[&Tok], out: &mut EntryList) -> Option<()> {
    // Single-keyword and legacy two-keyword display values.
    let names: Vec<&str> = sig.iter().filter_map(|token| token.ident()).collect();
    if names.len() != sig.len() || names.is_empty() {
        return None;
    }
    let value = match names.as_slice() {
        ["block"] | ["flow-root"] | ["block", "flow"] | ["block", "flow-root"] => Display::Block,
        ["inline"] | ["inline", "flow"] => Display::Inline,
        ["inline-block"] | ["inline", "flow-root"] => Display::InlineBlock,
        ["flex"] => Display::Flex,
        ["inline-flex"] => Display::InlineFlex,
        ["grid"] => Display::Grid,
        ["inline-grid"] => Display::InlineGrid,
        ["table"] => Display::Table,
        ["inline-table"] => Display::InlineTable,
        ["table-row-group"] => Display::TableRowGroup,
        ["table-header-group"] => Display::TableHeaderGroup,
        ["table-footer-group"] => Display::TableFooterGroup,
        ["table-row"] => Display::TableRow,
        ["table-cell"] => Display::TableCell,
        ["table-column-group"] => Display::TableColumnGroup,
        ["table-column"] => Display::TableColumn,
        ["table-caption"] => Display::TableCaption,
        ["list-item"] | ["block", "flow", "list-item"] => Display::ListItem,
        ["none"] => Display::None,
        ["contents"] => Display::Contents,
        _ => return None,
    };
    push(out, "display", LonghandValue::Display(value));
    Some(())
}

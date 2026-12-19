//! CSS property parsing and cascade application into EIR styles.
//!
//! Declarations expand into typed longhand entries. During cascade, matched
//! declarations are applied in priority order to a working [`ComputedStyle`],
//! so shorthand/longhand ordering (`margin` then `margin-top`, or the reverse)
//! behaves like cascading per longhand while still producing one resolved
//! [`Style`] per node.

use crate::model::{
    AlignContent, AlignItems, AlignSelf, AspectRatio, BackgroundRepeat, BackgroundSize,
    BorderStyle, Color, ContainerType, Dimension, Direction, Display, Fixed256, FlexDirection,
    FlexWrap, Float, FontFamily, FontStyle, FontWeight, GridAutoFlow, GridPlacement, GridTrack,
    ImageRendering, JustifyContent, Length, LineHeight, ObjectFit, Overflow, OverflowWrap,
    Position, Position2D, Style, TextAlign, TextTransform, VerticalAlign, Visibility, WhiteSpace,
    WordBreak,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WideKeyword {
    Inherit,
    Initial,
    Unset,
    Revert,
}

/// A resolved value for one CSS longhand (or EIR style component).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LonghandValue {
    Display(Display),
    Position(Position),
    BoxSizing(crate::model::BoxSizing),
    Dimension(Dimension),
    Length(Length),
    OptionI32(Option<i32>),
    Fixed256(Fixed256),
    Overflow(Overflow),
    Visibility(Visibility),
    FlexDirection(FlexDirection),
    FlexWrap(FlexWrap),
    JustifyContent(JustifyContent),
    AlignItems(AlignItems),
    AlignSelf(AlignSelf),
    AlignContent(AlignContent),
    GridAutoFlow(GridAutoFlow),
    GridTracks(Vec<GridTrack>),
    GridPlacement(GridPlacement),
    Float(Float),
    Clear(crate::model::Clear),
    OptionAspectRatio(Option<AspectRatio>),
    FontFamilies(Vec<FontFamily>),
    FontWeight(FontWeight),
    FontStyle(FontStyle),
    LineHeight(LineHeight),
    TextAlign(TextAlign),
    Bool(bool),
    TextTransform(TextTransform),
    WhiteSpace(WhiteSpace),
    WordBreak(WordBreak),
    OverflowWrap(OverflowWrap),
    Direction(Direction),
    VerticalAlign(VerticalAlign),
    Color(Color),
    CurrentColor,
    OptionColor(Option<Color>),
    OptionString(Option<String>),
    BackgroundRepeat(BackgroundRepeat),
    BackgroundSize(BackgroundSize),
    BorderStyle(BorderStyle),
    ContainerType(ContainerType),
    ObjectFit(ObjectFit),
    ImageRendering(ImageRendering),
}

#[derive(Debug, Clone)]
pub(crate) struct PropertyEntry {
    pub(crate) key: &'static str,
    pub(crate) value: EntryValue,
}

#[derive(Debug, Clone)]
pub(crate) enum EntryValue {
    Value(LonghandValue),
    Wide(WideKeyword),
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedProperty {
    pub(crate) entries: Vec<PropertyEntry>,
    pub(crate) warnings: Vec<String>,
}

impl ParsedProperty {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub(crate) fn push_wide(&mut self, key: &'static str, keyword: WideKeyword) {
        self.entries.push(PropertyEntry {
            key,
            value: EntryValue::Wide(keyword),
        });
    }

    pub(crate) fn warn(&mut self, message: impl Into<String>) {
        self.warnings.push(message.into());
    }
}

/// Computed per-node extras that live beside `Style` (image presentation).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ComputedExtras {
    pub(crate) object_fit: ObjectFit,
    pub(crate) object_position: Position2D,
    pub(crate) image_rendering: ImageRendering,
}

impl Default for ComputedExtras {
    fn default() -> Self {
        Self {
            object_fit: ObjectFit::Fill,
            object_position: Position2D::center(),
            image_rendering: ImageRendering::Auto,
        }
    }
}

/// A fully computed node style plus its extras.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ComputedStyle {
    pub(crate) style: Style,
    pub(crate) extras: ComputedExtras,
}

impl ComputedStyle {
    pub(crate) fn initial() -> Self {
        Self::default()
    }

    /// Creates a working style that inherits inherited properties from `parent`.
    pub(crate) fn inherited_from(parent: &Self) -> Self {
        Self {
            style: Style::inherited_from(&parent.style),
            extras: ComputedExtras::default(),
        }
    }
}

/// Longhand keys used by the cascade.
pub(crate) const KEYS: &[&str] = &[
    "display",
    "position",
    "box-sizing",
    "width",
    "height",
    "min-width",
    "min-height",
    "max-width",
    "max-height",
    "top",
    "right",
    "bottom",
    "left",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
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
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-right-radius",
    "border-bottom-left-radius",
    "overflow-x",
    "overflow-y",
    "visibility",
    "opacity",
    "z-index",
    "flex-direction",
    "flex-wrap",
    "justify-content",
    "align-items",
    "align-content",
    "row-gap",
    "column-gap",
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "order",
    "grid-template-columns",
    "grid-template-rows",
    "grid-auto-flow",
    "grid-column-start",
    "grid-column-end",
    "grid-row-start",
    "grid-row-end",
    "float",
    "clear",
    "aspect-ratio",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "line-height",
    "letter-spacing",
    "word-spacing",
    "text-align",
    "text-decoration-underline",
    "text-decoration-overline",
    "text-decoration-line-through",
    "text-decoration-color",
    "text-transform",
    "white-space",
    "word-break",
    "overflow-wrap",
    "direction",
    "text-indent",
    "vertical-align",
    "color",
    "background-color",
    "background-image",
    "background-repeat",
    "background-position-x",
    "background-position-y",
    "background-size",
    "container-type",
    "container-name",
    "object-fit",
    "object-position-x",
    "object-position-y",
    "image-rendering",
];

const INHERITED_KEYS: &[&str] = &[
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "line-height",
    "letter-spacing",
    "word-spacing",
    "text-align",
    "text-transform",
    "white-space",
    "word-break",
    "overflow-wrap",
    "direction",
    "text-indent",
    "color",
    "visibility",
];

pub(crate) fn is_inherited(key: &str) -> bool {
    INHERITED_KEYS.contains(&key)
}

/// Reads a longhand value from a computed style.
pub(crate) fn get_longhand(context: &ComputedStyle, key: &str) -> LonghandValue {
    let style = &context.style;
    match key {
        "display" => LonghandValue::Display(style.display),
        "position" => LonghandValue::Position(style.position),
        "box-sizing" => LonghandValue::BoxSizing(style.box_sizing),
        "width" => LonghandValue::Dimension(style.width),
        "height" => LonghandValue::Dimension(style.height),
        "min-width" => LonghandValue::Dimension(style.min_width),
        "min-height" => LonghandValue::Dimension(style.min_height),
        "max-width" => LonghandValue::Dimension(style.max_width),
        "max-height" => LonghandValue::Dimension(style.max_height),
        "top" => LonghandValue::Dimension(style.inset.top),
        "right" => LonghandValue::Dimension(style.inset.right),
        "bottom" => LonghandValue::Dimension(style.inset.bottom),
        "left" => LonghandValue::Dimension(style.inset.left),
        "margin-top" => LonghandValue::Dimension(style.margin.top),
        "margin-right" => LonghandValue::Dimension(style.margin.right),
        "margin-bottom" => LonghandValue::Dimension(style.margin.bottom),
        "margin-left" => LonghandValue::Dimension(style.margin.left),
        "padding-top" => LonghandValue::Length(style.padding.top),
        "padding-right" => LonghandValue::Length(style.padding.right),
        "padding-bottom" => LonghandValue::Length(style.padding.bottom),
        "padding-left" => LonghandValue::Length(style.padding.left),
        "border-top-width" => LonghandValue::Length(style.border_width.top),
        "border-right-width" => LonghandValue::Length(style.border_width.right),
        "border-bottom-width" => LonghandValue::Length(style.border_width.bottom),
        "border-left-width" => LonghandValue::Length(style.border_width.left),
        "border-top-style" => LonghandValue::BorderStyle(style.border_style.top),
        "border-right-style" => LonghandValue::BorderStyle(style.border_style.right),
        "border-bottom-style" => LonghandValue::BorderStyle(style.border_style.bottom),
        "border-left-style" => LonghandValue::BorderStyle(style.border_style.left),
        "border-top-color" => LonghandValue::Color(style.border_color.top),
        "border-right-color" => LonghandValue::Color(style.border_color.right),
        "border-bottom-color" => LonghandValue::Color(style.border_color.bottom),
        "border-left-color" => LonghandValue::Color(style.border_color.left),
        "border-top-left-radius" => LonghandValue::Length(style.border_radius.top_left),
        "border-top-right-radius" => LonghandValue::Length(style.border_radius.top_right),
        "border-bottom-right-radius" => LonghandValue::Length(style.border_radius.bottom_right),
        "border-bottom-left-radius" => LonghandValue::Length(style.border_radius.bottom_left),
        "overflow-x" => LonghandValue::Overflow(style.overflow_x),
        "overflow-y" => LonghandValue::Overflow(style.overflow_y),
        "visibility" => LonghandValue::Visibility(style.visibility),
        "opacity" => LonghandValue::Fixed256(style.opacity),
        "z-index" => LonghandValue::OptionI32(style.z_index),
        "flex-direction" => LonghandValue::FlexDirection(style.flex_direction),
        "flex-wrap" => LonghandValue::FlexWrap(style.flex_wrap),
        "justify-content" => LonghandValue::JustifyContent(style.justify_content),
        "align-items" => LonghandValue::AlignItems(style.align_items),
        "align-self" => LonghandValue::AlignSelf(style.align_self),
        "align-content" => LonghandValue::AlignContent(style.align_content),
        "row-gap" => LonghandValue::Length(style.row_gap),
        "column-gap" => LonghandValue::Length(style.column_gap),
        "flex-grow" => LonghandValue::Fixed256(style.flex_grow),
        "flex-shrink" => LonghandValue::Fixed256(style.flex_shrink),
        "flex-basis" => LonghandValue::Dimension(style.flex_basis),
        "order" => LonghandValue::OptionI32(Some(style.order)),
        "grid-template-columns" => LonghandValue::GridTracks(style.grid_template_columns.clone()),
        "grid-template-rows" => LonghandValue::GridTracks(style.grid_template_rows.clone()),
        "grid-auto-flow" => LonghandValue::GridAutoFlow(style.grid_auto_flow),
        "grid-column-start" => LonghandValue::GridPlacement(style.grid_column.start),
        "grid-column-end" => LonghandValue::GridPlacement(style.grid_column.end),
        "grid-row-start" => LonghandValue::GridPlacement(style.grid_row.start),
        "grid-row-end" => LonghandValue::GridPlacement(style.grid_row.end),
        "float" => LonghandValue::Float(style.float),
        "clear" => LonghandValue::Clear(style.clear),
        "aspect-ratio" => LonghandValue::OptionAspectRatio(style.aspect_ratio),
        "font-family" => LonghandValue::FontFamilies(style.font_family.clone()),
        "font-size" => LonghandValue::Length(style.font_size),
        "font-weight" => LonghandValue::FontWeight(style.font_weight),
        "font-style" => LonghandValue::FontStyle(style.font_style),
        "line-height" => LonghandValue::LineHeight(style.line_height),
        "letter-spacing" => LonghandValue::Length(style.letter_spacing),
        "word-spacing" => LonghandValue::Length(style.word_spacing),
        "text-align" => LonghandValue::TextAlign(style.text_align),
        "text-decoration-underline" => LonghandValue::Bool(style.text_decoration.underline),
        "text-decoration-overline" => LonghandValue::Bool(style.text_decoration.overline),
        "text-decoration-line-through" => LonghandValue::Bool(style.text_decoration.line_through),
        "text-decoration-color" => LonghandValue::OptionColor(style.text_decoration.color),
        "text-transform" => LonghandValue::TextTransform(style.text_transform),
        "white-space" => LonghandValue::WhiteSpace(style.white_space),
        "word-break" => LonghandValue::WordBreak(style.word_break),
        "overflow-wrap" => LonghandValue::OverflowWrap(style.overflow_wrap),
        "direction" => LonghandValue::Direction(style.direction),
        "text-indent" => LonghandValue::Length(style.text_indent),
        "vertical-align" => LonghandValue::VerticalAlign(style.vertical_align),
        "color" => LonghandValue::Color(style.color),
        "background-color" => LonghandValue::Color(style.background_color),
        "background-image" => LonghandValue::OptionString(style.background_image.clone()),
        "background-repeat" => LonghandValue::BackgroundRepeat(style.background_repeat),
        "background-position-x" => LonghandValue::Length(style.background_position.x),
        "background-position-y" => LonghandValue::Length(style.background_position.y),
        "background-size" => LonghandValue::BackgroundSize(style.background_size),
        "container-type" => LonghandValue::ContainerType(style.container_type),
        "container-name" => LonghandValue::OptionString(style.container_name.clone()),
        "object-fit" => LonghandValue::ObjectFit(context.extras.object_fit),
        "object-position-x" => LonghandValue::Length(context.extras.object_position.x),
        "object-position-y" => LonghandValue::Length(context.extras.object_position.y),
        "image-rendering" => LonghandValue::ImageRendering(context.extras.image_rendering),
        _ => LonghandValue::Bool(false),
    }
}

/// Writes a longhand value into a working computed style.
pub(crate) fn set_longhand(context: &mut ComputedStyle, key: &str, value: LonghandValue) {
    let current_color = context.style.color;
    let value = match value {
        LonghandValue::CurrentColor => LonghandValue::Color(current_color),
        other => other,
    };
    let style = &mut context.style;
    match (key, value) {
        ("display", LonghandValue::Display(value)) => style.display = value,
        ("position", LonghandValue::Position(value)) => style.position = value,
        ("box-sizing", LonghandValue::BoxSizing(value)) => style.box_sizing = value,
        ("width", LonghandValue::Dimension(value)) => style.width = value,
        ("height", LonghandValue::Dimension(value)) => style.height = value,
        ("min-width", LonghandValue::Dimension(value)) => style.min_width = value,
        ("min-height", LonghandValue::Dimension(value)) => style.min_height = value,
        ("max-width", LonghandValue::Dimension(value)) => style.max_width = value,
        ("max-height", LonghandValue::Dimension(value)) => style.max_height = value,
        ("top", LonghandValue::Dimension(value)) => style.inset.top = value,
        ("right", LonghandValue::Dimension(value)) => style.inset.right = value,
        ("bottom", LonghandValue::Dimension(value)) => style.inset.bottom = value,
        ("left", LonghandValue::Dimension(value)) => style.inset.left = value,
        ("margin-top", LonghandValue::Dimension(value)) => style.margin.top = value,
        ("margin-right", LonghandValue::Dimension(value)) => style.margin.right = value,
        ("margin-bottom", LonghandValue::Dimension(value)) => style.margin.bottom = value,
        ("margin-left", LonghandValue::Dimension(value)) => style.margin.left = value,
        ("padding-top", LonghandValue::Length(value)) => style.padding.top = value,
        ("padding-right", LonghandValue::Length(value)) => style.padding.right = value,
        ("padding-bottom", LonghandValue::Length(value)) => style.padding.bottom = value,
        ("padding-left", LonghandValue::Length(value)) => style.padding.left = value,
        ("border-top-width", LonghandValue::Length(value)) => style.border_width.top = value,
        ("border-right-width", LonghandValue::Length(value)) => style.border_width.right = value,
        ("border-bottom-width", LonghandValue::Length(value)) => style.border_width.bottom = value,
        ("border-left-width", LonghandValue::Length(value)) => style.border_width.left = value,
        ("border-top-style", LonghandValue::BorderStyle(value)) => style.border_style.top = value,
        ("border-right-style", LonghandValue::BorderStyle(value)) => {
            style.border_style.right = value
        }
        ("border-bottom-style", LonghandValue::BorderStyle(value)) => {
            style.border_style.bottom = value
        }
        ("border-left-style", LonghandValue::BorderStyle(value)) => style.border_style.left = value,
        ("border-top-color", LonghandValue::Color(value)) => style.border_color.top = value,
        ("border-right-color", LonghandValue::Color(value)) => style.border_color.right = value,
        ("border-bottom-color", LonghandValue::Color(value)) => style.border_color.bottom = value,
        ("border-left-color", LonghandValue::Color(value)) => style.border_color.left = value,
        ("border-top-left-radius", LonghandValue::Length(value)) => {
            style.border_radius.top_left = value;
        }
        ("border-top-right-radius", LonghandValue::Length(value)) => {
            style.border_radius.top_right = value;
        }
        ("border-bottom-right-radius", LonghandValue::Length(value)) => {
            style.border_radius.bottom_right = value;
        }
        ("border-bottom-left-radius", LonghandValue::Length(value)) => {
            style.border_radius.bottom_left = value;
        }
        ("overflow-x", LonghandValue::Overflow(value)) => style.overflow_x = value,
        ("overflow-y", LonghandValue::Overflow(value)) => style.overflow_y = value,
        ("visibility", LonghandValue::Visibility(value)) => style.visibility = value,
        ("opacity", LonghandValue::Fixed256(value)) => style.opacity = value,
        ("z-index", LonghandValue::OptionI32(value)) => style.z_index = value,
        ("flex-direction", LonghandValue::FlexDirection(value)) => style.flex_direction = value,
        ("flex-wrap", LonghandValue::FlexWrap(value)) => style.flex_wrap = value,
        ("justify-content", LonghandValue::JustifyContent(value)) => style.justify_content = value,
        ("align-items", LonghandValue::AlignItems(value)) => style.align_items = value,
        ("align-self", LonghandValue::AlignSelf(value)) => style.align_self = value,
        ("align-content", LonghandValue::AlignContent(value)) => style.align_content = value,
        ("row-gap", LonghandValue::Length(value)) => style.row_gap = value,
        ("column-gap", LonghandValue::Length(value)) => style.column_gap = value,
        ("flex-grow", LonghandValue::Fixed256(value)) => style.flex_grow = value,
        ("flex-shrink", LonghandValue::Fixed256(value)) => style.flex_shrink = value,
        ("flex-basis", LonghandValue::Dimension(value)) => style.flex_basis = value,
        ("order", LonghandValue::OptionI32(value)) => style.order = value.unwrap_or(0),
        ("grid-template-columns", LonghandValue::GridTracks(value)) => {
            style.grid_template_columns = value;
        }
        ("grid-template-rows", LonghandValue::GridTracks(value)) => {
            style.grid_template_rows = value;
        }
        ("grid-auto-flow", LonghandValue::GridAutoFlow(value)) => style.grid_auto_flow = value,
        ("grid-column-start", LonghandValue::GridPlacement(value)) => {
            style.grid_column.start = value;
        }
        ("grid-column-end", LonghandValue::GridPlacement(value)) => {
            style.grid_column.end = value;
        }
        ("grid-row-start", LonghandValue::GridPlacement(value)) => style.grid_row.start = value,
        ("grid-row-end", LonghandValue::GridPlacement(value)) => style.grid_row.end = value,
        ("float", LonghandValue::Float(value)) => style.float = value,
        ("clear", LonghandValue::Clear(value)) => style.clear = value,
        ("aspect-ratio", LonghandValue::OptionAspectRatio(value)) => style.aspect_ratio = value,
        ("font-family", LonghandValue::FontFamilies(value)) => style.font_family = value,
        ("font-size", LonghandValue::Length(value)) => style.font_size = value,
        ("font-weight", LonghandValue::FontWeight(value)) => style.font_weight = value,
        ("font-style", LonghandValue::FontStyle(value)) => style.font_style = value,
        ("line-height", LonghandValue::LineHeight(value)) => style.line_height = value,
        ("letter-spacing", LonghandValue::Length(value)) => style.letter_spacing = value,
        ("word-spacing", LonghandValue::Length(value)) => style.word_spacing = value,
        ("text-align", LonghandValue::TextAlign(value)) => style.text_align = value,
        ("text-decoration-underline", LonghandValue::Bool(value)) => {
            style.text_decoration.underline = value;
        }
        ("text-decoration-overline", LonghandValue::Bool(value)) => {
            style.text_decoration.overline = value;
        }
        ("text-decoration-line-through", LonghandValue::Bool(value)) => {
            style.text_decoration.line_through = value;
        }
        ("text-decoration-color", LonghandValue::OptionColor(value)) => {
            style.text_decoration.color = value;
        }
        ("text-transform", LonghandValue::TextTransform(value)) => style.text_transform = value,
        ("white-space", LonghandValue::WhiteSpace(value)) => style.white_space = value,
        ("word-break", LonghandValue::WordBreak(value)) => style.word_break = value,
        ("overflow-wrap", LonghandValue::OverflowWrap(value)) => style.overflow_wrap = value,
        ("direction", LonghandValue::Direction(value)) => style.direction = value,
        ("text-indent", LonghandValue::Length(value)) => style.text_indent = value,
        ("vertical-align", LonghandValue::VerticalAlign(value)) => style.vertical_align = value,
        ("color", LonghandValue::Color(value)) => style.color = value,
        ("background-color", LonghandValue::Color(value)) => style.background_color = value,
        ("background-image", LonghandValue::OptionString(value)) => style.background_image = value,
        ("background-repeat", LonghandValue::BackgroundRepeat(value)) => {
            style.background_repeat = value;
        }
        ("background-position-x", LonghandValue::Length(value)) => {
            style.background_position.x = value;
        }
        ("background-position-y", LonghandValue::Length(value)) => {
            style.background_position.y = value;
        }
        ("background-size", LonghandValue::BackgroundSize(value)) => {
            style.background_size = value;
        }
        ("container-type", LonghandValue::ContainerType(value)) => style.container_type = value,
        ("container-name", LonghandValue::OptionString(value)) => style.container_name = value,
        ("object-fit", LonghandValue::ObjectFit(value)) => context.extras.object_fit = value,
        ("object-position-x", LonghandValue::Length(value)) => {
            context.extras.object_position.x = value;
        }
        ("object-position-y", LonghandValue::Length(value)) => {
            context.extras.object_position.y = value;
        }
        ("image-rendering", LonghandValue::ImageRendering(value)) => {
            context.extras.image_rendering = value;
        }
        _ => {}
    }
}

/// Applies one longhand entry during cascade.
pub(crate) fn apply_entry(
    target: &mut ComputedStyle,
    parent: &ComputedStyle,
    entry: &PropertyEntry,
) {
    let value = match &entry.value {
        EntryValue::Value(value) => value.clone(),
        EntryValue::Wide(WideKeyword::Inherit) => get_longhand(parent, entry.key),
        EntryValue::Wide(WideKeyword::Initial | WideKeyword::Revert) => {
            get_longhand(&ComputedStyle::initial(), entry.key)
        }
        EntryValue::Wide(WideKeyword::Unset) => {
            if is_inherited(entry.key) {
                get_longhand(parent, entry.key)
            } else {
                get_longhand(&ComputedStyle::initial(), entry.key)
            }
        }
    };
    set_longhand(target, entry.key, value);
}

#[path = "properties_parse.rs"]
mod properties_parse;
pub(crate) use properties_parse::parse_property;

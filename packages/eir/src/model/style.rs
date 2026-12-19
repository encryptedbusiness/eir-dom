//! Resolved styles and style declarations.

use serde::{Deserialize, Serialize};

use super::geometry::{
    AspectRatio, Color, Corners, Dimension, Edges, Fixed256, FontWeight, Length, Position2D,
};

fieldless_enum! {
    /// CSS `display` values represented by the EIR layout engine.
    pub enum Display {
        Block,
        Inline,
        InlineBlock,
        Flex,
        InlineFlex,
        Grid,
        InlineGrid,
        Table,
        InlineTable,
        TableRowGroup,
        TableHeaderGroup,
        TableFooterGroup,
        TableRow,
        TableCell,
        TableColumnGroup,
        TableColumn,
        TableCaption,
        ListItem,
        None,
        Contents,
    }
}

fieldless_enum! {
    pub enum Position {
        Static,
        Relative,
        Absolute,
        Fixed,
        Sticky,
    }
}

fieldless_enum! {
    pub enum BoxSizing {
        ContentBox,
        BorderBox,
    }
}

fieldless_enum! {
    pub enum BorderStyle {
        None,
        Hidden,
        Solid,
        Dashed,
        Dotted,
        Double,
        Groove,
        Ridge,
        Inset,
        Outset,
    }
}

fieldless_enum! {
    pub enum Overflow {
        Visible,
        Hidden,
        Clip,
        Scroll,
        Auto,
    }
}

fieldless_enum! {
    pub enum Visibility {
        Visible,
        Hidden,
        Collapse,
    }
}

fieldless_enum! {
    pub enum FlexDirection {
        Row,
        RowReverse,
        Column,
        ColumnReverse,
    }
}

fieldless_enum! {
    pub enum FlexWrap {
        NoWrap,
        Wrap,
        WrapReverse,
    }
}

fieldless_enum! {
    pub enum JustifyContent {
        FlexStart,
        FlexEnd,
        Center,
        SpaceBetween,
        SpaceAround,
        SpaceEvenly,
        Start,
        End,
    }
}

fieldless_enum! {
    pub enum AlignItems {
        Stretch,
        FlexStart,
        FlexEnd,
        Center,
        Baseline,
        Start,
        End,
    }
}

fieldless_enum! {
    pub enum AlignSelf {
        Auto,
        Stretch,
        FlexStart,
        FlexEnd,
        Center,
        Baseline,
        Start,
        End,
    }
}

fieldless_enum! {
    pub enum AlignContent {
        Stretch,
        FlexStart,
        FlexEnd,
        Center,
        SpaceBetween,
        SpaceAround,
        SpaceEvenly,
        Start,
        End,
    }
}

fieldless_enum! {
    pub enum GridAutoFlow {
        Row,
        Column,
        RowDense,
        ColumnDense,
    }
}

fieldless_enum! {
    pub enum Float {
        None,
        Left,
        Right,
        InlineStart,
        InlineEnd,
    }
}

fieldless_enum! {
    pub enum Clear {
        None,
        Left,
        Right,
        Both,
        InlineStart,
        InlineEnd,
    }
}

fieldless_enum! {
    pub enum FontStyle {
        Normal,
        Italic,
        Oblique,
    }
}

fieldless_enum! {
    pub enum TextAlign {
        Start,
        End,
        Left,
        Right,
        Center,
        Justify,
    }
}

fieldless_enum! {
    pub enum TextTransform {
        None,
        Capitalize,
        Uppercase,
        Lowercase,
    }
}

fieldless_enum! {
    pub enum WhiteSpace {
        Normal,
        NoWrap,
        Pre,
        PreWrap,
        PreLine,
        BreakSpaces,
    }
}

fieldless_enum! {
    pub enum WordBreak {
        Normal,
        BreakAll,
        KeepAll,
        BreakWord,
    }
}

fieldless_enum! {
    pub enum OverflowWrap {
        Normal,
        BreakWord,
        Anywhere,
    }
}

fieldless_enum! {
    pub enum Direction {
        Ltr,
        Rtl,
    }
}

fieldless_enum! {
    pub enum ContainerType {
        Normal,
        Size,
        InlineSize,
    }
}

fieldless_enum! {
    pub enum BackgroundRepeat {
        Repeat,
        RepeatX,
        RepeatY,
        NoRepeat,
        Space,
        Round,
    }
}

fieldless_enum! {
    pub enum GenericFontFamily {
        Serif,
        SansSerif,
        Monospace,
        Cursive,
        Fantasy,
        SystemUi,
    }
}

/// A font family entry. Named faces are resolved by the host font lookup;
/// generic families are resolved by the EIR text engine, which may also ask
/// the host for a face.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum FontFamily {
    Named(String),
    Generic(GenericFontFamily),
}

/// A line height: the CSS `normal` keyword, a unitless multiplier in
/// [`Fixed256`], or a length constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum LineHeight {
    #[default]
    Normal,
    Number(Fixed256),
    Length(Length),
}

/// Vertical alignment for inline content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum VerticalAlign {
    #[default]
    Baseline,
    Top,
    Middle,
    Bottom,
    TextTop,
    TextBottom,
    Sub,
    Super,
    Length(Length),
}

/// A track size in a CSS grid template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum GridTrack {
    Fixed(Length),
    Auto,
    MinContent,
    MaxContent,
    Fr(Fixed256),
}

/// A grid line placement for grid item placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum GridPlacement {
    #[default]
    Auto,
    Line(i16),
    Span(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridLine {
    pub start: GridPlacement,
    pub end: GridPlacement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextDecoration {
    pub underline: bool,
    pub overline: bool,
    pub line_through: bool,
    pub color: Option<Color>,
}

/// A CSS background image size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum BackgroundSize {
    #[default]
    Auto,
    Cover,
    Contain,
    Explicit {
        width: Length,
        height: Length,
    },
}

define_style! {
    Display: display: Display = Display::Block,
    Position: position: Position = Position::Static,
    BoxSizing: box_sizing: BoxSizing = BoxSizing::ContentBox,
    Width: width: Dimension = Dimension::Auto,
    Height: height: Dimension = Dimension::Auto,
    MinWidth: min_width: Dimension = Dimension::Auto,
    MinHeight: min_height: Dimension = Dimension::Auto,
    MaxWidth: max_width: Dimension = Dimension::Auto,
    MaxHeight: max_height: Dimension = Dimension::Auto,
    Inset: inset: Edges<Dimension> = Edges::splat(Dimension::Auto),
    Margin: margin: Edges<Dimension> = Edges::splat(Dimension::Length(Length::zero())),
    Padding: padding: Edges<Length> = Edges::splat(Length::zero()),
    BorderWidth: border_width: Edges<Length> = Edges::splat(Length::zero()),
    BorderStyle: border_style: Edges<BorderStyle> = Edges::splat(BorderStyle::None),
    BorderColor: border_color: Edges<Color> = Edges::splat(Color::TRANSPARENT),
    BorderRadius: border_radius: Corners<Length> = Corners::splat(Length::zero()),
    OverflowX: overflow_x: Overflow = Overflow::Visible,
    OverflowY: overflow_y: Overflow = Overflow::Visible,
    Visibility: visibility: Visibility = Visibility::Visible,
    Opacity: opacity: Fixed256 = Fixed256::ONE,
    ZIndex: z_index: Option<i32> = None,
    FlexDirection: flex_direction: FlexDirection = FlexDirection::Row,
    FlexWrap: flex_wrap: FlexWrap = FlexWrap::NoWrap,
    JustifyContent: justify_content: JustifyContent = JustifyContent::FlexStart,
    AlignItems: align_items: AlignItems = AlignItems::Stretch,
    AlignSelf: align_self: AlignSelf = AlignSelf::Auto,
    AlignContent: align_content: AlignContent = AlignContent::Stretch,
    RowGap: row_gap: Length = Length::zero(),
    ColumnGap: column_gap: Length = Length::zero(),
    FlexGrow: flex_grow: Fixed256 = Fixed256::ZERO,
    FlexShrink: flex_shrink: Fixed256 = Fixed256::ONE,
    FlexBasis: flex_basis: Dimension = Dimension::Auto,
    Order: order: i32 = 0,
    GridTemplateColumns: grid_template_columns: Vec<GridTrack> = Vec::new(),
    GridTemplateRows: grid_template_rows: Vec<GridTrack> = Vec::new(),
    GridAutoFlow: grid_auto_flow: GridAutoFlow = GridAutoFlow::Row,
    GridColumn: grid_column: GridLine = GridLine::default(),
    GridRow: grid_row: GridLine = GridLine::default(),
    Float: float: Float = Float::None,
    Clear: clear: Clear = Clear::None,
    AspectRatio: aspect_ratio: Option<AspectRatio> = None,
    FontFamily: font_family: Vec<FontFamily> = Vec::new(),
    FontSize: font_size: Length = Length::px(16.0),
    FontWeight: font_weight: FontWeight = FontWeight::NORMAL,
    FontStyle: font_style: FontStyle = FontStyle::Normal,
    LineHeight: line_height: LineHeight = LineHeight::Normal,
    LetterSpacing: letter_spacing: Length = Length::zero(),
    WordSpacing: word_spacing: Length = Length::zero(),
    TextAlign: text_align: TextAlign = TextAlign::Start,
    TextDecoration: text_decoration: TextDecoration = TextDecoration::default(),
    TextTransform: text_transform: TextTransform = TextTransform::None,
    WhiteSpace: white_space: WhiteSpace = WhiteSpace::Normal,
    WordBreak: word_break: WordBreak = WordBreak::Normal,
    OverflowWrap: overflow_wrap: OverflowWrap = OverflowWrap::Normal,
    Direction: direction: Direction = Direction::Ltr,
    TextIndent: text_indent: Length = Length::zero(),
    VerticalAlign: vertical_align: VerticalAlign = VerticalAlign::Baseline,
    Color: color: Color = Color::BLACK,
    BackgroundColor: background_color: Color = Color::TRANSPARENT,
    BackgroundImage: background_image: Option<String> = None,
    BackgroundRepeat: background_repeat: BackgroundRepeat = BackgroundRepeat::Repeat,
    BackgroundPosition: background_position: Position2D = Position2D::center(),
    BackgroundSize: background_size: BackgroundSize = BackgroundSize::Auto,
    ContainerType: container_type: ContainerType = ContainerType::Normal,
    ContainerName: container_name: Option<String> = None,
}

impl Style {
    /// Creates a style containing only the CSS-inherited properties of
    /// `parent` and model defaults for everything else.
    pub(crate) fn inherited_from(parent: &Style) -> Style {
        Style {
            font_family: parent.font_family.clone(),
            font_size: parent.font_size,
            font_weight: parent.font_weight,
            font_style: parent.font_style,
            line_height: parent.line_height,
            letter_spacing: parent.letter_spacing,
            word_spacing: parent.word_spacing,
            text_align: parent.text_align,
            text_transform: parent.text_transform,
            white_space: parent.white_space,
            word_break: parent.word_break,
            overflow_wrap: parent.overflow_wrap,
            direction: parent.direction,
            text_indent: parent.text_indent,
            color: parent.color,
            visibility: parent.visibility,
            ..Style::default()
        }
    }
}

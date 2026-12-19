//! Box-tree construction and layout with Taffy, plus the layout engine state
//! and text shaping backend.

use std::borrow::Cow;

use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride, SourceCache};
use parley::{
    FontContext, FontFamily, FontFamilyName, FontStyle as ParleyFontStyle,
    FontWeight as ParleyFontWeight, GenericFamily, LayoutContext, PositionedLayoutItem,
    StyleProperty,
};
use taffy::style::{
    AlignContent as TaffyAlignContent, AlignItems as TaffyAlignItems, AvailableSpace,
    BoxSizing as TaffyBoxSizing, Dimension as TaffyDimension, Direction as TaffyDirection,
    Display as TaffyDisplay, FlexDirection as TaffyFlexDirection, FlexWrap as TaffyFlexWrap,
    GridAutoFlow as TaffyGridAutoFlow, GridPlacement as TaffyGridPlacement, GridTemplateComponent,
    LengthPercentage, LengthPercentageAuto, Overflow as TaffyOverflow, Position as TaffyPosition,
    Style as TaffyStyle, TrackSizingFunction,
};
use taffy::style_helpers::{TaffyAuto, TaffyMaxContent, TaffyMinContent};
use taffy::{LayoutInput, LayoutOutput, NodeId, Rect, Size, TaffyTree};

use crate::model::{
    AlignContent, AlignItems, AlignSelf, BorderStyle, BoxSizing, ContainerType, Dimension,
    Direction, Display, Edges, Fixed256, FlexDirection, FlexWrap, FontFamily as EirFontFamily,
    FontStyle, GenericFontFamily, GridAutoFlow, GridLine, GridPlacement, GridTrack, JustifyContent,
    Length, NodeKind, Overflow, Position, Style, Visibility, WidgetPayload,
};

use super::fragment::{
    FragmentBackground, FragmentBox, FragmentBoxKind, FragmentRect, FragmentViewport, ImageLayout,
    TextLayout, WidgetLayout,
};
use super::image::{compute_image_layout, intrinsic_aspect_ratio, natural_size};
use super::inline::{AtomicMetrics, InlineOps, ShapedText, TextSpec, layout_inline_context};
use super::options::LayoutError;
use super::tree::FlatNode;
use super::units::{
    LayoutEnv, UnitContext, percent_fraction, quantize_number, quantize_px, resolve_length,
};
use super::widgets::layout_widget;

/// Per-node box state accumulated during a layout pass.
#[derive(Debug, Clone)]
pub(crate) struct BoxState {
    pub border_rect: FragmentRect,
    pub content_rect: FragmentRect,
    pub visible: bool,
    pub opacity: Fixed256,
    pub background: FragmentBackground,
    pub text: Option<TextLayout>,
    pub image: Option<ImageLayout>,
    pub widget: Option<WidgetLayout>,
}

/// The mutable layout engine state shared across passes.
pub(crate) struct Engine<'a> {
    pub env: LayoutEnv<'a>,
    font_cx: Option<FontContext>,
    layout_cx: LayoutContext<[u8; 4]>,
    pub boxes: Vec<BoxState>,
    pub container_sizes: Vec<Option<(f32, f32)>>,
}

/// Taffy node context: identifies the EIR node or synthetic inline wrapper.
#[derive(Debug, Clone)]
enum TaffySlot {
    Element(usize),
    Text(usize),
    Image(usize),
    Custom(usize),
    InlineWrapper { owner: usize, items: Vec<usize> },
}

impl<'a> Engine<'a> {
    pub(crate) fn new(env: LayoutEnv<'a>, flat: &[FlatNode<'_>]) -> Self {
        let font_cx = build_font_context(env.options);
        let mut engine = Self {
            env,
            font_cx,
            layout_cx: LayoutContext::new(),
            boxes: Vec::new(),
            container_sizes: Vec::new(),
        };
        engine.reset_boxes(flat);
        engine
    }

    /// Resets box state for a layout pass from the resolved styles.
    pub(crate) fn reset_boxes(&mut self, flat: &[FlatNode<'_>]) {
        self.boxes.clear();
        self.boxes.reserve(flat.len());
        for entry in flat {
            let style = &entry.style;
            let visible = !entry.hidden
                && style.display != Display::None
                && style.visibility == Visibility::Visible;
            self.boxes.push(BoxState {
                border_rect: FragmentRect::ZERO,
                content_rect: FragmentRect::ZERO,
                visible,
                opacity: style.opacity,
                background: FragmentBackground {
                    color: style.background_color,
                    image: style.background_image.clone(),
                    repeat: style.background_repeat,
                    position: style.background_position,
                    size: style.background_size,
                },
                text: None,
                image: None,
                widget: None,
            });
        }
        self.container_sizes = vec![None; flat.len()];
    }

    pub(crate) fn layout(&mut self, flat: &[FlatNode<'_>]) -> Result<(), LayoutError> {
        self.container_sizes = vec![None; flat.len()];
        if flat.is_empty() || flat[0].hidden {
            return Ok(());
        }
        let env = self.env;
        let mut taffy = TaffyTree::new();
        taffy.disable_rounding();
        let root_id = build_taffy_node(&env, flat, &mut taffy, 0)?;
        let available = Size {
            width: AvailableSpace::Definite(env.viewport_width),
            height: AvailableSpace::Definite(env.viewport_height),
        };
        compute_tree(self, flat, &mut taffy, root_id, available)?;
        let root_layout = taffy.layout(root_id).map_err(taffy_error)?;
        let root_origin = (root_layout.location.x, root_layout.location.y);
        emit_node(self, flat, &taffy, root_id, root_origin);
        Ok(())
    }

    fn measure_atomic_size(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
    ) -> AtomicMetrics {
        match compute_atomic_root(self, flat, node, containing_width) {
            Ok((taffy, root_id)) => match taffy.layout(root_id) {
                Ok(layout) => {
                    let margin = layout.margin;
                    let outer_width = (layout.size.width + margin.left + margin.right).max(0.0);
                    let outer_height = (layout.size.height + margin.top + margin.bottom).max(0.0);
                    AtomicMetrics {
                        outer_width,
                        outer_height,
                        baseline: outer_height,
                        margin_left: margin.left,
                        margin_top: margin.top,
                    }
                }
                Err(_) => AtomicMetrics::default(),
            },
            Err(_) => AtomicMetrics::default(),
        }
    }

    fn emit_atomic_box(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
        border_x: f32,
        border_y: f32,
    ) {
        if let Ok((taffy, root_id)) = compute_atomic_root(self, flat, node, containing_width) {
            emit_node(self, flat, &taffy, root_id, (border_x, border_y));
        }
    }
}

impl InlineOps for Engine<'_> {
    fn shape(&mut self, spec: &TextSpec, text: &str) -> ShapedText {
        shape_text(self, spec, text)
    }

    fn measure_atomic(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
    ) -> AtomicMetrics {
        self.measure_atomic_size(flat, node, containing_width)
    }

    fn emit_atomic(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
        border_x: f32,
        border_y: f32,
    ) {
        self.emit_atomic_box(flat, node, containing_width, border_x, border_y);
    }

    fn box_rect(&self, node: usize) -> Option<FragmentRect> {
        self.boxes.get(node).map(|b| b.border_rect)
    }

    fn set_box_rects(
        &mut self,
        node: usize,
        border_rect: FragmentRect,
        content_rect: FragmentRect,
    ) {
        if let Some(state) = self.boxes.get_mut(node) {
            state.border_rect = border_rect;
            state.content_rect = content_rect;
        }
    }

    fn set_text_layout(
        &mut self,
        node: usize,
        border_rect: FragmentRect,
        content_rect: FragmentRect,
        layout: TextLayout,
    ) {
        if let Some(state) = self.boxes.get_mut(node) {
            state.border_rect = border_rect;
            state.content_rect = content_rect;
            state.text = Some(layout);
        }
    }
}

fn taffy_error(error: taffy::TaffyError) -> LayoutError {
    LayoutError::LayoutFailed(error.to_string())
}

/// Builds an offline Parley font context from host-provided faces.
///
/// System fonts are disabled so layout depends only on the supplied faces.
fn build_font_context(options: &super::options::LayoutOptions) -> Option<FontContext> {
    if options.fonts.is_empty() {
        return None;
    }
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: false,
    });
    let mut any = false;
    for face in &options.fonts {
        let blob = Blob::from(face.data.clone());
        let info_override = if face.family.is_empty() {
            None
        } else {
            Some(FontInfoOverride {
                family_name: Some(face.family.as_str()),
                ..Default::default()
            })
        };
        let registered = collection.register_fonts(blob, info_override);
        if !registered.is_empty() {
            any = true;
        }
    }
    if !any {
        return None;
    }
    let family_ids: Vec<_> = collection.family_ids().collect();
    if !family_ids.is_empty() {
        let generics = [
            GenericFamily::Serif,
            GenericFamily::SansSerif,
            GenericFamily::Monospace,
            GenericFamily::Cursive,
            GenericFamily::Fantasy,
            GenericFamily::SystemUi,
        ];
        for generic in generics {
            collection.set_generic_families(generic, family_ids.iter().copied());
        }
    }
    Some(FontContext {
        collection,
        source_cache: SourceCache::default(),
    })
}

fn parley_font_family(spec: &TextSpec) -> FontFamily<'static> {
    let mut names: Vec<FontFamilyName<'static>> = Vec::new();
    for family in &spec.font_family {
        match family {
            EirFontFamily::Named(name) => {
                names.push(FontFamilyName::Named(Cow::Owned(name.clone())));
            }
            EirFontFamily::Generic(generic) => {
                let mapped = match generic {
                    GenericFontFamily::Serif => GenericFamily::Serif,
                    GenericFontFamily::SansSerif => GenericFamily::SansSerif,
                    GenericFontFamily::Monospace => GenericFamily::Monospace,
                    GenericFontFamily::Cursive => GenericFamily::Cursive,
                    GenericFontFamily::Fantasy => GenericFamily::Fantasy,
                    GenericFontFamily::SystemUi => GenericFamily::SystemUi,
                };
                names.push(FontFamilyName::Generic(mapped));
            }
        }
    }
    if names.is_empty() {
        names.push(FontFamilyName::Generic(GenericFamily::SansSerif));
    }
    FontFamily::List(Cow::Owned(names))
}

fn parley_font_style(style: FontStyle) -> ParleyFontStyle {
    match style {
        FontStyle::Normal => ParleyFontStyle::Normal,
        FontStyle::Italic => ParleyFontStyle::Italic,
        FontStyle::Oblique => ParleyFontStyle::Oblique(None),
    }
}

fn shape_text(engine: &mut Engine<'_>, spec: &TextSpec, text: &str) -> ShapedText {
    if text.is_empty() {
        return ShapedText::default();
    }
    let Engine {
        font_cx, layout_cx, ..
    } = engine;
    let Some(font_cx) = font_cx.as_mut() else {
        return ShapedText::fallback(text, spec);
    };
    let family = parley_font_family(spec);
    let mut builder = layout_cx.ranged_builder(font_cx, text, 1.0, false);
    builder.push_default(StyleProperty::FontFamily(family));
    builder.push_default(StyleProperty::FontSize(spec.font_size.max(0.0)));
    builder.push_default(StyleProperty::FontWeight(ParleyFontWeight::new(
        spec.weight as f32,
    )));
    builder.push_default(StyleProperty::FontStyle(parley_font_style(spec.font_style)));
    builder.push_default(StyleProperty::LetterSpacing(spec.letter_spacing));
    builder.push_default(StyleProperty::WordSpacing(spec.word_spacing));
    builder.push_default(StyleProperty::Brush([0u8, 0, 0, 255]));
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut glyphs = Vec::new();
    let mut width = 0.0f32;
    for line in layout.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item {
                for glyph in run.positioned_glyphs() {
                    let x = glyph.x;
                    width = width.max(x + glyph.advance);
                    glyphs.push(super::inline::ShapedGlyph {
                        id: glyph.id,
                        x,
                        advance: glyph.advance,
                    });
                }
            }
        }
    }
    if glyphs.is_empty() {
        ShapedText::fallback(text, spec)
    } else {
        ShapedText { width, glyphs }
    }
}

// ---------------------------------------------------------------------------
// EIR -> Taffy style mapping
// ---------------------------------------------------------------------------

fn taffy_len_pct(env: &LayoutEnv<'_>, ctx: UnitContext, length: Length) -> LengthPercentage {
    match length {
        Length::Percent(value) => LengthPercentage::percent(percent_fraction(value)),
        other => LengthPercentage::length(resolve_length(env, ctx, other, 0.0)),
    }
}

fn taffy_lpa_length(env: &LayoutEnv<'_>, ctx: UnitContext, length: Length) -> LengthPercentageAuto {
    match length {
        Length::Percent(value) => LengthPercentageAuto::percent(percent_fraction(value)),
        other => LengthPercentageAuto::length(resolve_length(env, ctx, other, 0.0)),
    }
}

fn taffy_dimension(env: &LayoutEnv<'_>, ctx: UnitContext, dimension: Dimension) -> TaffyDimension {
    match dimension {
        Dimension::Auto => TaffyDimension::auto(),
        Dimension::Length(length) => match length {
            Length::Percent(value) => TaffyDimension::percent(percent_fraction(value)),
            other => TaffyDimension::length(resolve_length(env, ctx, other, 0.0)),
        },
    }
}

fn taffy_lpa_dimension(
    env: &LayoutEnv<'_>,
    ctx: UnitContext,
    dimension: Dimension,
) -> LengthPercentageAuto {
    match dimension {
        Dimension::Auto => LengthPercentageAuto::auto(),
        Dimension::Length(length) => taffy_lpa_length(env, ctx, length),
    }
}

fn map_display_eir(display: Display) -> TaffyDisplay {
    match display {
        Display::None => TaffyDisplay::None,
        Display::Flex | Display::InlineFlex => TaffyDisplay::Flex,
        Display::Grid | Display::InlineGrid => TaffyDisplay::Grid,
        _ => TaffyDisplay::Block,
    }
}

fn map_position(position: Position) -> TaffyPosition {
    match position {
        Position::Static => TaffyPosition::Static,
        Position::Relative => TaffyPosition::Relative,
        Position::Absolute => TaffyPosition::Absolute,
        Position::Fixed => TaffyPosition::Fixed,
        Position::Sticky => TaffyPosition::Sticky,
    }
}

fn map_box_sizing(box_sizing: BoxSizing) -> TaffyBoxSizing {
    match box_sizing {
        BoxSizing::ContentBox => TaffyBoxSizing::ContentBox,
        BoxSizing::BorderBox => TaffyBoxSizing::BorderBox,
    }
}

fn map_direction(direction: Direction) -> TaffyDirection {
    match direction {
        Direction::Ltr => TaffyDirection::Ltr,
        Direction::Rtl => TaffyDirection::Rtl,
    }
}

fn map_overflow(overflow: Overflow) -> TaffyOverflow {
    match overflow {
        Overflow::Visible => TaffyOverflow::Visible,
        Overflow::Hidden | Overflow::Auto => TaffyOverflow::Hidden,
        Overflow::Clip => TaffyOverflow::Clip,
        Overflow::Scroll => TaffyOverflow::Scroll,
    }
}

fn map_align_items(items: AlignItems) -> TaffyAlignItems {
    match items {
        AlignItems::Stretch => TaffyAlignItems::STRETCH,
        AlignItems::FlexStart => TaffyAlignItems::FLEX_START,
        AlignItems::FlexEnd => TaffyAlignItems::FLEX_END,
        AlignItems::Center => TaffyAlignItems::CENTER,
        AlignItems::Baseline => TaffyAlignItems::BASELINE,
        AlignItems::Start => TaffyAlignItems::START,
        AlignItems::End => TaffyAlignItems::END,
    }
}

fn map_align_self(align_self: AlignSelf) -> Option<TaffyAlignItems> {
    match align_self {
        AlignSelf::Auto => None,
        AlignSelf::Stretch => Some(TaffyAlignItems::STRETCH),
        AlignSelf::FlexStart => Some(TaffyAlignItems::FLEX_START),
        AlignSelf::FlexEnd => Some(TaffyAlignItems::FLEX_END),
        AlignSelf::Center => Some(TaffyAlignItems::CENTER),
        AlignSelf::Baseline => Some(TaffyAlignItems::BASELINE),
        AlignSelf::Start => Some(TaffyAlignItems::START),
        AlignSelf::End => Some(TaffyAlignItems::END),
    }
}

fn map_align_content(content: AlignContent) -> TaffyAlignContent {
    match content {
        AlignContent::Stretch => TaffyAlignContent::STRETCH,
        AlignContent::FlexStart => TaffyAlignContent::FLEX_START,
        AlignContent::FlexEnd => TaffyAlignContent::FLEX_END,
        AlignContent::Center => TaffyAlignContent::CENTER,
        AlignContent::SpaceBetween => TaffyAlignContent::SPACE_BETWEEN,
        AlignContent::SpaceAround => TaffyAlignContent::SPACE_AROUND,
        AlignContent::SpaceEvenly => TaffyAlignContent::SPACE_EVENLY,
        AlignContent::Start => TaffyAlignContent::START,
        AlignContent::End => TaffyAlignContent::END,
    }
}

fn map_justify_content(content: JustifyContent) -> TaffyAlignContent {
    match content {
        JustifyContent::FlexStart => TaffyAlignContent::FLEX_START,
        JustifyContent::FlexEnd => TaffyAlignContent::FLEX_END,
        JustifyContent::Center => TaffyAlignContent::CENTER,
        JustifyContent::SpaceBetween => TaffyAlignContent::SPACE_BETWEEN,
        JustifyContent::SpaceAround => TaffyAlignContent::SPACE_AROUND,
        JustifyContent::SpaceEvenly => TaffyAlignContent::SPACE_EVENLY,
        JustifyContent::Start => TaffyAlignContent::START,
        JustifyContent::End => TaffyAlignContent::END,
    }
}

fn map_flex_direction(direction: FlexDirection) -> TaffyFlexDirection {
    match direction {
        FlexDirection::Row => TaffyFlexDirection::Row,
        FlexDirection::RowReverse => TaffyFlexDirection::RowReverse,
        FlexDirection::Column => TaffyFlexDirection::Column,
        FlexDirection::ColumnReverse => TaffyFlexDirection::ColumnReverse,
    }
}

fn map_flex_wrap(wrap: FlexWrap) -> TaffyFlexWrap {
    match wrap {
        FlexWrap::NoWrap => TaffyFlexWrap::NoWrap,
        FlexWrap::Wrap => TaffyFlexWrap::Wrap,
        FlexWrap::WrapReverse => TaffyFlexWrap::WrapReverse,
    }
}

fn map_grid_auto_flow(flow: GridAutoFlow) -> TaffyGridAutoFlow {
    match flow {
        GridAutoFlow::Row => TaffyGridAutoFlow::Row,
        GridAutoFlow::Column => TaffyGridAutoFlow::Column,
        GridAutoFlow::RowDense => TaffyGridAutoFlow::RowDense,
        GridAutoFlow::ColumnDense => TaffyGridAutoFlow::ColumnDense,
    }
}

fn map_grid_track(env: &LayoutEnv<'_>, ctx: UnitContext, track: GridTrack) -> TrackSizingFunction {
    match track {
        GridTrack::Fixed(length) => {
            let lp = taffy_len_pct(env, ctx, length);
            TrackSizingFunction::from(lp)
        }
        GridTrack::Auto => TrackSizingFunction::AUTO,
        GridTrack::MinContent => TrackSizingFunction::MIN_CONTENT,
        GridTrack::MaxContent => TrackSizingFunction::MAX_CONTENT,
        GridTrack::Fr(fraction) => {
            let fr = fraction.to_number().max(0.0);
            taffy::style_helpers::flex(fr)
        }
    }
}

fn map_grid_placement(placement: GridPlacement) -> TaffyGridPlacement {
    match placement {
        GridPlacement::Auto => TaffyGridPlacement::Auto,
        GridPlacement::Line(line) => taffy::style_helpers::line(line),
        GridPlacement::Span(span) => taffy::style_helpers::span(span),
    }
}

fn map_grid_line(line: GridLine) -> taffy::Line<TaffyGridPlacement> {
    taffy::Line {
        start: map_grid_placement(line.start),
        end: map_grid_placement(line.end),
    }
}

fn taffy_style_for_node(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    display: TaffyDisplay,
    extra_aspect_ratio: Option<f32>,
) -> TaffyStyle {
    let entry = &flat[node];
    let style: &Style = &entry.style;
    let ctx = entry.unit_ctx();
    let mut out = TaffyStyle::DEFAULT;
    out.display = display;
    out.box_sizing = map_box_sizing(style.box_sizing);
    out.direction = map_direction(style.direction);
    out.overflow = taffy::Point {
        x: map_overflow(style.overflow_x),
        y: map_overflow(style.overflow_y),
    };
    out.scrollbar_width = 0.0;
    out.position = map_position(style.position);
    out.inset = Rect {
        left: taffy_lpa_dimension(env, ctx, style.inset.left),
        right: taffy_lpa_dimension(env, ctx, style.inset.right),
        top: taffy_lpa_dimension(env, ctx, style.inset.top),
        bottom: taffy_lpa_dimension(env, ctx, style.inset.bottom),
    };
    out.size = taffy::Size {
        width: taffy_dimension(env, ctx, style.width),
        height: taffy_dimension(env, ctx, style.height),
    };
    out.min_size = taffy::Size {
        width: taffy_lpa_dimension(env, ctx, style.min_width),
        height: taffy_lpa_dimension(env, ctx, style.min_height),
    };
    out.max_size = taffy::Size {
        width: taffy_lpa_dimension(env, ctx, style.max_width),
        height: taffy_lpa_dimension(env, ctx, style.max_height),
    };
    let width_auto = style.width == Dimension::Auto;
    let height_auto = style.height == Dimension::Auto;
    out.aspect_ratio = if width_auto || height_auto {
        style
            .aspect_ratio
            .map(|r| r.width as f32 / r.height as f32)
            .or(extra_aspect_ratio)
    } else {
        None
    };
    out.margin = Rect {
        left: taffy_lpa_dimension(env, ctx, style.margin.left),
        right: taffy_lpa_dimension(env, ctx, style.margin.right),
        top: taffy_lpa_dimension(env, ctx, style.margin.top),
        bottom: taffy_lpa_dimension(env, ctx, style.margin.bottom),
    };
    out.padding = Rect {
        left: taffy_len_pct(env, ctx, style.padding.left),
        right: taffy_len_pct(env, ctx, style.padding.right),
        top: taffy_len_pct(env, ctx, style.padding.top),
        bottom: taffy_len_pct(env, ctx, style.padding.bottom),
    };
    let border_width = |width: Length, border_style: BorderStyle| -> LengthPercentage {
        if matches!(border_style, BorderStyle::None | BorderStyle::Hidden) {
            LengthPercentage::length(0.0)
        } else {
            taffy_len_pct(env, ctx, width)
        }
    };
    out.border = Rect {
        left: border_width(style.border_width.left, style.border_style.left),
        right: border_width(style.border_width.right, style.border_style.right),
        top: border_width(style.border_width.top, style.border_style.top),
        bottom: border_width(style.border_width.bottom, style.border_style.bottom),
    };
    out.align_items = map_align_items(style.align_items);
    out.align_self = map_align_self(style.align_self);
    out.justify_items = TaffyAlignItems::NORMAL;
    out.justify_self = None;
    out.align_content = map_align_content(style.align_content);
    out.justify_content = map_justify_content(style.justify_content);
    out.gap = taffy::Size {
        width: taffy_len_pct(env, ctx, style.column_gap),
        height: taffy_len_pct(env, ctx, style.row_gap),
    };
    out.text_align = taffy::TextAlign::Auto;
    out.flex_direction = map_flex_direction(style.flex_direction);
    out.flex_wrap = map_flex_wrap(style.flex_wrap);
    out.flex_line_count = 1;
    out.flex_basis = taffy_dimension(env, ctx, style.flex_basis);
    out.flex_grow = style.flex_grow.to_number().max(0.0);
    out.flex_shrink = style.flex_shrink.to_number().max(0.0);
    out.grid_template_columns = style
        .grid_template_columns
        .iter()
        .map(|track| GridTemplateComponent::Single(map_grid_track(env, ctx, *track)))
        .collect();
    out.grid_template_rows = style
        .grid_template_rows
        .iter()
        .map(|track| GridTemplateComponent::Single(map_grid_track(env, ctx, *track)))
        .collect();
    out.grid_auto_rows = Vec::new();
    out.grid_auto_columns = Vec::new();
    out.grid_auto_flow = map_grid_auto_flow(style.grid_auto_flow);
    out.grid_row = map_grid_line(style.grid_row);
    out.grid_column = map_grid_line(style.grid_column);
    let _ = Edges::<()>::default;
    out
}

// ---------------------------------------------------------------------------
// Taffy tree building
// ---------------------------------------------------------------------------

fn new_taffy_node(
    taffy: &mut TaffyTree<TaffySlot>,
    style: TaffyStyle,
    children: &[NodeId],
    slot: TaffySlot,
) -> Result<NodeId, LayoutError> {
    let id = if children.is_empty() {
        taffy.new_leaf(style).map_err(taffy_error)?
    } else {
        taffy
            .new_with_children(style, children)
            .map_err(taffy_error)?
    };
    taffy
        .set_node_context(id, Some(slot))
        .map_err(taffy_error)?;
    Ok(id)
}

fn build_inline_wrapper(
    env: &LayoutEnv<'_>,
    flat: &[FlatNode<'_>],
    taffy: &mut TaffyTree<TaffySlot>,
    owner: usize,
    items: Vec<usize>,
) -> Result<NodeId, LayoutError> {
    let mut style = TaffyStyle::DEFAULT;
    style.display = TaffyDisplay::Block;
    style.box_sizing = TaffyBoxSizing::ContentBox;
    style.direction = map_direction(flat[owner].style.direction);
    style.align_items = TaffyAlignItems::NORMAL;
    style.align_content = TaffyAlignContent::NORMAL;
    style.justify_content = TaffyAlignContent::NORMAL;
    style.position = TaffyPosition::Static;
    let _ = env;
    new_taffy_node(taffy, style, &[], TaffySlot::InlineWrapper { owner, items })
}

fn build_block_children(
    env: &LayoutEnv<'_>,
    flat: &[FlatNode<'_>],
    taffy: &mut TaffyTree<TaffySlot>,
    owner: usize,
) -> Result<Vec<NodeId>, LayoutError> {
    let mut child_ids = Vec::new();
    let mut pending_inline: Vec<usize> = Vec::new();
    for &child in &flat[owner].children {
        if flat[child].hidden || flat[child].style.display == Display::None {
            continue;
        }
        let out_of_flow = matches!(
            flat[child].style.position,
            Position::Absolute | Position::Fixed
        );
        let inline = !out_of_flow && super::tree::is_inline_level(flat, child);
        if inline {
            pending_inline.push(child);
        } else {
            if !pending_inline.is_empty() {
                let wrapper = build_inline_wrapper(
                    env,
                    flat,
                    taffy,
                    owner,
                    std::mem::take(&mut pending_inline),
                )?;
                child_ids.push(wrapper);
            }
            child_ids.push(build_taffy_node(env, flat, taffy, child)?);
        }
    }
    if !pending_inline.is_empty() {
        let wrapper = build_inline_wrapper(env, flat, taffy, owner, pending_inline)?;
        child_ids.push(wrapper);
    }
    Ok(child_ids)
}

fn build_flex_or_grid_children(
    env: &LayoutEnv<'_>,
    flat: &[FlatNode<'_>],
    taffy: &mut TaffyTree<TaffySlot>,
    owner: usize,
) -> Result<Vec<NodeId>, LayoutError> {
    let mut entries: Vec<(i32, usize, NodeId)> = Vec::new();
    for (seq, &child) in flat[owner].children.iter().enumerate() {
        if flat[child].hidden || flat[child].style.display == Display::None {
            continue;
        }
        let id = build_taffy_node(env, flat, taffy, child)?;
        entries.push((flat[child].style.order, seq, id));
    }
    entries.sort_by_key(|(order, seq, _)| (*order, *seq));
    Ok(entries.into_iter().map(|(_, _, id)| id).collect())
}

fn build_taffy_node(
    env: &LayoutEnv<'_>,
    flat: &[FlatNode<'_>],
    taffy: &mut TaffyTree<TaffySlot>,
    node: usize,
) -> Result<NodeId, LayoutError> {
    let entry = &flat[node];
    match &entry.node.kind {
        NodeKind::Text(_) => {
            let style = taffy_style_for_node(flat, env, node, TaffyDisplay::Block, None);
            new_taffy_node(taffy, style, &[], TaffySlot::Text(node))
        }
        NodeKind::Image(image) => {
            let mut style = taffy_style_for_node(
                flat,
                env,
                node,
                TaffyDisplay::Block,
                intrinsic_aspect_ratio(image),
            );
            style.item_is_replaced = true;
            new_taffy_node(taffy, style, &[], TaffySlot::Image(node))
        }
        NodeKind::Custom(widget) => {
            let is_opaque = matches!(widget.payload, WidgetPayload::Opaque { .. });
            let mut style = taffy_style_for_node(
                flat,
                env,
                node,
                TaffyDisplay::Block,
                if is_opaque {
                    widget
                        .fallback
                        .aspect_ratio
                        .map(|r| r.width as f32 / r.height as f32)
                } else {
                    None
                },
            );
            if is_opaque {
                if entry.style.width == Dimension::Auto
                    && let Some(width) = widget.fallback.reserved_width
                {
                    style.size.width = TaffyDimension::length(width.to_px() * env.zoom);
                }
                if entry.style.height == Dimension::Auto
                    && let Some(height) = widget.fallback.reserved_height
                {
                    style.size.height = TaffyDimension::length(height.to_px() * env.zoom);
                }
            }
            new_taffy_node(taffy, style, &[], TaffySlot::Custom(node))
        }
        NodeKind::Element(_) => {
            let display = map_display_eir(entry.style.display);
            let style = taffy_style_for_node(flat, env, node, display, None);
            let children = match display {
                TaffyDisplay::Flex | TaffyDisplay::Grid => {
                    build_flex_or_grid_children(env, flat, taffy, node)?
                }
                _ => build_block_children(env, flat, taffy, node)?,
            };
            new_taffy_node(taffy, style, &children, TaffySlot::Element(node))
        }
    }
}

fn compute_tree(
    engine: &mut Engine<'_>,
    flat: &[FlatNode<'_>],
    taffy: &mut TaffyTree<TaffySlot>,
    root_id: NodeId,
    available: Size<AvailableSpace>,
) -> Result<(), LayoutError> {
    taffy
        .compute_layout_with_measure(root_id, available, |inputs, _node_id, context, style| {
            match context {
                Some(slot) => measure_slot(engine, flat, slot, inputs, style),
                None => LayoutOutput::HIDDEN,
            }
        })
        .map_err(taffy_error)
}

fn measure_slot(
    engine: &mut Engine<'_>,
    flat: &[FlatNode<'_>],
    slot: &TaffySlot,
    inputs: LayoutInput,
    style: &TaffyStyle,
) -> LayoutOutput {
    match slot {
        TaffySlot::Element(_) => {
            taffy::compute_leaf_layout(inputs, style, |_, _| 0.0, |_, _| Size::ZERO)
        }
        TaffySlot::Text(node) => {
            let node = *node;
            let env = engine.env;
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |_, available| {
                    let max_width = available.width.into_option();
                    let containing = max_width.unwrap_or(env.viewport_width.max(1.0));
                    let measure = layout_inline_context(
                        flat,
                        &env,
                        node,
                        &[node],
                        max_width,
                        false,
                        None,
                        containing,
                        engine,
                    );
                    Size {
                        width: measure.width,
                        height: measure.height,
                    }
                },
            )
        }
        TaffySlot::InlineWrapper { owner, items } => {
            let owner = *owner;
            let items = items.clone();
            let env = engine.env;
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |_, available| {
                    let max_width = available.width.into_option();
                    let containing = max_width.unwrap_or(env.viewport_width.max(1.0));
                    let measure = layout_inline_context(
                        flat, &env, owner, &items, max_width, true, None, containing, engine,
                    );
                    Size {
                        width: measure.width,
                        height: measure.height,
                    }
                },
            )
        }
        TaffySlot::Image(node) => {
            let node = *node;
            let image = match &flat[node].node.kind {
                NodeKind::Image(image) => image.clone(),
                _ => {
                    return taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |_, _| Size::ZERO,
                    );
                }
            };
            let natural = natural_size(&image, engine.env.zoom).unwrap_or((0.0, 0.0));
            let style_aspect = style.aspect_ratio;
            let effective_ratio = intrinsic_aspect_ratio(&image).or(style_aspect);
            let width_set = style.size.width != TaffyDimension::auto();
            let height_set = style.size.height != TaffyDimension::auto();
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                move |_, available| {
                    let avail_w = available.width.into_option();
                    let avail_h = available.height.into_option();
                    let w_known = if width_set { avail_w } else { None };
                    let h_known = if height_set { avail_h } else { None };
                    match (w_known, h_known) {
                        (Some(w), Some(h)) => Size {
                            width: w,
                            height: h,
                        },
                        (Some(w), None) => {
                            let h = effective_ratio
                                .map(|r| if r > 0.0 { w / r } else { 0.0 })
                                .unwrap_or(natural.1);
                            Size {
                                width: w,
                                height: h,
                            }
                        }
                        (None, Some(h)) => {
                            let w = effective_ratio.map(|r| h * r).unwrap_or(natural.0);
                            Size {
                                width: w,
                                height: h,
                            }
                        }
                        (None, None) => {
                            if let Some(r) = effective_ratio {
                                let w = natural.0;
                                let h = if r > 0.0 { w / r } else { 0.0 };
                                Size {
                                    width: w,
                                    height: h,
                                }
                            } else {
                                Size {
                                    width: natural.0,
                                    height: natural.1,
                                }
                            }
                        }
                    }
                },
            )
        }
        TaffySlot::Custom(node) => {
            let node = *node;
            let widget = match &flat[node].node.kind {
                NodeKind::Custom(widget) => widget.clone(),
                _ => {
                    return taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |_, _| Size::ZERO,
                    );
                }
            };
            let env = engine.env;
            let is_opaque = matches!(widget.payload, WidgetPayload::Opaque { .. });
            let fallback_ratio = widget
                .fallback
                .aspect_ratio
                .map(|r| r.width as f32 / r.height as f32);
            let width_set = style.size.width != TaffyDimension::auto();
            let height_set = style.size.height != TaffyDimension::auto();
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                move |_, available| {
                    let avail_w = available.width.into_option();
                    let avail_h = available.height.into_option();
                    if is_opaque {
                        let w_known = if width_set { avail_w } else { None };
                        let h_known = if height_set { avail_h } else { None };
                        match (w_known, h_known) {
                            (Some(w), Some(h)) => Size {
                                width: w,
                                height: h,
                            },
                            (Some(w), None) => {
                                let h = fallback_ratio
                                    .or(style.aspect_ratio)
                                    .map(|r| if r > 0.0 { w / r } else { 0.0 })
                                    .unwrap_or(0.0);
                                Size {
                                    width: w,
                                    height: h,
                                }
                            }
                            (None, Some(h)) => {
                                let w = fallback_ratio
                                    .or(style.aspect_ratio)
                                    .map(|r| h * r)
                                    .unwrap_or(0.0);
                                Size {
                                    width: w,
                                    height: h,
                                }
                            }
                            (None, None) => {
                                if let Some(ratio) = fallback_ratio.or(style.aspect_ratio) {
                                    let width = avail_w.unwrap_or(0.0);
                                    Size {
                                        width,
                                        height: if ratio > 0.0 { width / ratio } else { 0.0 },
                                    }
                                } else {
                                    Size::ZERO
                                }
                            }
                        }
                    } else {
                        let content_width = avail_w;
                        let result =
                            layout_widget(flat, &env, node, &widget, content_width, None, engine);
                        Size {
                            width: result.width,
                            height: result.height,
                        }
                    }
                },
            )
        }
    }
}

fn compute_atomic_root(
    engine: &mut Engine<'_>,
    flat: &[FlatNode<'_>],
    node: usize,
    containing_width: f32,
) -> Result<(TaffyTree<TaffySlot>, NodeId), LayoutError> {
    let env = engine.env;
    let mut taffy = TaffyTree::new();
    taffy.disable_rounding();
    let root_id = build_taffy_node(&env, flat, &mut taffy, node)?;
    let width_auto = {
        let root_style = taffy.style(root_id).map_err(taffy_error)?;
        root_style.size.width == TaffyDimension::auto()
    };
    let containing = containing_width.max(0.0);
    let replaced_root = matches!(&flat[node].node.kind, NodeKind::Image(_));
    if width_auto {
        let available = Size {
            width: AvailableSpace::MaxContent,
            height: AvailableSpace::MaxContent,
        };
        compute_tree(engine, flat, &mut taffy, root_id, available)?;
        let width = taffy.layout(root_id).map_err(taffy_error)?.size.width;
        if !replaced_root && width > containing + 0.001 {
            let available = Size {
                width: AvailableSpace::Definite(containing),
                height: AvailableSpace::MaxContent,
            };
            compute_tree(engine, flat, &mut taffy, root_id, available)?;
        }
    } else {
        let available = Size {
            width: AvailableSpace::Definite(containing),
            height: AvailableSpace::MaxContent,
        };
        compute_tree(engine, flat, &mut taffy, root_id, available)?;
    }
    Ok((taffy, root_id))
}

// ---------------------------------------------------------------------------
// Emission
// ---------------------------------------------------------------------------

fn box_rects(layout: &taffy::Layout, origin: (f32, f32)) -> (FragmentRect, FragmentRect) {
    let border_x = origin.0;
    let border_y = origin.1;
    let border_rect =
        FragmentRect::from_f32(border_x, border_y, layout.size.width, layout.size.height);
    let content_x = border_x + layout.border.left + layout.padding.left;
    let content_y = border_y + layout.border.top + layout.padding.top;
    let content_rect = FragmentRect::from_f32(
        content_x,
        content_y,
        layout.content_box_width().max(0.0),
        layout.content_box_height().max(0.0),
    );
    (border_rect, content_rect)
}

fn emit_node(
    engine: &mut Engine<'_>,
    flat: &[FlatNode<'_>],
    taffy: &TaffyTree<TaffySlot>,
    node_id: NodeId,
    border_origin: (f32, f32),
) {
    let Ok(layout) = taffy.layout(node_id) else {
        return;
    };
    let layout_copy = *layout;
    let (border_rect, content_rect) = box_rects(&layout_copy, border_origin);
    let Some(slot) = taffy.get_node_context(node_id).cloned() else {
        return;
    };
    let env = engine.env;
    match slot {
        TaffySlot::Element(node) => {
            if let Some(state) = engine.boxes.get_mut(node) {
                state.border_rect = border_rect;
                state.content_rect = content_rect;
            }
            if flat[node].style.container_type != ContainerType::Normal {
                engine.container_sizes[node] = Some((
                    content_rect.width.to_px().max(0.0),
                    content_rect.height.to_px().max(0.0),
                ));
            }
            if let Ok(children) = taffy.children(node_id) {
                for child in children {
                    if let Ok(child_layout) = taffy.layout(child) {
                        let child_origin = (
                            border_origin.0 + child_layout.location.x,
                            border_origin.1 + child_layout.location.y,
                        );
                        emit_node(engine, flat, taffy, child, child_origin);
                    }
                }
            }
        }
        TaffySlot::Text(node) => {
            let content_x = content_rect.x.to_px();
            let content_y = content_rect.y.to_px();
            let content_width = content_rect.width.to_px().max(0.0);
            layout_inline_context(
                flat,
                &env,
                node,
                &[node],
                Some(content_width),
                false,
                Some((content_x, content_y)),
                content_width.max(1.0),
                engine,
            );
        }
        TaffySlot::Image(node) => {
            if let Some(state) = engine.boxes.get_mut(node) {
                state.border_rect = border_rect;
                state.content_rect = content_rect;
            }
            if let NodeKind::Image(image) = &flat[node].node.kind {
                let image_layout =
                    compute_image_layout(image, content_rect, &env, flat[node].unit_ctx());
                if let Some(state) = engine.boxes.get_mut(node) {
                    state.image = Some(image_layout);
                }
            }
        }
        TaffySlot::Custom(node) => {
            if let Some(state) = engine.boxes.get_mut(node) {
                state.border_rect = border_rect;
                state.content_rect = content_rect;
            }
            if let NodeKind::Custom(widget) = &flat[node].node.kind {
                let content_x = content_rect.x.to_px();
                let content_y = content_rect.y.to_px();
                let content_width = content_rect.width.to_px().max(0.0);
                let result = layout_widget(
                    flat,
                    &env,
                    node,
                    widget,
                    Some(content_width),
                    Some((content_x, content_y)),
                    engine,
                );
                if let Some(state) = engine.boxes.get_mut(node) {
                    state.widget = result.layout;
                }
            }
        }
        TaffySlot::InlineWrapper { owner, items } => {
            let content_x = content_rect.x.to_px();
            let content_y = content_rect.y.to_px();
            let content_width = content_rect.width.to_px().max(0.0);
            layout_inline_context(
                flat,
                &env,
                owner,
                &items,
                Some(content_width),
                false,
                Some((content_x, content_y)),
                content_width.max(1.0),
                engine,
            );
        }
    }
}

/// Materializes the current engine boxes into fragment box records.
pub(crate) fn fragment_boxes(engine: &Engine<'_>, flat: &[FlatNode<'_>]) -> Vec<FragmentBox> {
    flat.iter()
        .enumerate()
        .map(|(index, entry)| {
            let state = &engine.boxes[index];
            let kind = match &entry.node.kind {
                NodeKind::Element(_) => FragmentBoxKind::Element,
                NodeKind::Text(_) => FragmentBoxKind::Text,
                NodeKind::Image(_) => FragmentBoxKind::Image,
                NodeKind::Custom(_) => FragmentBoxKind::Custom,
            };
            FragmentBox {
                node: index as u32,
                kind,
                border_rect: state.border_rect,
                content_rect: state.content_rect,
                visible: state.visible,
                opacity: state.opacity,
                background: state.background.clone(),
                text: state.text.clone(),
                image: state.image.clone(),
                widget: state.widget.clone(),
            }
        })
        .collect()
}

/// Builds the fragment viewport metadata from the active options.
pub(crate) fn fragment_viewport(env: &LayoutEnv<'_>) -> FragmentViewport {
    FragmentViewport {
        width: quantize_px(env.viewport_width),
        height: quantize_px(env.viewport_height),
        device_pixel_ratio: quantize_number(env.options.device_pixel_ratio),
        zoom: quantize_number(env.options.zoom),
        font_scale: quantize_number(env.options.font_scale),
        media_type: env.options.media_type,
    }
}

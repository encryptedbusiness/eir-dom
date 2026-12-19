//! Inline formatting context: whitespace processing, text shaping, line
//! breaking, alignment, and inline/atomic box placement.

use std::collections::BTreeMap;

use crate::model::{
    Color, Direction, FontFamily, FontStyle, Length, NodeKind, OverflowWrap, TextAlign,
    TextTransform, VerticalAlign, WhiteSpace, WordBreak,
};

use super::fragment::{FragmentRect, Glyph, GlyphRun, TextLayout, TextLine};
use super::style::effective_border_widths;
use super::tree::FlatNode;
use super::units::{LayoutEnv, UnitContext, quantize_px, resolve_length, resolve_line_height};

const WRAP_EPSILON: f32 = 1e-3;

/// Resolved text styling for one node or synthetic text block.
#[derive(Debug, Clone)]
pub(crate) struct TextSpec {
    pub font_family: Vec<FontFamily>,
    pub font_size: f32,
    pub weight: u16,
    pub font_style: FontStyle,
    pub color: Color,
    pub underline: bool,
    pub strikethrough: bool,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub line_height: f32,
    pub white_space: WhiteSpace,
    pub word_break: WordBreak,
    pub overflow_wrap: OverflowWrap,
    pub vertical_align: VerticalAlign,
    pub text_align: TextAlign,
    pub text_indent: Length,
    pub direction: Direction,
    pub text_transform: TextTransform,
    pub unit_ctx: UnitContext,
}

impl TextSpec {
    /// Builds a text style for an EIR node from its resolved style.
    pub(crate) fn for_node(flat: &[FlatNode<'_>], env: &LayoutEnv<'_>, node: usize) -> Self {
        let entry = &flat[node];
        let style = &entry.style;
        let ctx = entry.unit_ctx();
        let decoration = style.text_decoration;
        Self {
            font_family: style.font_family.clone(),
            font_size: entry.font_size,
            weight: style.font_weight.0,
            font_style: style.font_style,
            color: style.color,
            underline: decoration.underline,
            strikethrough: decoration.line_through,
            letter_spacing: resolve_length(env, ctx, style.letter_spacing, entry.font_size),
            word_spacing: resolve_length(env, ctx, style.word_spacing, entry.font_size),
            line_height: resolve_line_height(env, ctx, style.line_height),
            white_space: style.white_space,
            word_break: style.word_break,
            overflow_wrap: style.overflow_wrap,
            vertical_align: style.vertical_align,
            text_align: style.text_align,
            text_indent: style.text_indent,
            direction: style.direction,
            text_transform: style.text_transform,
            unit_ctx: ctx,
        }
    }

    fn wraps(&self) -> bool {
        matches!(
            self.white_space,
            WhiteSpace::Normal
                | WhiteSpace::PreWrap
                | WhiteSpace::PreLine
                | WhiteSpace::BreakSpaces
        )
    }

    fn collapses_spaces(&self) -> bool {
        matches!(
            self.white_space,
            WhiteSpace::Normal | WhiteSpace::NoWrap | WhiteSpace::PreLine
        )
    }

    fn breaks_newlines(&self) -> bool {
        matches!(
            self.white_space,
            WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::PreLine | WhiteSpace::BreakSpaces
        )
    }

    fn break_each_char(&self) -> bool {
        self.wraps()
            && (matches!(self.word_break, WordBreak::BreakAll)
                || matches!(self.overflow_wrap, OverflowWrap::Anywhere))
    }

    fn can_emergency_break(&self) -> bool {
        self.wraps()
            && (matches!(
                self.overflow_wrap,
                OverflowWrap::BreakWord | OverflowWrap::Anywhere
            ) || matches!(self.word_break, WordBreak::BreakAll | WordBreak::BreakWord))
    }
}

/// A shaped glyph relative to the start of its text run.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShapedGlyph {
    pub id: u32,
    pub x: f32,
    pub advance: f32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ShapedText {
    pub width: f32,
    pub glyphs: Vec<ShapedGlyph>,
}

impl ShapedText {
    pub(crate) fn fallback(text: &str, spec: &TextSpec) -> Self {
        let mut glyphs = Vec::new();
        let mut x = 0.0f32;
        for ch in text.chars() {
            let mut advance = 0.5 * spec.font_size + spec.letter_spacing;
            if ch.is_whitespace() {
                advance += spec.word_spacing;
            }
            advance = advance.max(0.0);
            glyphs.push(ShapedGlyph {
                id: ch as u32,
                x,
                advance,
            });
            x += advance;
        }
        Self { width: x, glyphs }
    }
}

/// Metrics of an atomic inline box, in its containing inline context.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct AtomicMetrics {
    /// Margin-box width.
    pub outer_width: f32,
    /// Margin-box height.
    pub outer_height: f32,
    /// Baseline offset from the margin-box top.
    pub baseline: f32,
    pub margin_left: f32,
    pub margin_top: f32,
}

/// Measurement returned by inline layout.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct InlineMeasure {
    pub width: f32,
    pub height: f32,
}

/// Operations the inline engine delegates to the layout engine.
pub(crate) trait InlineOps {
    fn shape(&mut self, spec: &TextSpec, text: &str) -> ShapedText;
    fn measure_atomic(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
    ) -> AtomicMetrics;
    fn emit_atomic(
        &mut self,
        flat: &[FlatNode<'_>],
        node: usize,
        containing_width: f32,
        border_x: f32,
        border_y: f32,
    );
    fn box_rect(&self, node: usize) -> Option<FragmentRect>;
    fn set_box_rects(&mut self, node: usize, border_rect: FragmentRect, content_rect: FragmentRect);
    fn set_text_layout(
        &mut self,
        node: usize,
        border_rect: FragmentRect,
        content_rect: FragmentRect,
        layout: TextLayout,
    );
}

enum RawKind {
    Word,
    Space { collapsible: bool },
    Atomic,
    Break { br_node: Option<usize> },
}

struct RawToken {
    node: Option<usize>,
    spec: Option<TextSpec>,
    kind: RawKind,
    text: String,
}

enum PreparedKind {
    Text {
        node: Option<usize>,
        spec: TextSpec,
        text: String,
        glyphs: Vec<ShapedGlyph>,
        width: f32,
        is_space: bool,
    },
    CollapsibleSpace {
        node: Option<usize>,
        spec: TextSpec,
    },
    Atomic {
        node: usize,
        metrics: AtomicMetrics,
        align: VerticalAlign,
        unit_ctx: UnitContext,
    },
    Break {
        br_node: Option<usize>,
    },
}

struct FlattenedInline {
    raw: Vec<RawToken>,
    processed: BTreeMap<usize, String>,
    inline_elements: Vec<usize>,
}

enum EntryData {
    Text {
        node: Option<usize>,
        spec: TextSpec,
        glyphs: Vec<ShapedGlyph>,
        is_space: bool,
    },
    Atomic {
        node: usize,
        metrics: AtomicMetrics,
        align: VerticalAlign,
        unit_ctx: UnitContext,
    },
}

struct LineEntry {
    data: EntryData,
    width: f32,
}

#[derive(Default)]
struct LineContent {
    entries: Vec<LineEntry>,
    width: f32,
    ended_with_break: bool,
    br_node: Option<usize>,
}

fn apply_text_transform(text: &str, transform: TextTransform) -> String {
    match transform {
        TextTransform::None => text.to_string(),
        TextTransform::Uppercase => text.chars().flat_map(char::to_uppercase).collect(),
        TextTransform::Lowercase => text.chars().flat_map(char::to_lowercase).collect(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut at_word_start = true;
            for ch in text.chars() {
                if ch.is_alphanumeric() {
                    if at_word_start {
                        out.extend(ch.to_uppercase());
                    } else {
                        out.push(ch);
                    }
                    at_word_start = false;
                } else {
                    out.push(ch);
                    at_word_start = true;
                }
            }
            out
        }
    }
}

fn flush_word(raw: &mut Vec<RawToken>, node: Option<usize>, spec: &TextSpec, word: &mut String) {
    if !word.is_empty() {
        raw.push(RawToken {
            node,
            spec: Some(spec.clone()),
            kind: RawKind::Word,
            text: std::mem::take(word),
        });
    }
}

/// Tokenizes text according to CSS white-space, word-break, overflow-wrap, and
/// text-transform rules. Returns the processed text string.
fn tokenize_text(
    raw: &mut Vec<RawToken>,
    node: Option<usize>,
    spec: &TextSpec,
    text: &str,
) -> String {
    let transformed = apply_text_transform(text, spec.text_transform);
    let mut processed = String::with_capacity(transformed.len());
    let mut word = String::new();
    let chars: Vec<char> = transformed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut ch = chars[i];
        if ch == '\r' {
            if chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            ch = '\n';
        }
        let is_newline = matches!(ch, '\n' | '\u{2028}' | '\u{2029}');
        if is_newline && spec.breaks_newlines() {
            flush_word(raw, node, spec, &mut word);
            raw.push(RawToken {
                node,
                spec: Some(spec.clone()),
                kind: RawKind::Break { br_node: None },
                text: String::new(),
            });
            processed.push('\n');
            i += 1;
            continue;
        }
        let is_space = ch.is_whitespace();
        if is_space {
            flush_word(raw, node, spec, &mut word);
            if spec.collapses_spaces() {
                let duplicate = matches!(
                    raw.last(),
                    Some(RawToken {
                        kind: RawKind::Space { collapsible: true },
                        ..
                    })
                );
                if !duplicate {
                    raw.push(RawToken {
                        node,
                        spec: Some(spec.clone()),
                        kind: RawKind::Space { collapsible: true },
                        text: " ".to_string(),
                    });
                    processed.push(' ');
                }
            } else {
                raw.push(RawToken {
                    node,
                    spec: Some(spec.clone()),
                    kind: RawKind::Space { collapsible: false },
                    text: " ".to_string(),
                });
                processed.push(' ');
            }
            i += 1;
            continue;
        }
        if spec.break_each_char() {
            flush_word(raw, node, spec, &mut word);
            let mut buf = String::new();
            buf.push(ch);
            raw.push(RawToken {
                node,
                spec: Some(spec.clone()),
                kind: RawKind::Word,
                text: buf,
            });
            processed.push(ch);
        } else {
            word.push(ch);
            processed.push(ch);
        }
        i += 1;
    }
    flush_word(raw, node, spec, &mut word);
    processed
}

fn collect_inline(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    out: &mut FlattenedInline,
) {
    let entry = &flat[node];
    if entry.hidden || entry.style.display == crate::model::Display::None {
        return;
    }
    match &entry.node.kind {
        NodeKind::Text(text_node) => {
            let spec = TextSpec::for_node(flat, env, node);
            let processed = tokenize_text(&mut out.raw, Some(node), &spec, &text_node.text);
            out.processed.insert(node, processed);
        }
        NodeKind::Image(_) | NodeKind::Custom(_) => {
            out.raw.push(RawToken {
                node: Some(node),
                spec: None,
                kind: RawKind::Atomic,
                text: String::new(),
            });
        }
        NodeKind::Element(element) => {
            let display = entry.style.display;
            if element.tag.eq_ignore_ascii_case("br") {
                out.raw.push(RawToken {
                    node: Some(node),
                    spec: None,
                    kind: RawKind::Break {
                        br_node: Some(node),
                    },
                    text: String::new(),
                });
            } else if super::tree::is_inline_display(display)
                && !super::tree::is_atomic_inline_display(display)
            {
                out.inline_elements.push(node);
                for &child in &entry.children {
                    collect_inline(flat, env, child, out);
                }
            } else {
                out.raw.push(RawToken {
                    node: Some(node),
                    spec: None,
                    kind: RawKind::Atomic,
                    text: String::new(),
                });
            }
        }
    }
}

fn shape_space(ops: &mut dyn InlineOps, spec: &TextSpec) -> (Vec<ShapedGlyph>, f32) {
    let shaped = ops.shape(spec, " ");
    let width = if shaped.width > 0.0 {
        shaped.width
    } else {
        shaped.glyphs.iter().map(|g| g.advance).sum()
    };
    if shaped.glyphs.is_empty() && width > 0.0 {
        (
            vec![ShapedGlyph {
                id: 32,
                x: 0.0,
                advance: width,
            }],
            width,
        )
    } else {
        (shaped.glyphs, width)
    }
}

fn prepare_tokens(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    raw: Vec<RawToken>,
    ops: &mut dyn InlineOps,
    containing_width: f32,
) -> Vec<PreparedKind> {
    let mut prepared = Vec::with_capacity(raw.len());
    for token in raw {
        match token.kind {
            RawKind::Word => {
                if let Some(spec) = token.spec {
                    let shaped = ops.shape(&spec, &token.text);
                    let width = if shaped.width > 0.0 {
                        shaped.width
                    } else {
                        shaped.glyphs.iter().map(|g| g.advance).sum()
                    };
                    prepared.push(PreparedKind::Text {
                        node: token.node,
                        spec,
                        text: token.text,
                        glyphs: shaped.glyphs,
                        width,
                        is_space: false,
                    });
                }
            }
            RawKind::Space { collapsible } => {
                if let Some(spec) = token.spec {
                    if collapsible {
                        prepared.push(PreparedKind::CollapsibleSpace {
                            node: token.node,
                            spec,
                        });
                    } else {
                        let (glyphs, width) = shape_space(ops, &spec);
                        prepared.push(PreparedKind::Text {
                            node: token.node,
                            spec,
                            text: " ".to_string(),
                            glyphs,
                            width,
                            is_space: true,
                        });
                    }
                }
            }
            RawKind::Atomic => {
                if let Some(node) = token.node {
                    let metrics = ops.measure_atomic(flat, node, containing_width);
                    let align = flat
                        .get(node)
                        .map(|n| n.style.vertical_align)
                        .unwrap_or(VerticalAlign::Baseline);
                    let unit_ctx = flat
                        .get(node)
                        .map(|n| n.unit_ctx())
                        .unwrap_or_else(|| UnitContext::new(16.0, 16.0));
                    prepared.push(PreparedKind::Atomic {
                        node,
                        metrics,
                        align,
                        unit_ctx,
                    });
                }
            }
            RawKind::Break { br_node } => {
                prepared.push(PreparedKind::Break { br_node });
            }
        }
    }
    let _ = env;
    prepared
}

fn text_entry_from_kind(ops: &mut dyn InlineOps, kind: &PreparedKind) -> Option<(LineEntry, bool)> {
    let _ = ops;
    match kind {
        PreparedKind::Text {
            node,
            spec,
            glyphs,
            width,
            is_space,
            ..
        } => Some((
            LineEntry {
                data: EntryData::Text {
                    node: *node,
                    spec: spec.clone(),
                    glyphs: glyphs.clone(),
                    is_space: *is_space,
                },
                width: *width,
            },
            spec.wraps(),
        )),
        PreparedKind::Atomic {
            node,
            metrics,
            align,
            unit_ctx,
        } => Some((
            LineEntry {
                data: EntryData::Atomic {
                    node: *node,
                    metrics: *metrics,
                    align: *align,
                    unit_ctx: *unit_ctx,
                },
                width: metrics.outer_width,
            },
            true,
        )),
        PreparedKind::CollapsibleSpace { .. } => None,
        PreparedKind::Break { .. } => None,
    }
}

fn break_lines(
    prepared: &[PreparedKind],
    owner_spec: &TextSpec,
    env: &LayoutEnv<'_>,
    ops: &mut dyn InlineOps,
    max_width: Option<f32>,
    origin_x: f32,
) -> Vec<LineContent> {
    let indent = resolve_length(
        env,
        owner_spec.unit_ctx,
        owner_spec.text_indent,
        max_width.unwrap_or(0.0),
    );
    let mut lines: Vec<LineContent> = Vec::new();
    let mut current = LineContent::default();
    let mut pending_space: Option<(Option<usize>, TextSpec)> = None;

    let first_line_limit = max_width.map(|w| (w - indent).max(0.0));
    let limit_for = |lines: &[LineContent], wraps: bool| -> Option<f32> {
        if !wraps {
            return None;
        }
        if lines.is_empty() {
            first_line_limit
        } else {
            max_width
        }
    };

    let mut index = 0;
    while index < prepared.len() {
        match &prepared[index] {
            PreparedKind::CollapsibleSpace { node, spec } => {
                if !current.entries.is_empty() {
                    pending_space = Some((*node, spec.clone()));
                }
                index += 1;
            }
            PreparedKind::Break { br_node } => {
                pending_space = None;
                current.ended_with_break = true;
                current.br_node = *br_node;
                lines.push(std::mem::take(&mut current));
                index += 1;
            }
            PreparedKind::Text { .. } | PreparedKind::Atomic { .. } => {
                let (entry, mut wraps) = text_entry_from_kind(ops, &prepared[index]).unwrap();
                if matches!(prepared[index], PreparedKind::Atomic { .. }) {
                    wraps = owner_spec.wraps();
                }
                let entry_is_preserved_space =
                    matches!(&entry.data, EntryData::Text { is_space: true, .. });
                // Materialize any pending collapsible space if it fits with
                // the next token on the current line.
                if let Some((space_node, space_spec)) = pending_space.take()
                    && !current.entries.is_empty()
                {
                    {
                        let (glyphs, space_width) = shape_space(ops, &space_spec);
                        let fits = match limit_for(&lines, wraps) {
                            Some(limit) => {
                                current.width + space_width + entry.width <= limit + WRAP_EPSILON
                            }
                            None => true,
                        };
                        if fits {
                            current.entries.push(LineEntry {
                                data: EntryData::Text {
                                    node: space_node,
                                    spec: space_spec,
                                    glyphs,
                                    is_space: true,
                                },
                                width: space_width,
                            });
                            current.width += space_width;
                        } else {
                            lines.push(std::mem::take(&mut current));
                        }
                    }
                }
                // Wrap before this token if it does not fit on the current line.
                if let Some(limit) = limit_for(&lines, wraps)
                    && !current.entries.is_empty()
                    && !entry_is_preserved_space
                    && current.width + entry.width > limit + WRAP_EPSILON
                {
                    lines.push(std::mem::take(&mut current));
                }
                current.width += entry.width;
                current.entries.push(entry);
                index += 1;
            }
        }
    }
    if !current.entries.is_empty() {
        lines.push(current);
    }
    let _ = origin_x;
    lines
}

#[allow(clippy::too_many_arguments)]
fn position_lines(
    lines: Vec<LineContent>,
    owner_spec: &TextSpec,
    env: &LayoutEnv<'_>,
    flat: &[FlatNode<'_>],
    max_width: Option<f32>,
    containing_width: f32,
    emit: Option<(f32, f32)>,
    ops: &mut dyn InlineOps,
) -> PositionedInline {
    let indent = resolve_length(
        env,
        owner_spec.unit_ctx,
        owner_spec.text_indent,
        max_width.unwrap_or(0.0),
    );
    let origin_x = emit.map(|(x, _)| x).unwrap_or(0.0);
    let origin_y = emit.map(|(_, y)| y).unwrap_or(0.0);
    let mut line_y = origin_y;
    let mut total_height = 0.0f32;
    let mut max_width_seen = 0.0f32;
    let mut lines_by_node: BTreeMap<usize, Vec<TextLine>> = BTreeMap::new();
    let mut all_lines: Vec<TextLine> = Vec::new();

    for (line_index, line) in lines.iter().enumerate() {
        let computed = compute_line_metrics(line, owner_spec, env);
        let local_indent = if line_index == 0 { indent } else { 0.0 };
        let line_content_width = line.width;
        max_width_seen = max_width_seen.max(local_indent + line_content_width);
        let free_space = max_width
            .map(|w| w - local_indent - line_content_width)
            .unwrap_or(0.0);
        let is_last = line_index + 1 == lines.len();
        let justify = owner_spec.text_align == TextAlign::Justify
            && !is_last
            && !line.ended_with_break
            && free_space > 0.0;
        let align_offset = match owner_spec.text_align {
            TextAlign::Start => {
                if owner_spec.direction == Direction::Ltr {
                    0.0
                } else {
                    free_space.max(0.0)
                }
            }
            TextAlign::End => {
                if owner_spec.direction == Direction::Ltr {
                    free_space.max(0.0)
                } else {
                    0.0
                }
            }
            TextAlign::Left => 0.0,
            TextAlign::Right => free_space.max(0.0),
            TextAlign::Center => free_space.max(0.0) * 0.5,
            TextAlign::Justify => {
                if justify || owner_spec.direction == Direction::Ltr {
                    0.0
                } else {
                    free_space.max(0.0)
                }
            }
        };
        let space_count = line
            .entries
            .iter()
            .filter(|e| matches!(&e.data, EntryData::Text { is_space: true, .. }))
            .count();
        let justify_extra = if justify && space_count > 0 {
            free_space / space_count as f32
        } else {
            0.0
        };
        let line_x = origin_x + local_indent + align_offset;
        let line_baseline_abs = line_y + computed.baseline;
        let mut cursor = line_x;

        let mut line_text_nodes: BTreeMap<Option<usize>, TextLine> = BTreeMap::new();

        for entry in &line.entries {
            match &entry.data {
                EntryData::Text {
                    node,
                    spec,
                    glyphs,
                    is_space,
                } => {
                    let metrics = text_box_metrics(spec);
                    let glyph_baseline = match resolve_alignment(
                        spec.vertical_align,
                        spec.unit_ctx,
                        metrics.line_height,
                        env,
                    ) {
                        AlignmentKind::Baseline(shift) => line_baseline_abs - shift,
                        AlignmentKind::Top => line_y + metrics.half_leading + metrics.ascent,
                        AlignmentKind::Bottom => {
                            line_y + computed.height - metrics.line_height
                                + metrics.half_leading
                                + metrics.ascent
                        }
                    };
                    let extra = if *is_space { justify_extra } else { 0.0 };
                    let mut placed_glyphs = Vec::with_capacity(glyphs.len());
                    for (gi, glyph) in glyphs.iter().enumerate() {
                        let advance = if gi == 0 {
                            glyph.advance + extra
                        } else {
                            glyph.advance
                        };
                        placed_glyphs.push(Glyph {
                            glyph_id: glyph.id,
                            x: quantize_px(cursor + glyph.x),
                            y: quantize_px(glyph_baseline),
                            advance: quantize_px(advance),
                        });
                    }
                    if placed_glyphs.is_empty() && *is_space && extra > 0.0 {
                        placed_glyphs.push(Glyph {
                            glyph_id: 32,
                            x: quantize_px(cursor),
                            y: quantize_px(glyph_baseline),
                            advance: quantize_px(entry.width + extra),
                        });
                    }
                    if emit.is_some() {
                        record_text_run(
                            &mut line_text_nodes,
                            *node,
                            spec,
                            &placed_glyphs,
                            cursor,
                            line_y,
                            computed.height,
                            line_baseline_abs,
                            glyph_baseline,
                            entry.width + extra,
                        );
                    }
                    cursor += entry.width + extra;
                }
                EntryData::Atomic {
                    node,
                    metrics,
                    align,
                    unit_ctx,
                } => {
                    if let Some((_, _)) = emit {
                        let item_top =
                            match resolve_alignment(*align, *unit_ctx, metrics.outer_height, env) {
                                AlignmentKind::Baseline(shift) => {
                                    line_y + computed.baseline - shift - metrics.baseline
                                }
                                AlignmentKind::Top => line_y,
                                AlignmentKind::Bottom => {
                                    line_y + computed.height - metrics.outer_height
                                }
                            };
                        let border_x = cursor + metrics.margin_left;
                        let border_y = item_top + metrics.margin_top;
                        ops.emit_atomic(flat, *node, containing_width, border_x, border_y);
                    }
                    cursor += entry.width;
                }
            }
        }

        if emit.is_some() {
            if let Some(br_node) = line.br_node {
                let rect = FragmentRect::from_f32(cursor, line_y, 0.0, computed.height);
                ops.set_box_rects(br_node, rect, rect);
            }
            for (node, text_line) in line_text_nodes {
                match node {
                    Some(node) => {
                        lines_by_node.entry(node).or_default().push(text_line);
                    }
                    None => all_lines.push(text_line),
                }
            }
        }

        total_height += computed.height;
        line_y += computed.height;
    }

    let width = max_width_seen.max(0.0);

    PositionedInline {
        measure: InlineMeasure {
            width,
            height: total_height,
        },
        lines_by_node,
        all_lines,
    }
}

/// Internal positioning result.
struct PositionedInline {
    measure: InlineMeasure,
    lines_by_node: BTreeMap<usize, Vec<TextLine>>,
    all_lines: Vec<TextLine>,
}

#[allow(clippy::too_many_arguments)]
fn record_text_run(
    line_nodes: &mut BTreeMap<Option<usize>, TextLine>,
    node: Option<usize>,
    spec: &TextSpec,
    glyphs: &[Glyph],
    run_x: f32,
    line_y: f32,
    line_height: f32,
    line_baseline_abs: f32,
    glyph_baseline: f32,
    entry_total_width: f32,
) {
    let entry = line_nodes.entry(node).or_insert_with(|| TextLine {
        x: quantize_px(run_x),
        y: quantize_px(line_y),
        width: quantize_px(entry_total_width),
        height: quantize_px(line_height),
        baseline: quantize_px(line_baseline_abs),
        runs: Vec::new(),
    });
    let entry_left = entry.x.to_px();
    let right = run_x + entry_total_width;
    if run_x < entry_left {
        entry.x = quantize_px(run_x);
    }
    let new_right = right.max(entry_left + entry.width.to_px());
    entry.width = quantize_px(new_right - entry.x.to_px());
    if let Some(last_run) = entry.runs.last_mut()
        && last_run.font_size == quantize_px(spec.font_size)
        && last_run.color == spec.color
        && last_run.weight == spec.weight
        && last_run.style == spec.font_style
        && last_run.baseline == quantize_px(glyph_baseline)
    {
        last_run.glyphs.extend_from_slice(glyphs);
    } else {
        entry.runs.push(GlyphRun {
            x: quantize_px(run_x),
            y: quantize_px(line_y),
            baseline: quantize_px(glyph_baseline),
            font_size: quantize_px(spec.font_size),
            color: spec.color,
            weight: spec.weight,
            style: spec.font_style,
            underline: spec.underline,
            strikethrough: spec.strikethrough,
            glyphs: glyphs.to_vec(),
        });
    }
}

#[derive(Clone, Copy)]
enum AlignmentKind {
    Baseline(f32),
    Top,
    Bottom,
}

fn resolve_alignment(
    align: VerticalAlign,
    ctx: UnitContext,
    line_height: f32,
    env: &LayoutEnv<'_>,
) -> AlignmentKind {
    match align {
        VerticalAlign::Baseline => AlignmentKind::Baseline(0.0),
        VerticalAlign::Sub => AlignmentKind::Baseline(-0.2 * ctx.font_size),
        VerticalAlign::Super => AlignmentKind::Baseline(0.4 * ctx.font_size),
        VerticalAlign::Middle => AlignmentKind::Baseline(0.25 * ctx.font_size),
        VerticalAlign::Top | VerticalAlign::TextTop => AlignmentKind::Top,
        VerticalAlign::Bottom | VerticalAlign::TextBottom => AlignmentKind::Bottom,
        VerticalAlign::Length(length) => {
            AlignmentKind::Baseline(resolve_length(env, ctx, length, line_height))
        }
    }
}

struct TextLineBoxMetrics {
    half_leading: f32,
    ascent: f32,
    descent: f32,
    line_height: f32,
}

fn text_box_metrics(spec: &TextSpec) -> TextLineBoxMetrics {
    let ascent = 0.8 * spec.font_size;
    let descent = 0.2 * spec.font_size;
    let line_height = spec.line_height.max(0.0);
    let half_leading = (line_height - (ascent + descent)) * 0.5;
    TextLineBoxMetrics {
        half_leading,
        ascent,
        descent,
        line_height,
    }
}

struct ComputedLine {
    height: f32,
    baseline: f32,
}

fn compute_line_metrics(
    line: &LineContent,
    owner_spec: &TextSpec,
    env: &LayoutEnv<'_>,
) -> ComputedLine {
    let root = text_box_metrics(owner_spec);
    let mut over = root.half_leading + root.ascent;
    let mut under = root.half_leading + root.descent;
    let mut top_height = 0.0f32;
    let mut bottom_height = 0.0f32;

    for entry in &line.entries {
        match &entry.data {
            EntryData::Text { spec, .. } => {
                let metrics = text_box_metrics(spec);
                match resolve_alignment(
                    spec.vertical_align,
                    spec.unit_ctx,
                    metrics.line_height,
                    env,
                ) {
                    AlignmentKind::Baseline(shift) => {
                        over = over.max(metrics.half_leading + metrics.ascent + shift);
                        under = under.max(metrics.half_leading + metrics.descent - shift);
                    }
                    AlignmentKind::Top => top_height = top_height.max(metrics.line_height),
                    AlignmentKind::Bottom => bottom_height = bottom_height.max(metrics.line_height),
                }
            }
            EntryData::Atomic {
                metrics,
                align,
                unit_ctx,
                ..
            } => match resolve_alignment(*align, *unit_ctx, metrics.outer_height, env) {
                AlignmentKind::Baseline(shift) => {
                    over = over.max(metrics.baseline + shift);
                    under = under.max(metrics.outer_height - metrics.baseline - shift);
                }
                AlignmentKind::Top => top_height = top_height.max(metrics.outer_height),
                AlignmentKind::Bottom => bottom_height = bottom_height.max(metrics.outer_height),
            },
        }
    }

    let height = (over + under)
        .max(top_height)
        .max(bottom_height)
        .max(0.35 * root.line_height);
    ComputedLine {
        height,
        baseline: over.max(0.0),
    }
}

/// Lays out an inline formatting context belonging to `owner`.
///
/// `items` are the top-level inline-level child node indices. When `origin` is
/// `Some`, text/atomic/break boxes and inline element boxes are written through
/// `ops`. `containing_width` is the width used to lay out atomic inline boxes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_inline_context(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    owner: usize,
    items: &[usize],
    max_width: Option<f32>,
    fill_width: bool,
    origin: Option<(f32, f32)>,
    containing_width: f32,
    ops: &mut dyn InlineOps,
) -> InlineMeasure {
    let mut flattened = FlattenedInline {
        raw: Vec::new(),
        processed: BTreeMap::new(),
        inline_elements: Vec::new(),
    };
    for &item in items {
        collect_inline(flat, env, item, &mut flattened);
    }
    let owner_spec = TextSpec::for_node(flat, env, owner);
    let prepared = prepare_tokens(flat, env, flattened.raw, ops, containing_width);
    // Emergency word splitting: re-expand raw word tokens when needed by
    // re-preparing from additional tokens; handled inside break_lines via the
    // original glyph counts is not possible, so we keep tokens whole and let
    // emergency-breaking styles tokenize per character in `collect_inline`
    // through `break_each_char`. Overflow-wrap: break-word is approximated by
    // per-character splitting of single word tokens below.
    let prepared = emergency_split_words(flat, env, prepared, ops, max_width, &owner_spec);
    let lines = break_lines(&prepared, &owner_spec, env, ops, max_width, 0.0);
    let positioned = position_lines(
        lines,
        &owner_spec,
        env,
        flat,
        max_width,
        containing_width,
        origin,
        ops,
    );

    if origin.is_some() {
        // Emit text layouts for all text nodes in this context first so inline
        // element unions can query their boxes.
        let mut lines_by_node = positioned.lines_by_node;
        for (&node, processed_text) in &flattened.processed {
            let lines = lines_by_node.remove(&node).unwrap_or_default();
            let mut rect = FragmentRect::ZERO;
            for line in &lines {
                let line_rect = FragmentRect {
                    x: line.x,
                    y: line.y,
                    width: line.width,
                    height: line.height,
                };
                rect = rect.union(line_rect);
            }
            if lines.is_empty() {
                let (ox, oy) = origin.unwrap_or((0.0, 0.0));
                rect = FragmentRect::from_f32(ox, oy, 0.0, 0.0);
            }
            let layout = TextLayout {
                text: processed_text.clone(),
                lines,
            };
            ops.set_text_layout(node, rect, rect, layout);
        }

        // Inline element boxes: union direct children boxes in reverse preorder.
        for &node in flattened.inline_elements.iter().rev() {
            let mut union: Option<FragmentRect> = None;
            for &child in &flat[node].children {
                if flat[child].hidden {
                    continue;
                }
                if let Some(rect) = ops.box_rect(child)
                    && !rect.is_empty()
                {
                    union = Some(match union {
                        Some(existing) => existing.union(rect),
                        None => rect,
                    });
                }
            }
            let content_rect = union.unwrap_or_else(|| {
                let (ox, oy) = origin.unwrap_or((0.0, 0.0));
                FragmentRect::from_f32(ox, oy, 0.0, 0.0)
            });
            let style = &flat[node].style;
            let ctx = flat[node].unit_ctx();
            let base_width = content_rect.width.to_px();
            let padding = crate::model::Edges::new(
                resolve_length(env, ctx, style.padding.top, base_width),
                resolve_length(env, ctx, style.padding.right, base_width),
                resolve_length(env, ctx, style.padding.bottom, base_width),
                resolve_length(env, ctx, style.padding.left, base_width),
            );
            let borders = effective_border_widths(style, env, ctx);
            let x = content_rect.x.to_px() - padding.left - borders.left;
            let y = content_rect.y.to_px() - padding.top - borders.top;
            let width = content_rect.width.to_px()
                + padding.left
                + padding.right
                + borders.left
                + borders.right;
            let height = content_rect.height.to_px()
                + padding.top
                + padding.bottom
                + borders.top
                + borders.bottom;
            let border_rect = FragmentRect::from_f32(x, y, width, height);
            ops.set_box_rects(node, border_rect, content_rect);
        }
    }

    let mut measure = positioned.measure;
    if fill_width && let Some(width) = max_width {
        measure.width = width;
    }
    measure
}

/// Splits word tokens that are wider than the line into per-character tokens
/// when the style allows emergency breaking (`overflow-wrap: break-word`).
#[allow(clippy::too_many_arguments)]
fn emergency_split_words(
    _flat: &[FlatNode<'_>],
    _env: &LayoutEnv<'_>,
    prepared: Vec<PreparedKind>,
    ops: &mut dyn InlineOps,
    max_width: Option<f32>,
    owner_spec: &TextSpec,
) -> Vec<PreparedKind> {
    let Some(limit) = max_width else {
        return prepared;
    };
    let first_limit =
        (limit - resolve_length(_env, owner_spec.unit_ctx, owner_spec.text_indent, limit)).max(0.0);
    let mut out = Vec::with_capacity(prepared.len());
    for kind in prepared {
        match kind {
            PreparedKind::Text {
                node,
                spec,
                text,
                width,
                is_space: false,
                ..
            } if spec.can_emergency_break() && width > first_limit && text.chars().count() > 1 => {
                for ch in text.chars() {
                    let mut buf = String::new();
                    buf.push(ch);
                    let shaped = ops.shape(&spec, &buf);
                    let char_width = if shaped.width > 0.0 {
                        shaped.width
                    } else {
                        shaped.glyphs.iter().map(|g| g.advance).sum()
                    };
                    out.push(PreparedKind::Text {
                        node,
                        spec: spec.clone(),
                        text: buf,
                        glyphs: shaped.glyphs,
                        width: char_width,
                        is_space: false,
                    });
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Lays out plain text for widget captions and table cells.
///
/// Returns the positioned text layout and its total height.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_plain_text(
    env: &LayoutEnv<'_>,
    ops: &mut dyn InlineOps,
    spec: &TextSpec,
    text: &str,
    max_width: f32,
    origin_x: f32,
    origin_y: f32,
) -> (TextLayout, f32) {
    let mut raw = Vec::new();
    let processed = tokenize_text(&mut raw, None, spec, text);
    let flat: &[FlatNode<'_>] = &[];
    let prepared = prepare_tokens(flat, env, raw, ops, max_width);
    let prepared = emergency_split_words(flat, env, prepared, ops, Some(max_width), spec);
    let lines = break_lines(&prepared, spec, env, ops, Some(max_width), origin_x);
    let positioned = position_lines(
        lines,
        spec,
        env,
        flat,
        Some(max_width),
        max_width,
        Some((origin_x, origin_y)),
        ops,
    );
    let layout = TextLayout {
        text: processed,
        lines: positioned.all_lines,
    };
    let height = positioned.measure.height;
    (layout, height)
}

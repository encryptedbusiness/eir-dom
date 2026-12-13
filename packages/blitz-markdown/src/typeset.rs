//! The chat typesetter.
//!
//! One block is one Parley layout. The style is a const set, not a cascade: the
//! transcript knows exactly which constructs exist, so no stylesheet, tree,
//! Taffy pass or `html5ever` is involved. The output is the fragment page the
//! painter already consumes.

use parley::{
    FontContext, FontFamily, FontFamilyName, FontStyle, FontWeight, GenericFamily, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};

use crate::page::{HitRegion, Page, PageBox, PageRun};
use crate::parse::{self, Block, Inline};

/// The chat palette the typesetter paints with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub foreground: [u8; 4],
    pub muted: [u8; 4],
    pub link: [u8; 4],
    pub code_background: [u8; 4],
    pub quote_bar: [u8; 4],
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        foreground: [31, 35, 40, 255],
        muted: [110, 119, 129, 255],
        link: [9, 105, 218, 255],
        code_background: [239, 241, 243, 255],
        quote_bar: [208, 215, 222, 255],
    };

    pub const DARK: Palette = Palette {
        foreground: [230, 237, 243, 255],
        muted: [139, 148, 158, 255],
        link: [88, 166, 255, 255],
        code_background: [38, 43, 50, 255],
        quote_bar: [60, 68, 77, 255],
    };
}

const SIZE: f32 = 14.0;
const CODE_SIZE: f32 = 13.0;
const LINE_HEIGHT: f32 = 1.5;
const PARAGRAPH_GAP: f32 = 6.0;
const LIST_INDENT: f32 = 16.0;
const QUOTE_BAR: f32 = 3.0;
const QUOTE_INDENT: f32 = 11.0;
const CODE_PAD: f32 = 4.0;
const INLINE_CODE_PAD: f32 = 2.0;

type Brush = [u8; 4];

/// A reusable typesetter: one font collection, one scratch layout context.
pub struct Typesetter {
    fonts: FontContext,
    layouts: LayoutContext<Brush>,
}

impl Typesetter {
    pub fn new(fonts: FontContext) -> Self {
        Self {
            fonts,
            layouts: LayoutContext::new(),
        }
    }

    /// Lay one CommonMark message out at `width`.
    pub fn typeset(&mut self, source: &str, width: f32, palette: &Palette) -> Page {
        let width = width.max(1.);
        let mut page = Page {
            width,
            height: 1.,
            ..Page::default()
        };
        let blocks = parse::parse(source);
        let mut y = 0.;
        layout_blocks(
            &mut self.fonts,
            &mut self.layouts,
            &mut page,
            &blocks,
            &mut y,
            0.,
            width,
            palette,
            0,
        );
        page.height = (y + PARAGRAPH_GAP).max(1.);
        page
    }

    pub fn typeset_json(&mut self, source: &str, width: f32, palette: &Palette) -> String {
        serde_json::to_string(&self.typeset(source, width, palette)).unwrap_or_default()
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_blocks(
    fonts: &mut FontContext,
    layouts: &mut LayoutContext<Brush>,
    page: &mut Page,
    blocks: &[Block],
    y: &mut f32,
    indent: f32,
    width: f32,
    palette: &Palette,
    depth: usize,
) {
    let width = (width - indent).max(1.);
    for block in blocks {
        match block {
            Block::Paragraph(spans) => {
                let used = layout_inline(fonts, layouts, page, spans, indent, width, *y, palette);
                *y += used + PARAGRAPH_GAP;
            }
            Block::Code(text) => {
                let x = indent;
                let inner = (width - CODE_PAD * 2.).max(1.);
                let mut code_y = *y + CODE_PAD;
                let code = Inline {
                    text: if text.is_empty() {
                        " ".to_string()
                    } else {
                        text.clone()
                    },
                    code: true,
                    ..Inline::default()
                };
                let used = layout_inline(
                    fonts,
                    layouts,
                    page,
                    &[code],
                    x + CODE_PAD,
                    inner,
                    code_y,
                    palette,
                );
                code_y = used + CODE_PAD * 2.;
                page.boxes.push(PageBox {
                    x,
                    y: *y,
                    width,
                    height: code_y,
                    background: Some(palette.code_background),
                    border: Default::default(),
                    border_color: None,
                    radius: 6.,
                    opacity: 1.,
                });
                *y += code_y + PARAGRAPH_GAP;
            }
            Block::Quote(inner) => {
                let start = *y;
                let mut inner_y = *y + PARAGRAPH_GAP;
                layout_blocks(
                    fonts,
                    layouts,
                    page,
                    inner,
                    &mut inner_y,
                    indent + QUOTE_INDENT,
                    width,
                    palette,
                    depth,
                );
                page.boxes.push(PageBox {
                    x: indent,
                    y: start,
                    width: QUOTE_BAR,
                    height: (inner_y - start - PARAGRAPH_GAP).max(1.),
                    background: Some(palette.quote_bar),
                    border: Default::default(),
                    border_color: None,
                    radius: 2.,
                    opacity: 1.,
                });
                *y = inner_y;
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                for (index, item) in items.iter().enumerate() {
                    let marker = if *ordered {
                        format!("{}.", start + index as u64)
                    } else {
                        "\u{2022}".to_string()
                    };
                    layout_inline(
                        fonts,
                        layouts,
                        page,
                        &[Inline {
                            text: marker,
                            ..Inline::default()
                        }],
                        indent,
                        LIST_INDENT,
                        *y,
                        palette,
                    );
                    let mut item_y = *y;
                    layout_blocks(
                        fonts,
                        layouts,
                        page,
                        item,
                        &mut item_y,
                        indent + LIST_INDENT,
                        width,
                        palette,
                        depth + 1,
                    );
                    *y = item_y;
                }
            }
        }
    }
}

/// Lay one inline block out and return the height it used.
#[allow(clippy::too_many_arguments)]
fn layout_inline(
    fonts: &mut FontContext,
    layouts: &mut LayoutContext<Brush>,
    page: &mut Page,
    spans: &[Inline],
    x: f32,
    width: f32,
    y: f32,
    palette: &Palette,
) -> f32 {
    let mut text = String::new();
    let mut ranges = Vec::with_capacity(spans.len());
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        ranges.push((start..text.len(), span));
    }
    if text.trim().is_empty() {
        return 0.;
    }

    let mut builder = layouts.ranged_builder(fonts, &text, 1., true);
    builder.push_default(StyleProperty::FontSize(SIZE));
    builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
        LINE_HEIGHT,
    )));
    builder.push_default(StyleProperty::FontFamily(sans()));
    builder.push_default(StyleProperty::Brush(palette.foreground));
    builder.push_default(StyleProperty::FontWeight(FontWeight::new(400.)));
    for (range, span) in &ranges {
        if span.bold {
            builder.push(
                StyleProperty::FontWeight(FontWeight::new(600.)),
                range.clone(),
            );
        }
        if span.italic {
            builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
        }
        if span.strike {
            builder.push(StyleProperty::Strikethrough(true), range.clone());
        }
        if span.code {
            builder.push(StyleProperty::FontFamily(mono()), range.clone());
            builder.push(StyleProperty::FontSize(CODE_SIZE), range.clone());
        }
        if span.link.is_some() {
            builder.push(StyleProperty::Underline(true), range.clone());
            builder.push(StyleProperty::Brush(palette.link), range.clone());
        }
    }

    let mut layout = builder.build(&text);
    layout.break_all_lines(Some(width.max(1.)));

    for line in layout.lines() {
        let mut line_item = usize::MAX;
        let mut clusters: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
        let mut cursor = 0;
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph) = item else {
                continue;
            };
            let run = glyph.run();
            if run.index() != line_item {
                line_item = run.index();
                clusters = run
                    .visual_clusters()
                    .map(|cluster| (cluster.glyphs().count(), cluster.text_range()))
                    .collect();
                cursor = 0;
            }
            let range = take_range(&clusters, &mut cursor, glyph.glyphs().count());
            let slice = text.get(range.clone()).unwrap_or_default();
            if slice.trim().is_empty() {
                continue;
            }
            let span = span_at(&ranges, range.start);
            let metrics = glyph.run().font_metrics();
            let run = PageRun {
                x: x + glyph.offset(),
                y: y + glyph.baseline() - metrics.ascent,
                width: glyph.advance(),
                height: metrics.ascent + metrics.descent,
                text: slice.to_string(),
                size: glyph.run().font_size(),
                weight: if span.bold { 600 } else { 400 },
                italic: span.italic,
                underline: span.link.is_some(),
                strike: span.strike,
                color: if span.link.is_some() {
                    palette.link
                } else if span.code {
                    palette.foreground
                } else {
                    palette.foreground
                },
                family: if span.code {
                    "JetBrains Mono".to_string()
                } else {
                    "Inter".to_string()
                },
            };
            if span.code {
                page.boxes.push(PageBox {
                    x: run.x - INLINE_CODE_PAD,
                    y: run.y - 1.,
                    width: run.width + INLINE_CODE_PAD * 2.,
                    height: run.height + 2.,
                    background: Some(palette.code_background),
                    border: Default::default(),
                    border_color: None,
                    radius: 3.,
                    opacity: 1.,
                });
            }
            if let Some(href) = &span.link {
                page.hits
                    .push(HitRegion::link(run.x, run.y, run.width, run.height, href));
            }
            page.runs.push(run);
        }
    }

    layout.height()
}

fn sans() -> FontFamily<'static> {
    FontFamily::Single(FontFamilyName::Generic(GenericFamily::SansSerif))
}

fn mono() -> FontFamily<'static> {
    FontFamily::Single(FontFamilyName::Generic(GenericFamily::Monospace))
}

fn take_range(
    clusters: &[(usize, std::ops::Range<usize>)],
    cursor: &mut usize,
    glyphs: usize,
) -> std::ops::Range<usize> {
    if glyphs == 0 {
        return 0..0;
    }
    let mut start = None;
    let mut end = 0;
    let mut taken = 0;
    while *cursor < clusters.len() {
        let (count, range) = &clusters[*cursor];
        start.get_or_insert(range.start);
        end = range.end;
        taken += count;
        *cursor += 1;
        if taken >= glyphs {
            break;
        }
    }
    start.unwrap_or(0)..end
}

fn span_at<'a>(ranges: &'a [(std::ops::Range<usize>, &'a Inline)], at: usize) -> &'a Inline {
    ranges
        .iter()
        .find(|(range, _)| range.contains(&at))
        .map(|(_, span)| *span)
        .unwrap_or(&EMPTY)
}

static EMPTY: Inline = Inline {
    text: String::new(),
    bold: false,
    italic: false,
    strike: false,
    code: false,
    link: None,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn typesetter() -> Typesetter {
        Typesetter::new(FontContext::new())
    }

    #[test]
    fn a_plain_sentence_is_one_run() {
        let page = typesetter().typeset("hello there", 300., &Palette::LIGHT);
        assert_eq!(page.runs.len(), 1);
        assert_eq!(page.runs[0].text, "hello there");
        assert!(page.height > 10.);
    }

    #[test]
    fn bold_raises_the_weight() {
        let page = typesetter().typeset("a **b** c", 300., &Palette::LIGHT);
        assert!(
            page.runs
                .iter()
                .any(|run| run.text == "b" && run.weight == 600)
        );
    }

    #[test]
    fn a_link_adds_a_hit_region() {
        let page = typesetter().typeset("[label](https://example.test/)", 300., &Palette::LIGHT);
        let hit = page.hits.first().expect("a link hit");
        assert!(
            matches!(&hit.kind, crate::page::HitKind::Link { href } if href == "https://example.test/")
        );
    }

    #[test]
    fn a_code_span_gets_a_background_box() {
        let page = typesetter().typeset("see `x` here", 300., &Palette::LIGHT);
        assert!(
            page.boxes
                .iter()
                .any(|item| item.background == Some(Palette::LIGHT.code_background))
        );
        assert!(
            page.runs
                .iter()
                .any(|run| run.text == "x" && run.family == "JetBrains Mono")
        );
    }

    #[test]
    fn a_long_sentence_wraps_and_grows() {
        let text = "word ".repeat(200);
        let page = typesetter().typeset(&text, 200., &Palette::LIGHT);
        assert!(page.height > 100.);
        assert!(page.runs.len() > 10);
    }

    #[test]
    fn a_list_indents_the_content() {
        let page = typesetter().typeset("- one\n- two", 300., &Palette::LIGHT);
        let bullet = page
            .runs
            .iter()
            .find(|run| run.text == "\u{2022}")
            .expect("a bullet");
        let content = page
            .runs
            .iter()
            .find(|run| run.text.contains("one"))
            .expect("an item");
        assert!(content.x > bullet.x);
    }
}

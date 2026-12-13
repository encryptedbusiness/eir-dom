//! One pass over pulldown-cmark events into the chat block tree.
//!
//! The subset is the composer's: emphasis, strong, strike, links, lists,
//! quotes, inline code and fenced code. Raw HTML never becomes a node; it stays
//! text, which is why the walk appends `Event::Html` instead of parsing it.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// One styled stretch of inline text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Code(String),
    Quote(Vec<Block>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
}

/// Parse CommonMark into the block tree the typesetter lays out.
pub fn parse(source: &str) -> Vec<Block> {
    let options = Options::ENABLE_STRIKETHROUGH;
    let mut walk = Walk::default();
    for event in Parser::new_ext(source, options) {
        walk.event(event);
    }
    walk.finish()
}

#[derive(Default)]
struct Walk {
    frames: Vec<Frame>,
    inline: Option<Vec<Inline>>,
    style: Style,
    code: Option<String>,
}

struct Frame {
    kind: FrameKind,
    blocks: Vec<Block>,
}

enum FrameKind {
    Root,
    Quote,
    Item,
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
}

#[derive(Default)]
struct Style {
    bold: u32,
    italic: u32,
    strike: u32,
    links: Vec<String>,
}

impl Style {
    fn push_link(&mut self, href: String) {
        self.links.push(href);
    }

    fn pop_link(&mut self) {
        self.links.pop();
    }

    fn link(&self) -> Option<String> {
        self.links.last().cloned()
    }
}

impl Walk {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(Tag::Paragraph) | Event::Start(Tag::Heading { .. }) => {
                self.inline = Some(Vec::new());
            }
            Event::End(TagEnd::Paragraph) | Event::End(TagEnd::Heading(_)) => {
                let spans = self.inline.take().unwrap_or_default();
                if !spans.is_empty() {
                    self.push_block(Block::Paragraph(spans));
                }
            }
            Event::Start(Tag::BlockQuote(_)) => self.frames.push(Frame {
                kind: FrameKind::Quote,
                blocks: Vec::new(),
            }),
            Event::End(TagEnd::BlockQuote(_)) => {
                if let Some(frame) = self.frames.pop()
                    && !frame.blocks.is_empty()
                {
                    self.push_block(Block::Quote(frame.blocks));
                }
            }
            Event::Start(Tag::List(start)) => self.frames.push(Frame {
                kind: FrameKind::List {
                    ordered: start.is_some(),
                    start: start.unwrap_or(1),
                    items: Vec::new(),
                },
                blocks: Vec::new(),
            }),
            Event::End(TagEnd::List(_)) => {
                if let Some(frame) = self.frames.pop()
                    && let FrameKind::List {
                        ordered,
                        start,
                        items,
                    } = frame.kind
                    && !items.is_empty()
                {
                    self.push_block(Block::List {
                        ordered,
                        start,
                        items,
                    });
                }
            }
            Event::Start(Tag::Item) => {
                self.frames.push(Frame {
                    kind: FrameKind::Item,
                    blocks: Vec::new(),
                });
                self.inline = Some(Vec::new());
            }
            Event::End(TagEnd::Item) => {
                if let Some(spans) = self.inline.take()
                    && !spans.is_empty()
                {
                    self.push_block(Block::Paragraph(spans));
                }
                if let Some(frame) = self.frames.pop()
                    && let Some(Frame {
                        kind: FrameKind::List { items, .. },
                        ..
                    }) = self.frames.last_mut()
                {
                    items.push(frame.blocks);
                }
            }
            Event::Start(Tag::CodeBlock(_)) => self.code = Some(String::new()),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(text) = self.code.take() {
                    self.push_block(Block::Code(text.trim_end().to_string()));
                }
            }
            Event::Start(Tag::Strong) => self.style.bold += 1,
            Event::End(TagEnd::Strong) => self.style.bold = self.style.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => self.style.italic += 1,
            Event::End(TagEnd::Emphasis) => {
                self.style.italic = self.style.italic.saturating_sub(1);
            }
            Event::Start(Tag::Strikethrough) => self.style.strike += 1,
            Event::End(TagEnd::Strikethrough) => {
                self.style.strike = self.style.strike.saturating_sub(1);
            }
            Event::Start(Tag::Link { dest_url, .. }) => self.style.push_link(dest_url.to_string()),
            Event::End(TagEnd::Link) => self.style.pop_link(),
            Event::Code(text) => {
                let mut span = self.span();
                span.code = true;
                span.text.push_str(&text);
                self.flush(span);
            }
            Event::Text(text) => {
                if let Some(code) = self.code.as_mut() {
                    code.push_str(&text);
                } else {
                    let mut span = self.span();
                    span.text.push_str(&text);
                    self.flush(span);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                let mut span = self.span();
                span.text.push(' ');
                self.flush(span);
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                let mut span = self.span();
                span.text.push_str(&text);
                self.flush(span);
            }
            _ => {}
        }
    }

    fn span(&self) -> Inline {
        Inline {
            text: String::new(),
            bold: self.style.bold > 0,
            italic: self.style.italic > 0,
            strike: self.style.strike > 0,
            code: false,
            link: self.style.link(),
        }
    }

    fn flush(&mut self, span: Inline) {
        if span.text.is_empty() {
            return;
        }
        let Some(inline) = self.inline.as_mut() else {
            return;
        };
        if let Some(last) = inline.last_mut()
            && last.bold == span.bold
            && last.italic == span.italic
            && last.strike == span.strike
            && last.code == span.code
            && last.link == span.link
        {
            last.text.push_str(&span.text);
            return;
        }
        inline.push(span);
    }

    fn push_block(&mut self, block: Block) {
        match self.frames.last_mut() {
            Some(Frame {
                kind: FrameKind::List { .. },
                ..
            }) => {}
            Some(frame) => frame.blocks.push(block),
            None => self.frames.push(Frame {
                kind: FrameKind::Root,
                blocks: vec![block],
            }),
        }
    }

    fn finish(self) -> Vec<Block> {
        self.frames
            .into_iter()
            .find(|frame| matches!(frame.kind, FrameKind::Root))
            .map(|frame| frame.blocks)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(source: &str) -> Vec<Inline> {
        match parse(source).into_iter().next() {
            Some(Block::Paragraph(spans)) => spans,
            other => panic!("expected a paragraph, got {other:?}"),
        }
    }

    #[test]
    fn a_plain_sentence_is_one_span() {
        let spans = paragraph("hello there");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, "hello there");
        assert!(!spans[0].bold);
    }

    #[test]
    fn each_marker_sets_one_flag() {
        let spans = paragraph("**b** *i* ~~s~~ `c`");
        assert!(spans.iter().any(|span| span.text == "b" && span.bold));
        assert!(spans.iter().any(|span| span.text == "i" && span.italic));
        assert!(spans.iter().any(|span| span.text == "s" && span.strike));
        assert!(spans.iter().any(|span| span.text == "c" && span.code));
    }

    #[test]
    fn a_link_carries_its_target() {
        let spans = paragraph("[label](https://example.test/)");
        let link = spans
            .iter()
            .find(|span| span.text == "label")
            .expect("a link");
        assert_eq!(link.link.as_deref(), Some("https://example.test/"));
    }

    #[test]
    fn raw_html_stays_text() {
        let spans = paragraph("<b>not bold</b>");
        let joined: String = spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(joined, "<b>not bold</b>");
        assert!(!spans.iter().any(|span| span.bold));
    }

    #[test]
    fn a_list_nests_under_its_item() {
        let blocks = parse("- one\n  - two\n");
        let Some(Block::List { items, ordered, .. }) = blocks.first() else {
            panic!("expected a list, got {blocks:?}");
        };
        assert!(!ordered);
        assert_eq!(items.len(), 1);
        assert!(
            items[0]
                .iter()
                .any(|block| matches!(block, Block::List { .. }))
        );
    }

    #[test]
    fn a_fence_is_one_code_block() {
        let blocks = parse("```\nfn main() {}\n```\n");
        assert!(matches!(&blocks[0], Block::Code(text) if text == "fn main() {}"));
    }
}

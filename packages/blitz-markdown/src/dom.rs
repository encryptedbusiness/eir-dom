//! The single-document API: markdown appended to a Blitz document.
//!
//! This is how Eir accepts markdown as nodes. The transcript never calls it;
//! it exists so a caller that already owns a document can add a message, and so
//! the typesetter has a Stylo-laid-out twin to compare against in tests.

use blitz_dom::{Attribute, DocumentMutator, NodeId, qual_name};

use crate::parse::{self, Block, Inline};

/// Append one CommonMark message as element nodes under the document root.
pub fn append_markdown(mutator: &mut DocumentMutator<'_>, source: &str) {
    let root = body_or_root(mutator);
    let blocks = parse::parse(source);
    let children = build_blocks(mutator, &blocks);
    mutator.append_children(root, &children);
}

/// Append into `<body>` when the document has one; a bare document root works
/// too, which is what the typesetter's tests and a fragment-only document use.
fn body_or_root(mutator: &DocumentMutator<'_>) -> NodeId {
    let root = mutator.doc.root_node().id;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = mutator.doc.get_node(id) else {
            continue;
        };
        if let Some(element) = node.element_data()
            && element.name.local.as_ref().eq_ignore_ascii_case("body")
        {
            return id;
        }
        stack.extend(node.children.iter().rev().copied());
    }
    root
}

fn build_blocks(mutator: &mut DocumentMutator<'_>, blocks: &[Block]) -> Vec<NodeId> {
    blocks
        .iter()
        .map(|block| build_block(mutator, block))
        .collect()
}

fn build_block(mutator: &mut DocumentMutator<'_>, block: &Block) -> NodeId {
    match block {
        Block::Paragraph(spans) => {
            let paragraph = mutator.create_element(qual_name!("p"), Vec::new());
            let children = build_inline(mutator, spans);
            mutator.append_children(paragraph, &children);
            paragraph
        }
        Block::Code(text) => {
            let pre = mutator.create_element(qual_name!("pre"), Vec::new());
            let code = mutator.create_element(qual_name!("code"), Vec::new());
            let body = mutator.create_text_node(text);
            mutator.append_children(code, &[body]);
            mutator.append_children(pre, &[code]);
            pre
        }
        Block::Quote(inner) => {
            let quote = mutator.create_element(qual_name!("blockquote"), Vec::new());
            let children = build_blocks(mutator, inner);
            mutator.append_children(quote, &children);
            quote
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let name = if *ordered {
                qual_name!("ol")
            } else {
                qual_name!("ul")
            };
            let list = mutator.create_element(name, Vec::new());
            if *ordered && *start != 1 {
                mutator.set_attribute(list, qual_name!("start"), &start.to_string());
            }
            for item in items {
                let li = mutator.create_element(qual_name!("li"), Vec::new());
                let children = build_blocks(mutator, item);
                mutator.append_children(li, &children);
                mutator.append_children(list, &[li]);
            }
            list
        }
    }
}

fn build_inline(mutator: &mut DocumentMutator<'_>, spans: &[Inline]) -> Vec<NodeId> {
    spans.iter().map(|span| build_span(mutator, span)).collect()
}

fn build_span(mutator: &mut DocumentMutator<'_>, span: &Inline) -> NodeId {
    let text = mutator.create_text_node(&span.text);
    let mut node = text;
    if span.code {
        node = wrap(mutator, qual_name!("code"), node);
    }
    if span.bold {
        node = wrap(mutator, qual_name!("strong"), node);
    }
    if span.italic {
        node = wrap(mutator, qual_name!("em"), node);
    }
    if span.strike {
        node = wrap(mutator, qual_name!("s"), node);
    }
    if let Some(href) = span.link.as_deref().filter(|href| allowed(href)) {
        let anchor = mutator.create_element(
            qual_name!("a"),
            vec![Attribute {
                name: qual_name!("href"),
                value: href.to_string(),
            }],
        );
        mutator.append_children(anchor, &[node]);
        node = anchor;
    }
    node
}

fn wrap(mutator: &mut DocumentMutator<'_>, name: blitz_dom::QualName, child: NodeId) -> NodeId {
    let element = mutator.create_element(name, Vec::new());
    mutator.append_children(element, &[child]);
    element
}

/// The chat link policy: web and mail only. Anything else stays text.
fn allowed(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::{BaseDocument, DocumentConfig};

    fn document() -> BaseDocument {
        BaseDocument::new(DocumentConfig::default())
    }

    fn tag(doc: &BaseDocument, id: NodeId) -> Option<String> {
        doc.get_node(id).and_then(|node| {
            node.element_data()
                .map(|element| element.name.local.to_string())
        })
    }

    #[test]
    fn markdown_appends_paragraph_nodes() {
        let mut doc = document();
        {
            let mut mutator = DocumentMutator::new(&mut doc);
            append_markdown(&mut mutator, "hello **world**");
        }
        let root = doc.root_node();
        assert!(!root.children.is_empty());
        assert_eq!(tag(&doc, root.children[0]), Some("p".to_string()));
    }

    #[test]
    fn an_unsafe_link_stays_text() {
        let mut doc = document();
        {
            let mut mutator = DocumentMutator::new(&mut doc);
            append_markdown(&mut mutator, "[x](javascript:alert(1))");
        }
        let paragraph = doc.root_node().children[0];
        assert_eq!(tag(&doc, paragraph), Some("p".to_string()));
        let child = doc.get_node(paragraph).expect("a paragraph").children[0];
        assert_eq!(tag(&doc, child), None, "a javascript link is not an anchor");
    }
}

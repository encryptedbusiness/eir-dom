//! HTML parsing into a small arena tree used by the compiler.

use html5ever::driver::ParseOpts;
use html5ever::{parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

use crate::model::Direction;

/// One node in the compiler's HTML tree.
#[derive(Debug)]
pub(crate) struct DomNode {
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
    pub(crate) kind: DomKind,
    pub(crate) attrs: Vec<(String, String)>,
}

#[derive(Debug)]
pub(crate) enum DomKind {
    Document,
    Element(String),
    Text(String),
    ShadowPlaceholder,
}

/// The parsed HTML document.
#[derive(Debug)]
pub(crate) struct Dom {
    pub(crate) nodes: Vec<DomNode>,
    pub(crate) root: usize,
    pub(crate) html: Option<usize>,
    pub(crate) head: Option<usize>,
    pub(crate) body: Option<usize>,
    pub(crate) styles: Vec<String>,
    pub(crate) title: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) direction: Direction,
}

impl Dom {
    pub(crate) fn parse(html: &str) -> Self {
        let parsed = parse_document(RcDom::default(), ParseOpts::default()).one(html);
        let mut dom = Self {
            nodes: Vec::new(),
            root: 0,
            html: None,
            head: None,
            body: None,
            styles: Vec::new(),
            title: None,
            language: None,
            direction: Direction::Ltr,
        };
        let root = dom.push_handle(&parsed.document, None);
        dom.root = root;
        dom.index();
        dom.collect_metadata();
        dom
    }

    fn push_handle(&mut self, handle: &Handle, parent: Option<usize>) -> usize {
        let (kind, attrs) = match &handle.data {
            NodeData::Document => (DomKind::Document, Vec::new()),
            NodeData::Element { name, attrs, .. } => (
                DomKind::Element(name.local.to_string()),
                attrs
                    .borrow()
                    .iter()
                    .map(|attr| (attr.name.local.to_string(), attr.value.to_string()))
                    .collect(),
            ),
            NodeData::Text { contents } => {
                (DomKind::Text(contents.borrow().to_string()), Vec::new())
            }
            _ => (DomKind::ShadowPlaceholder, Vec::new()),
        };
        let index = self.nodes.len();
        self.nodes.push(DomNode {
            parent,
            children: Vec::new(),
            kind,
            attrs,
        });
        if !matches!(self.nodes[index].kind, DomKind::ShadowPlaceholder) {
            for child in handle.children.borrow().iter() {
                let child_index = self.push_handle(child, Some(index));
                self.nodes[index].children.push(child_index);
            }
        }
        index
    }

    fn index(&mut self) {
        let mut stack = vec![self.root];
        while let Some(index) = stack.pop() {
            if let DomKind::Element(tag) = &self.nodes[index].kind {
                match tag.as_str() {
                    "html" => self.html = Some(index),
                    "head" => self.head = Some(index),
                    "body" => self.body = Some(index),
                    _ => {}
                }
            }
            for child in &self.nodes[index].children {
                stack.push(*child);
            }
        }
        if self.html.is_none() {
            self.html = Some(self.root);
        }
    }

    fn collect_metadata(&mut self) {
        if let Some(html) = self.html {
            self.language = self.attr(html, "lang").map(str::to_string);
            self.direction = match self
                .attr(html, "dir")
                .map(|value| value.to_ascii_lowercase())
                .as_deref()
            {
                Some("rtl") => Direction::Rtl,
                _ => Direction::Ltr,
            };
            let mut stack = vec![html];
            while let Some(index) = stack.pop() {
                if let DomKind::Element(tag) = &self.nodes[index].kind {
                    match tag.as_str() {
                        "title" => {
                            if self.title.is_none() {
                                let text = self.text_content(index);
                                if !text.trim().is_empty() {
                                    self.title = Some(text.trim().to_string());
                                }
                            }
                        }
                        "style" => {
                            let text = self.text_content(index);
                            if !text.trim().is_empty() {
                                self.styles.push(text);
                            }
                        }
                        _ => {}
                    }
                }
                for child in self.nodes[index].children.iter().rev() {
                    stack.push(*child);
                }
            }
        }
        if self.body.is_none() {
            self.body = Some(self.root);
        }
    }

    pub(crate) fn tag(&self, index: usize) -> Option<&str> {
        match &self.nodes[index].kind {
            DomKind::Element(tag) => Some(tag),
            _ => None,
        }
    }

    pub(crate) fn attr(&self, index: usize, name: &str) -> Option<&str> {
        self.nodes[index]
            .attrs
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn has_attr(&self, index: usize, name: &str) -> bool {
        self.attr(index, name).is_some()
    }

    pub(crate) fn text_content(&self, index: usize) -> String {
        let mut out = String::new();
        let mut stack = vec![index];
        while let Some(index) = stack.pop() {
            match &self.nodes[index].kind {
                DomKind::Text(text) => out.push_str(text),
                _ => {
                    for child in self.nodes[index].children.iter().rev() {
                        stack.push(*child);
                    }
                }
            }
        }
        out
    }

    pub(crate) fn element_children(&self, index: usize) -> Vec<usize> {
        self.nodes[index]
            .children
            .iter()
            .copied()
            .filter(|child| matches!(self.nodes[*child].kind, DomKind::Element(_)))
            .collect()
    }

    pub(crate) fn previous_element_sibling(&self, index: usize) -> Option<usize> {
        let parent = self.nodes[index].parent?;
        let siblings = &self.nodes[parent].children;
        let position = siblings.iter().position(|child| *child == index)?;
        siblings[..position]
            .iter()
            .rev()
            .copied()
            .find(|child| matches!(self.nodes[*child].kind, DomKind::Element(_)))
    }

    pub(crate) fn is_root(&self, index: usize) -> bool {
        Some(index) == self.html
    }

    pub(crate) fn parent_element(&self, index: usize) -> Option<usize> {
        let mut parent = self.nodes[index].parent;
        while let Some(index) = parent {
            if matches!(self.nodes[index].kind, DomKind::Element(_)) {
                return Some(index);
            }
            parent = self.nodes[index].parent;
        }
        None
    }

    pub(crate) fn lang(&self, index: usize) -> Option<String> {
        let mut current = Some(index);
        while let Some(index) = current {
            if let Some(lang) = self.attr(index, "lang") {
                return Some(lang.to_string());
            }
            current = self.nodes[index].parent;
        }
        None
    }

    pub(crate) fn classes(&self, index: usize) -> Vec<&str> {
        self.attr(index, "class")
            .map(|value| value.split_ascii_whitespace().collect())
            .unwrap_or_default()
    }
}

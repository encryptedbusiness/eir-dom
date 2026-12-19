//! CSS selector parsing, specificity, and matching against the compiler DOM.
//!
//! Supported selectors cover the content contract: type/universal, class, ID,
//! attribute selectors, structural pseudo-classes, `:not()`/`:is()`/`:where()`,
//! and the four CSS combinators. Dynamic pseudo-classes (`:hover`, `:focus`,
//! `:active`, ...) are runtime state owned by the client and never match during
//! compilation.

use super::dom::Dom;
use super::values::{Tok, split_commas};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Specificity {
    pub(crate) ids: u32,
    pub(crate) classes: u32,
    pub(crate) tags: u32,
}

impl Specificity {
    fn add(self, other: Self) -> Self {
        Self {
            ids: self.ids + other.ids,
            classes: self.classes + other.classes,
            tags: self.tags + other.tags,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
    Adjacent,
    GeneralSibling,
}

#[derive(Debug, Clone)]
pub(crate) struct Selector {
    compounds: Vec<Compound>,
    combinators: Vec<Combinator>,
    specificity: Specificity,
    supported: bool,
}

#[derive(Debug, Clone)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<AttributeSelector>,
    pseudos: Vec<Pseudo>,
    pseudo_element: bool,
}

#[derive(Debug, Clone)]
enum AttributeSelector {
    Exists(String),
    Equals(String, String, bool),
    Includes(String, String, bool),
    DashMatch(String, String, bool),
    Prefix(String, String, bool),
    Suffix(String, String, bool),
    Substring(String, String, bool),
}

#[derive(Debug, Clone)]
enum Pseudo {
    Root,
    Empty,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthChild(i32, i32, bool),
    NthOfType(i32, i32, bool),
    Not(Vec<Selector>),
    Is(Vec<Selector>),
    Where(Vec<Selector>),
    Link,
    AnyLink,
    Disabled,
    Enabled,
    Checked,
    Required,
    Optional,
    ReadOnly,
    ReadWrite,
    Lang(String),
    Dir(String),
    Dynamic,
    Unsupported,
}

impl Selector {
    pub(crate) fn specificity(&self) -> Specificity {
        self.specificity
    }

    pub(crate) fn is_supported(&self) -> bool {
        self.supported
    }

    pub(crate) fn matches(&self, dom: &Dom, node: usize) -> bool {
        if !self.supported {
            return false;
        }
        self.matches_part(dom, node, self.compounds.len() - 1)
    }

    fn matches_part(&self, dom: &Dom, node: usize, part: usize) -> bool {
        if dom.tag(node).is_none() {
            return false;
        }
        if !self.compounds[part].matches(dom, node) {
            return false;
        }
        if part == 0 {
            return true;
        }
        match self.combinators[part - 1] {
            Combinator::Child => dom
                .parent_element(node)
                .is_some_and(|parent| self.matches_part(dom, parent, part - 1)),
            Combinator::Descendant => {
                let mut current = dom.parent_element(node);
                while let Some(ancestor) = current {
                    if self.matches_part(dom, ancestor, part - 1) {
                        return true;
                    }
                    current = dom.parent_element(ancestor);
                }
                false
            }
            Combinator::Adjacent => dom
                .previous_element_sibling(node)
                .is_some_and(|sibling| self.matches_part(dom, sibling, part - 1)),
            Combinator::GeneralSibling => {
                let mut current = dom.previous_element_sibling(node);
                while let Some(sibling) = current {
                    if self.matches_part(dom, sibling, part - 1) {
                        return true;
                    }
                    current = dom.previous_element_sibling(sibling);
                }
                false
            }
        }
    }
}

impl Compound {
    fn matches(&self, dom: &Dom, node: usize) -> bool {
        if self.pseudo_element {
            return false;
        }
        if let Some(tag) = &self.tag
            && !dom
                .tag(node)
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(tag))
        {
            return false;
        }
        if let Some(id) = &self.id
            && dom.attr(node, "id") != Some(id.as_str())
        {
            return false;
        }
        if !self.classes.is_empty() {
            let classes = dom.classes(node);
            if !self
                .classes
                .iter()
                .all(|class| classes.iter().any(|candidate| candidate == class))
            {
                return false;
            }
        }
        if !self.attrs.iter().all(|attr| attr.matches(dom, node)) {
            return false;
        }
        self.pseudos.iter().all(|pseudo| pseudo.matches(dom, node))
    }
}

impl AttributeSelector {
    fn matches(&self, dom: &Dom, node: usize) -> bool {
        match self {
            Self::Exists(name) => dom.has_attr(node, name),
            Self::Equals(name, value, insensitive) => dom
                .attr(node, name)
                .is_some_and(|candidate| compare(candidate, value, *insensitive)),
            Self::Includes(name, value, insensitive) => {
                dom.attr(node, name).is_some_and(|candidate| {
                    candidate
                        .split_ascii_whitespace()
                        .any(|word| compare(word, value, *insensitive))
                })
            }
            Self::DashMatch(name, value, insensitive) => {
                dom.attr(node, name).is_some_and(|candidate| {
                    compare(candidate, value, *insensitive)
                        || (candidate.len() > value.len()
                            && candidate.as_bytes().get(value.len()) == Some(&b'-')
                            && compare(&candidate[..value.len()], value, *insensitive))
                })
            }
            Self::Prefix(name, value, insensitive) => {
                dom.attr(node, name).is_some_and(|candidate| {
                    candidate.len() >= value.len()
                        && compare(&candidate[..value.len()], value, *insensitive)
                })
            }
            Self::Suffix(name, value, insensitive) => {
                dom.attr(node, name).is_some_and(|candidate| {
                    candidate.len() >= value.len()
                        && compare(
                            &candidate[candidate.len() - value.len()..],
                            value,
                            *insensitive,
                        )
                })
            }
            Self::Substring(name, value, insensitive) => {
                dom.attr(node, name).is_some_and(|candidate| {
                    if *insensitive {
                        candidate
                            .to_ascii_lowercase()
                            .contains(&value.to_ascii_lowercase())
                    } else {
                        candidate.contains(value)
                    }
                })
            }
        }
    }
}

fn compare(left: &str, right: &str, insensitive: bool) -> bool {
    if insensitive {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

impl Pseudo {
    fn matches(&self, dom: &Dom, node: usize) -> bool {
        match self {
            Self::Root => dom.is_root(node),
            Self::Empty => {
                dom.nodes[node]
                    .children
                    .iter()
                    .all(|child| match &dom.nodes[*child].kind {
                        super::dom::DomKind::Element(_) => false,
                        super::dom::DomKind::Text(text) => text.is_empty(),
                        _ => true,
                    })
            }
            Self::FirstChild => {
                sibling_index(dom, node).is_some_and(|(index, count)| index == 0 && count > 0)
            }
            Self::LastChild => sibling_index(dom, node)
                .is_some_and(|(index, count)| index + 1 == count && count > 0),
            Self::OnlyChild => sibling_index(dom, node).is_some_and(|(_, count)| count == 1),
            Self::FirstOfType => type_index(dom, node).is_some_and(|(index, _)| index == 0),
            Self::LastOfType => {
                type_index(dom, node).is_some_and(|(index, count)| index + 1 == count)
            }
            Self::OnlyOfType => type_index(dom, node).is_some_and(|(_, count)| count == 1),
            Self::NthChild(a, b, from_end) => {
                sibling_index(dom, node).is_some_and(|(index, count)| {
                    let position = if *from_end { count - 1 - index } else { index } as i32;
                    nth_matches(*a, *b, position)
                })
            }
            Self::NthOfType(a, b, from_end) => {
                type_index(dom, node).is_some_and(|(index, count)| {
                    let position = if *from_end { count - 1 - index } else { index } as i32;
                    nth_matches(*a, *b, position)
                })
            }
            Self::Not(selectors) => !selectors.iter().any(|selector| selector.matches(dom, node)),
            Self::Is(selectors) | Self::Where(selectors) => {
                selectors.iter().any(|selector| selector.matches(dom, node))
            }
            Self::Link | Self::AnyLink => dom.tag(node).is_some_and(|tag| {
                matches!(tag, "a" | "area" | "link") && dom.has_attr(node, "href")
            }),
            Self::Disabled => is_form_control(dom, node) && dom.has_attr(node, "disabled"),
            Self::Enabled => is_form_control(dom, node) && !dom.has_attr(node, "disabled"),
            Self::Checked => {
                (dom.tag(node) == Some("input") && dom.has_attr(node, "checked"))
                    || (dom.tag(node) == Some("option") && dom.has_attr(node, "selected"))
            }
            Self::Required => is_form_control(dom, node) && dom.has_attr(node, "required"),
            Self::Optional => is_form_control(dom, node) && !dom.has_attr(node, "required"),
            Self::ReadOnly => {
                !matches!(dom.tag(node), Some("input" | "textarea"))
                    || dom.has_attr(node, "readonly")
                    || dom.has_attr(node, "disabled")
            }
            Self::ReadWrite => {
                matches!(dom.tag(node), Some("input" | "textarea"))
                    && !dom.has_attr(node, "readonly")
                    && !dom.has_attr(node, "disabled")
            }
            Self::Lang(expected) => dom.lang(node).is_some_and(|lang| {
                let lang = lang.to_ascii_lowercase();
                let expected = expected.to_ascii_lowercase();
                lang == expected || lang.starts_with(&format!("{expected}-"))
            }),
            Self::Dir(expected) => {
                let mut current = Some(node);
                while let Some(index) = current {
                    if let Some(dir) = dom.attr(index, "dir") {
                        return dir.eq_ignore_ascii_case(expected);
                    }
                    current = dom.nodes[index].parent;
                }
                expected.eq_ignore_ascii_case("ltr")
            }
            Self::Dynamic | Self::Unsupported => false,
        }
    }
}

fn is_form_control(dom: &Dom, node: usize) -> bool {
    dom.tag(node).is_some_and(|tag| {
        matches!(
            tag,
            "button" | "input" | "select" | "textarea" | "option" | "optgroup" | "fieldset"
        )
    })
}

fn sibling_index(dom: &Dom, node: usize) -> Option<(usize, usize)> {
    let parent = dom.nodes[node].parent?;
    let siblings = dom.element_children(parent);
    let index = siblings.iter().position(|sibling| *sibling == node)?;
    Some((index, siblings.len()))
}

fn type_index(dom: &Dom, node: usize) -> Option<(usize, usize)> {
    let parent = dom.nodes[node].parent?;
    let tag = dom.tag(node)?;
    let siblings: Vec<usize> = dom
        .element_children(parent)
        .into_iter()
        .filter(|sibling| {
            dom.tag(*sibling)
                .is_some_and(|other| other.eq_ignore_ascii_case(tag))
        })
        .collect();
    let index = siblings.iter().position(|sibling| *sibling == node)?;
    Some((index, siblings.len()))
}

fn nth_matches(a: i32, b: i32, position: i32) -> bool {
    if a == 0 {
        position == b
    } else {
        position >= b && (position - b) % a == 0 && (position - b) / a >= 0
    }
}

/// Parses a selector list from CSS prelude tokens.
pub(crate) fn parse_selector_list(tokens: &[Tok]) -> Option<Vec<Selector>> {
    let mut selectors = Vec::new();
    for part in split_commas(tokens) {
        let mut parser = SelectorParser {
            tokens: &part,
            pos: 0,
        };
        selectors.push(parser.parse_selector()?);
        parser.skip_trivia();
        if parser.pos < parser.tokens.len() {
            return None;
        }
    }
    if selectors.is_empty() {
        None
    } else {
        Some(selectors)
    }
}

struct SelectorParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl SelectorParser<'_> {
    fn skip_trivia(&mut self) -> bool {
        let start = self.pos;
        while self
            .tokens
            .get(self.pos)
            .is_some_and(|token| token.is_trivia())
        {
            self.pos += 1;
        }
        self.pos != start
    }

    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Tok> {
        let token = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(token)
    }

    fn parse_selector(&mut self) -> Option<Selector> {
        self.skip_trivia();
        let mut compounds = Vec::new();
        let mut combinators = Vec::new();
        let mut specificity = Specificity::default();
        let mut supported = true;

        let first = self.parse_compound()?;
        supported &= first.supported;
        specificity = specificity.add(first.specificity);
        compounds.push(first.compound);

        loop {
            let had_whitespace = self.skip_trivia();
            let Some(token) = self.peek() else {
                break;
            };
            if matches!(token, Tok::Comma) {
                break;
            }
            let combinator = match token {
                Tok::Delim('>') => {
                    self.pos += 1;
                    self.skip_trivia();
                    Combinator::Child
                }
                Tok::Delim('+') => {
                    self.pos += 1;
                    self.skip_trivia();
                    Combinator::Adjacent
                }
                Tok::Delim('~') => {
                    self.pos += 1;
                    self.skip_trivia();
                    Combinator::GeneralSibling
                }
                _ if had_whitespace => Combinator::Descendant,
                _ => return None,
            };
            let compound = self.parse_compound()?;
            supported &= compound.supported;
            specificity = specificity.add(compound.specificity);
            combinators.push(combinator);
            compounds.push(compound.compound);
        }

        Some(Selector {
            compounds,
            combinators,
            specificity,
            supported,
        })
    }

    fn parse_compound(&mut self) -> Option<ParsedCompound> {
        let mut compound = Compound {
            tag: None,
            id: None,
            classes: Vec::new(),
            attrs: Vec::new(),
            pseudos: Vec::new(),
            pseudo_element: false,
        };
        let mut specificity = Specificity::default();
        let mut supported = true;
        let mut parsed_any = false;
        let mut expect_type = true;

        while let Some(token) = self.peek() {
            match token {
                Tok::Whitespace | Tok::Comment => break,
                Tok::Ident(name) if expect_type => {
                    let name = name.clone();
                    self.pos += 1;
                    compound.tag = Some(name);
                    specificity.tags += 1;
                    parsed_any = true;
                    expect_type = false;
                }
                Tok::Delim('*') if expect_type => {
                    self.pos += 1;
                    parsed_any = true;
                    expect_type = false;
                }
                Tok::Hash(value) => {
                    let value = value.clone();
                    self.pos += 1;
                    if compound.id.is_none() {
                        compound.id = Some(value);
                        specificity.ids += 1;
                    }
                    parsed_any = true;
                    expect_type = false;
                }
                Tok::Delim('.') => {
                    self.pos += 1;
                    let Tok::Ident(name) = self.next()? else {
                        return None;
                    };
                    compound.classes.push(name.clone());
                    specificity.classes += 1;
                    parsed_any = true;
                    expect_type = false;
                }
                Tok::Square(tokens) => {
                    let tokens = tokens.clone();
                    self.pos += 1;
                    compound.attrs.push(parse_attribute(&tokens)?);
                    specificity.classes += 1;
                    parsed_any = true;
                    expect_type = false;
                }
                Tok::Colon => {
                    self.pos += 1;
                    let double_colon = matches!(self.peek(), Some(Tok::Colon));
                    if double_colon {
                        self.pos += 1;
                        compound.pseudo_element = true;
                        supported = false;
                        specificity.tags += 1;
                    }
                    match self.next()? {
                        Tok::Ident(name) => {
                            let name = name.to_ascii_lowercase();
                            let pseudo = parse_pseudo(&name)?;
                            if !double_colon {
                                specificity = specificity.add(pseudo.specificity());
                                if matches!(
                                    pseudo,
                                    ParsedPseudo::Pseudo(Pseudo::Dynamic | Pseudo::Unsupported)
                                ) {
                                    supported = false;
                                }
                                compound.pseudos.push(pseudo.into_pseudo());
                            }
                        }
                        Tok::Function(name, args) => {
                            let name = name.to_ascii_lowercase();
                            let args = args.clone();
                            let parsed = parse_functional_pseudo(&name, &args)?;
                            if !double_colon {
                                specificity = specificity.add(parsed.specificity);
                                if parsed.unsupported {
                                    supported = false;
                                }
                                compound.pseudos.push(parsed.pseudo);
                            }
                        }
                        _ => return None,
                    }
                    parsed_any = true;
                    expect_type = false;
                }
                _ => break,
            }
        }

        if !parsed_any {
            return None;
        }
        Some(ParsedCompound {
            compound,
            specificity,
            supported,
        })
    }
}

struct ParsedCompound {
    compound: Compound,
    specificity: Specificity,
    supported: bool,
}

enum ParsedPseudo {
    Pseudo(Pseudo),
}

impl ParsedPseudo {
    fn specificity(&self) -> Specificity {
        let ParsedPseudo::Pseudo(pseudo) = self;
        match pseudo {
            Pseudo::Not(selectors) | Pseudo::Is(selectors) | Pseudo::Where(selectors) => {
                if matches!(pseudo, Pseudo::Where(_)) {
                    Specificity::default()
                } else {
                    selectors
                        .iter()
                        .map(Selector::specificity)
                        .max()
                        .unwrap_or_default()
                }
            }
            _ => Specificity {
                ids: 0,
                classes: 1,
                tags: 0,
            },
        }
    }

    fn into_pseudo(self) -> Pseudo {
        let ParsedPseudo::Pseudo(pseudo) = self;
        pseudo
    }
}

fn parse_pseudo(name: &str) -> Option<ParsedPseudo> {
    let pseudo = match name {
        "root" => Pseudo::Root,
        "empty" => Pseudo::Empty,
        "first-child" => Pseudo::FirstChild,
        "last-child" => Pseudo::LastChild,
        "only-child" => Pseudo::OnlyChild,
        "first-of-type" => Pseudo::FirstOfType,
        "last-of-type" => Pseudo::LastOfType,
        "only-of-type" => Pseudo::OnlyOfType,
        "link" => Pseudo::Link,
        "any-link" => Pseudo::AnyLink,
        "disabled" => Pseudo::Disabled,
        "enabled" => Pseudo::Enabled,
        "checked" => Pseudo::Checked,
        "required" => Pseudo::Required,
        "optional" => Pseudo::Optional,
        "read-only" => Pseudo::ReadOnly,
        "read-write" => Pseudo::ReadWrite,
        "hover" | "focus" | "active" | "focus-visible" | "focus-within" | "visited" | "target"
        | "placeholder-shown" | "default" | "indeterminate" | "valid" | "invalid" | "in-range"
        | "out-of-range" | "autofill" | "user-invalid" | "user-valid" | "fullscreen" | "modal"
        | "popover-open" => Pseudo::Dynamic,
        _ => return None,
    };
    Some(ParsedPseudo::Pseudo(pseudo))
}

struct ParsedFunctionalPseudo {
    pseudo: Pseudo,
    specificity: Specificity,
    unsupported: bool,
}

fn parse_functional_pseudo(name: &str, args: &[Tok]) -> Option<ParsedFunctionalPseudo> {
    let significant: Vec<&Tok> = args.iter().filter(|token| !token.is_trivia()).collect();
    match name {
        "not" | "is" | "where" => {
            let selectors = parse_selector_list(args)?;
            let specificity = if name == "where" {
                Specificity::default()
            } else {
                selectors
                    .iter()
                    .map(Selector::specificity)
                    .max()
                    .unwrap_or_default()
            };
            let pseudo = match name {
                "not" => Pseudo::Not(selectors),
                "is" => Pseudo::Is(selectors),
                _ => Pseudo::Where(selectors),
            };
            Some(ParsedFunctionalPseudo {
                pseudo,
                specificity,
                unsupported: false,
            })
        }
        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
            let (a, b) = parse_an_plus_b(&significant)?;
            let from_end = matches!(name, "nth-last-child" | "nth-last-of-type");
            let of_type = matches!(name, "nth-of-type" | "nth-last-of-type");
            let pseudo = match (of_type, from_end) {
                (false, false) => Pseudo::NthChild(a, b, false),
                (false, true) => Pseudo::NthChild(a, b, true),
                (true, false) => Pseudo::NthOfType(a, b, false),
                (true, true) => Pseudo::NthOfType(a, b, true),
            };
            Some(ParsedFunctionalPseudo {
                pseudo,
                specificity: Specificity {
                    ids: 0,
                    classes: 1,
                    tags: 0,
                },
                unsupported: false,
            })
        }
        "lang" => {
            let value = match significant.as_slice() {
                [Tok::Ident(value)] | [Tok::Str(value)] => (*value).clone(),
                _ => return None,
            };
            Some(ParsedFunctionalPseudo {
                pseudo: Pseudo::Lang(value),
                specificity: Specificity {
                    ids: 0,
                    classes: 1,
                    tags: 0,
                },
                unsupported: false,
            })
        }
        "dir" => {
            let value = match significant.as_slice() {
                [Tok::Ident(value)] => (*value).clone(),
                _ => return None,
            };
            Some(ParsedFunctionalPseudo {
                pseudo: Pseudo::Dir(value),
                specificity: Specificity {
                    ids: 0,
                    classes: 1,
                    tags: 0,
                },
                unsupported: false,
            })
        }
        "has" => Some(ParsedFunctionalPseudo {
            pseudo: Pseudo::Unsupported,
            specificity: Specificity::default(),
            unsupported: true,
        }),
        _ => Some(ParsedFunctionalPseudo {
            pseudo: Pseudo::Unsupported,
            specificity: Specificity {
                ids: 0,
                classes: 1,
                tags: 0,
            },
            unsupported: true,
        }),
    }
}

fn parse_an_plus_b(tokens: &[&Tok]) -> Option<(i32, i32)> {
    if tokens.len() == 1 {
        if let Tok::Ident(name) = tokens[0] {
            return match name.to_ascii_lowercase().as_str() {
                "odd" => Some((2, 1)),
                "even" => Some((2, 0)),
                _ => parse_n_form(name),
            };
        }
        if let Tok::Number(value) = tokens[0] {
            return Some((0, *value as i32));
        }
        if let Tok::Dimension(value, unit) = tokens[0]
            && unit.eq_ignore_ascii_case("n")
        {
            return Some((*value as i32, 0));
        }
    }
    // `n + 1`, `2n - 1`, etc.
    let (a, mut pos) = match tokens.first()? {
        Tok::Ident(name) => {
            if name.eq_ignore_ascii_case("n") {
                (1, 1)
            } else if name.eq_ignore_ascii_case("-n") {
                (-1, 1)
            } else {
                return None;
            }
        }
        Tok::Dimension(value, unit) if unit.eq_ignore_ascii_case("n") => (*value as i32, 1),
        _ => return None,
    };
    let mut b = 0;
    while pos < tokens.len() {
        match tokens[pos] {
            Tok::Number(value) => {
                b = *value as i32;
                pos += 1;
            }
            Tok::Delim('+') => {
                pos += 1;
                if let Some(Tok::Number(value)) = tokens.get(pos) {
                    b = *value as i32;
                    pos += 1;
                } else {
                    return None;
                }
            }
            Tok::Delim('-') => {
                pos += 1;
                if let Some(Tok::Number(value)) = tokens.get(pos) {
                    b = -*value as i32;
                    pos += 1;
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some((a, b))
}

fn parse_n_form(name: &str) -> Option<(i32, i32)> {
    let name = name.to_ascii_lowercase();
    if name == "n" {
        Some((1, 0))
    } else if name == "-n" {
        Some((-1, 0))
    } else if let Some((left, right)) = name.split_once('+') {
        let a = match left {
            "" | "n" => 1,
            "-n" => -1,
            _ => left.strip_suffix('n')?.parse().ok()?,
        };
        let b = right.parse().ok()?;
        Some((a, b))
    } else if let Some((left, right)) = name.rsplit_once('-') {
        if left.is_empty() {
            return None;
        }
        let a = match left {
            "n" => 1,
            _ => left.strip_suffix('n')?.parse().ok()?,
        };
        let b = -right.parse::<i32>().ok()?;
        Some((a, b))
    } else {
        None
    }
}

fn parse_attribute(tokens: &[Tok]) -> Option<AttributeSelector> {
    let tokens: Vec<&Tok> = tokens.iter().filter(|token| !token.is_trivia()).collect();
    let name = match tokens.first()? {
        Tok::Ident(name) => (*name).to_ascii_lowercase(),
        _ => return None,
    };
    if tokens.len() == 1 {
        return Some(AttributeSelector::Exists(name));
    }
    let (kind, pos) = match tokens[1] {
        Tok::Delim('=') => (0, 2),
        Tok::IncludeMatch => (1, 2),
        Tok::DashMatch => (2, 2),
        Tok::PrefixMatch => (3, 2),
        Tok::SuffixMatch => (4, 2),
        Tok::SubstringMatch => (5, 2),
        _ => return None,
    };
    let value = match tokens.get(pos)? {
        Tok::Ident(value) | Tok::Str(value) => (*value).clone(),
        _ => return None,
    };
    let mut pos = pos + 1;
    let mut insensitive = false;
    if let Some(Tok::Ident(flag)) = tokens.get(pos) {
        if flag.eq_ignore_ascii_case("i") {
            insensitive = true;
            pos += 1;
        } else if flag.eq_ignore_ascii_case("s") {
            pos += 1;
        }
    }
    if pos != tokens.len() {
        return None;
    }
    Some(match kind {
        0 => AttributeSelector::Equals(name, value, insensitive),
        1 => AttributeSelector::Includes(name, value, insensitive),
        2 => AttributeSelector::DashMatch(name, value, insensitive),
        3 => AttributeSelector::Prefix(name, value, insensitive),
        4 => AttributeSelector::Suffix(name, value, insensitive),
        _ => AttributeSelector::Substring(name, value, insensitive),
    })
}

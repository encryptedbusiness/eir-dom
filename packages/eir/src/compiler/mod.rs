//! HTML/CSS to EIR compiler (Phase 2).
//!
//! The compiler owns HTML parsing, the CSS cascade, media/container query
//! compilation, shorthand expansion, unit conversion, and resolution of styles
//! into the immutable EIR document. It never fetches resources: hosts supply
//! image intrinsic sizes and font availability through [`CompileHost`].

mod css;
mod dom;
mod properties;
mod selector;
mod values;

use std::collections::BTreeMap;
use std::fmt;

use crate::error::ValidationError;
use crate::model::{
    Accessibility, Condition, ConditionalStyle, Control, ControlKind, ControlOption,
    CustomFallback, CustomWidget, Dimension, DocumentMetadata, EirDocument, ElementNode, Fixed256,
    GALLERY_SCHEMA_VERSION, GALLERY_TYPE_ID, GalleryItem, ImageNode, Interaction, Length, Node,
    NodeKind, NodeMeta, TABLE_SCHEMA_VERSION, TABLE_TYPE_ID, TableCell, TableColumn, TableRow,
    TextAlign, WidgetPayload,
};

use css::{Origin, StyleRule, combined_condition, parse_declaration_list, parse_stylesheet};
use dom::{Dom, DomKind};
use properties::{ComputedStyle, PropertyEntry, apply_entry};

/// Default user-agent stylesheet applied before author CSS. It covers the
/// structural HTML elements in the Encryb content contract.
pub const USER_AGENT_CSS: &str = r#"
html, body, div, p, section, article, header, footer, main, nav, aside,
h1, h2, h3, h4, h5, h6, ul, ol, li, blockquote, pre, figure, figcaption,
hr, form, fieldset, legend, table, thead, tbody, tfoot, tr, td, th, caption,
dl, dt, dd, details, summary, address, center, dialog { display: block; }
head, title, style, script, link, meta, template, base { display: none; }
[hidden] { display: none; }
input[type=hidden] { display: none; }
span, a, em, strong, b, i, small, code, label, abbr, cite, q, s, u, sub, sup,
mark, br, img, input, button, select, textarea, output, time, var, kbd, samp { display: inline; }
img, input, button, select, textarea { display: inline-block; }
body { margin: 8px; }
h1 { font-size: 32px; font-weight: 700; margin-top: 21.44px; margin-bottom: 21.44px; }
h2 { font-size: 24px; font-weight: 700; margin-top: 19.92px; margin-bottom: 19.92px; }
h3 { font-size: 18.72px; font-weight: 700; margin-top: 18.72px; margin-bottom: 18.72px; }
h4 { font-size: 16px; font-weight: 700; margin-top: 21.28px; margin-bottom: 21.28px; }
h5 { font-size: 13.28px; font-weight: 700; margin-top: 22px; margin-bottom: 22px; }
h6 { font-size: 10.72px; font-weight: 700; margin-top: 25px; margin-bottom: 25px; }
p { margin-top: 16px; margin-bottom: 16px; }
ul, ol { margin-top: 16px; margin-bottom: 16px; padding-left: 40px; }
li { display: list-item; }
blockquote { margin-top: 16px; margin-bottom: 16px; margin-left: 40px; margin-right: 40px; }
pre { font-family: monospace; white-space: pre; margin-top: 16px; margin-bottom: 16px; }
code, kbd, samp, tt { font-family: monospace; }
figure { margin-top: 16px; margin-bottom: 16px; margin-left: 40px; margin-right: 40px; }
a { color: #0000ee; text-decoration: underline; }
strong, b { font-weight: 700; }
em, i { font-style: italic; }
u, ins { text-decoration: underline; }
s, strike, del { text-decoration: line-through; }
small { font-size: 13.333px; }
sub { vertical-align: sub; }
sup { vertical-align: super; }
hr { margin-top: 8px; margin-bottom: 8px; border-top-width: 1px; border-top-style: inset; }
table { display: table; }
thead { display: table-header-group; }
tbody { display: table-row-group; }
tfoot { display: table-footer-group; }
tr { display: table-row; }
td, th { display: table-cell; padding: 1px; }
th { font-weight: 700; text-align: center; }
caption { display: table-caption; text-align: center; }
button, input, select, textarea { font-family: system-ui; font-size: 13.333px; padding: 1px 2px; }
button { text-align: center; }
textarea { white-space: pre-wrap; }
"#;

/// A compiled-fragment host callback interface. Implementations must be
/// deterministic and must never perform network I/O inside the compiler.
pub trait CompileHost {
    /// Returns the intrinsic pixel size of `source`, if known by the host.
    fn image_size(&mut self, _source: &str) -> Option<crate::model::Size2D> {
        None
    }

    /// Reports whether a named font family is available in the host. `None`
    /// means unknown and keeps the family as written.
    fn font_available(&mut self, _family: &str) -> Option<bool> {
        None
    }
}

/// A host with no lookups.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultCompileHost;

impl CompileHost for DefaultCompileHost {}

/// Compiler options.
#[derive(Debug, Clone, Default)]
pub struct CompileOptions {
    /// Optional replacement user-agent stylesheet. `None` uses
    /// [`USER_AGENT_CSS`].
    pub user_agent_css: Option<String>,
}

/// Result of compilation together with non-fatal diagnostics.
#[derive(Debug, Clone)]
pub struct CompileReport {
    pub document: EirDocument,
    pub warnings: Vec<String>,
}

/// Explicit compiler rejection or document validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompileError {
    UnsupportedHtml(String),
    UnsupportedCss(String),
    InvalidMarkup(String),
    InvalidDocument(String),
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedHtml(message) => write!(f, "unsupported HTML: {message}"),
            Self::UnsupportedCss(message) => write!(f, "unsupported CSS: {message}"),
            Self::InvalidMarkup(message) => write!(f, "invalid widget markup: {message}"),
            Self::InvalidDocument(message) => write!(f, "invalid compiled document: {message}"),
        }
    }
}

impl std::error::Error for CompileError {}

impl From<ValidationError> for CompileError {
    fn from(value: ValidationError) -> Self {
        Self::InvalidDocument(value.to_string())
    }
}

/// Compiles sanitized HTML and CSS into an EIR document using default options.
pub fn compile(
    html: &str,
    css: &str,
    host: &mut dyn CompileHost,
) -> Result<EirDocument, CompileError> {
    compile_report_with_options(html, css, host, &CompileOptions::default())
        .map(|report| report.document)
}

/// Compiles and returns warnings alongside the document.
pub fn compile_report(
    html: &str,
    css: &str,
    host: &mut dyn CompileHost,
) -> Result<CompileReport, CompileError> {
    compile_report_with_options(html, css, host, &CompileOptions::default())
}

/// Compiles with explicit options.
pub fn compile_report_with_options(
    html: &str,
    css: &str,
    host: &mut dyn CompileHost,
    options: &CompileOptions,
) -> Result<CompileReport, CompileError> {
    let dom = Dom::parse(html);
    let mut warnings = Vec::new();
    validate_dom(&dom, &mut warnings)?;

    let mut rules: Vec<StyleRule> = Vec::new();
    let mut next_order = 0u32;

    let ua_css = options.user_agent_css.as_deref().unwrap_or(USER_AGENT_CSS);
    let ua = parse_stylesheet(ua_css, Origin::UserAgent, next_order)
        .map_err(CompileError::UnsupportedCss)?;
    if !ua.rejections.is_empty() {
        return Err(CompileError::UnsupportedCss(ua.rejections.join("; ")));
    }
    warnings.extend(ua.warnings);
    next_order = ua.next_order;
    rules.extend(ua.rules);

    for embedded in &dom.styles {
        let parsed = parse_stylesheet(embedded, Origin::Author, next_order)
            .map_err(CompileError::UnsupportedCss)?;
        if !parsed.rejections.is_empty() {
            return Err(CompileError::UnsupportedCss(parsed.rejections.join("; ")));
        }
        warnings.extend(parsed.warnings);
        next_order = parsed.next_order;
        rules.extend(parsed.rules);
    }

    if !css.trim().is_empty() {
        let parsed = parse_stylesheet(css, Origin::Author, next_order)
            .map_err(CompileError::UnsupportedCss)?;
        if !parsed.rejections.is_empty() {
            return Err(CompileError::UnsupportedCss(parsed.rejections.join("; ")));
        }
        warnings.extend(parsed.warnings);
        rules.extend(parsed.rules);
    }

    let metadata = DocumentMetadata {
        title: dom.title.clone(),
        language: dom.language.clone(),
        direction: dom.direction,
    };

    let mut compiler = Compiler {
        dom: &dom,
        rules: &rules,
        host,
        warnings,
        warned_fonts: std::collections::BTreeSet::new(),
    };

    let root_index = dom.html.unwrap_or(dom.root);
    let root = if dom.tag(root_index) == Some("html") {
        compiler
            .compile_node(root_index, &ComputedStyle::initial(), &ConditionMap::new())?
            .ok_or_else(|| CompileError::InvalidMarkup("missing html root".to_string()))?
    } else {
        let initial = ComputedStyle::initial();
        let conds = ConditionMap::new();
        let mut children = Vec::new();
        for child in dom.nodes[root_index].children.clone() {
            if let Some(node) = compiler.compile_node(child, &initial, &conds)? {
                children.push(node);
            }
        }
        let mut root = Node::element("html", children);
        root.style = style_from_computed(&initial);
        root
    };

    let document = EirDocument { metadata, root };
    document.validate()?;

    Ok(CompileReport {
        document,
        warnings: compiler.warnings,
    })
}

fn style_from_computed(computed: &ComputedStyle) -> crate::model::Style {
    computed.style.clone()
}

type ConditionMap = BTreeMap<String, ConditionalEntry>;

#[derive(Debug, Clone)]
struct ConditionalEntry {
    condition: Condition,
    style: ComputedStyle,
    priority: CascadeKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CascadeKey {
    tier: u8,
    inline: bool,
    ids: u32,
    classes: u32,
    tags: u32,
    order: u32,
    index: u32,
}

fn specificity_key(spec: selector::Specificity) -> (u32, u32, u32) {
    (spec.ids, spec.classes, spec.tags)
}

#[derive(Debug, Clone)]
struct Candidate {
    key: CascadeKey,
    condition: Option<(String, Condition)>,
    entry: PropertyEntry,
}

struct Compiler<'a> {
    dom: &'a Dom,
    rules: &'a [StyleRule],
    host: &'a mut dyn CompileHost,
    warnings: Vec<String>,
    warned_fonts: std::collections::BTreeSet<String>,
}

fn validate_dom(dom: &Dom, warnings: &mut Vec<String>) -> Result<(), CompileError> {
    let mut stack = vec![dom.root];
    while let Some(index) = stack.pop() {
        match &dom.nodes[index].kind {
            DomKind::Element(tag) => {
                let lower = tag.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "script"
                        | "iframe"
                        | "frame"
                        | "frameset"
                        | "object"
                        | "embed"
                        | "applet"
                        | "base"
                ) {
                    return Err(CompileError::UnsupportedHtml(format!(
                        "element `<{tag}>` is outside the EIR content contract"
                    )));
                }
                if lower == "meta"
                    && let Some(equiv) = dom.attr(index, "http-equiv")
                    && equiv.eq_ignore_ascii_case("refresh")
                {
                    return Err(CompileError::UnsupportedHtml(
                        "<meta http-equiv=refresh> is not supported".to_string(),
                    ));
                }
                if lower == "link"
                    && dom.attr(index, "rel").is_some_and(|rel| {
                        rel.to_ascii_lowercase()
                            .split_ascii_whitespace()
                            .any(|w| w == "stylesheet")
                    })
                {
                    return Err(CompileError::UnsupportedHtml(
                        "external stylesheet <link> is not fetched by EIR; inline the CSS"
                            .to_string(),
                    ));
                }
                for (name, value) in &dom.nodes[index].attrs {
                    let attr = name.to_ascii_lowercase();
                    if attr.starts_with("on") && attr.len() > 2 {
                        return Err(CompileError::UnsupportedHtml(format!(
                            "event handler attribute `{name}` is not supported"
                        )));
                    }
                    let trimmed = value.trim().to_ascii_lowercase();
                    if attr.starts_with("data-")
                        && attr != "data-eir-widget"
                        && attr != "data-payload"
                    {
                        // Data attributes are inert content unless they are URLs below.
                    }
                    if is_url_attribute(&attr)
                        && (trimmed.starts_with("javascript:")
                            || trimmed.starts_with("vbscript:")
                            || trimmed.starts_with("data:text/html"))
                    {
                        return Err(CompileError::UnsupportedHtml(format!(
                            "forbidden URL scheme in `{name}`"
                        )));
                    }
                    if attr == "style" {
                        let style_lower = value.to_ascii_lowercase();
                        for needle in ["javascript:", "expression(", "behavior:", "-moz-binding"] {
                            if style_lower.contains(needle) {
                                return Err(CompileError::UnsupportedCss(format!(
                                    "unsafe construct `{needle}` in style attribute"
                                )));
                            }
                        }
                    }
                }
                if lower == "link" {
                    warnings.push("ignored non-stylesheet <link>".to_string());
                }
            }
            DomKind::Text(_) => {}
            DomKind::Document | DomKind::ShadowPlaceholder => {}
        }
        for child in dom.nodes[index].children.iter().rev() {
            stack.push(*child);
        }
    }
    Ok(())
}

fn is_url_attribute(attr: &str) -> bool {
    matches!(
        attr,
        "href" | "src" | "action" | "formaction" | "poster" | "cite" | "background" | "xlink:href"
    )
}

fn validate_url_value(value: &str, context: &str) -> Result<(), CompileError> {
    let trimmed = value.trim().to_ascii_lowercase();
    if trimmed.starts_with("javascript:") || trimmed.starts_with("vbscript:") {
        return Err(CompileError::UnsupportedCss(format!(
            "forbidden URL scheme in {context}"
        )));
    }
    Ok(())
}

impl<'a> Compiler<'a> {
    fn gather_candidates(&mut self, node: usize) -> Result<Vec<Candidate>, CompileError> {
        let mut candidates = Vec::new();
        for rule in self.rules {
            let mut best_specificity: Option<selector::Specificity> = None;
            for selector in &rule.selectors {
                if selector.matches(self.dom, node) {
                    let spec = selector.specificity();
                    if best_specificity.is_none_or(|best| spec > best) {
                        best_specificity = Some(spec);
                    }
                }
            }
            let Some(spec) = best_specificity else {
                continue;
            };
            let condition = combined_condition(&rule.conditions);
            let condition = if condition == Condition::Always {
                None
            } else {
                Some((format!("{condition:?}"), condition))
            };
            let (ids, classes, tags) = specificity_key(spec);
            for (decl_index, decl) in rule.declarations.iter().enumerate() {
                let tier = match (rule.origin, decl.important) {
                    (Origin::UserAgent, false) => 0,
                    (Origin::Author, false) => 1,
                    (Origin::Author, true) => 2,
                    (Origin::UserAgent, true) => 3,
                };
                candidates.push(Candidate {
                    key: CascadeKey {
                        tier,
                        inline: false,
                        ids,
                        classes,
                        tags,
                        order: rule.order,
                        index: decl_index as u32,
                    },
                    condition: condition.clone(),
                    entry: decl.entry.clone(),
                });
            }
        }

        if let Some(style_attr) = self.dom.attr(node, "style") {
            let parsed = parse_declaration_list(style_attr);
            if !parsed.rejections.is_empty() {
                return Err(CompileError::UnsupportedCss(parsed.rejections.join("; ")));
            }
            for warning in &parsed.warnings {
                self.warnings.push(format!("inline style: {warning}"));
            }
            for (decl_index, decl) in parsed.declarations.iter().enumerate() {
                let tier = if decl.important { 2 } else { 1 };
                candidates.push(Candidate {
                    key: CascadeKey {
                        tier,
                        inline: true,
                        ids: 0,
                        classes: 0,
                        tags: 0,
                        order: u32::MAX,
                        index: decl_index as u32,
                    },
                    condition: None,
                    entry: decl.entry.clone(),
                });
            }
        }

        candidates.sort_by_key(|a| a.key);
        Ok(candidates)
    }

    fn filter_font_families(&mut self, style: &mut ComputedStyle) {
        let families = std::mem::take(&mut style.style.font_family);
        let mut kept = Vec::with_capacity(families.len());
        let mut dropped_all_named = true;
        for family in families {
            match &family {
                crate::model::FontFamily::Named(name) => match self.host.font_available(name) {
                    Some(false) => {
                        if self.warned_fonts.insert(name.clone()) {
                            self.warnings
                                .push(format!("font family `{name}` is not available in the host"));
                        }
                    }
                    _ => {
                        dropped_all_named = false;
                        kept.push(family);
                    }
                },
                crate::model::FontFamily::Generic(_) => {
                    dropped_all_named = false;
                    kept.push(family);
                }
            }
        }
        if kept.is_empty() && !dropped_all_named {
            kept.push(crate::model::FontFamily::Generic(
                crate::model::GenericFontFamily::SansSerif,
            ));
        }
        style.style.font_family = kept;
    }

    fn compute_style(
        &mut self,
        node: usize,
        parent_base: &ComputedStyle,
        parent_conds: &ConditionMap,
    ) -> Result<(ComputedStyle, ConditionMap, Vec<ConditionalStyle>), CompileError> {
        let candidates = self.gather_candidates(node)?;
        let unconditional: Vec<Candidate> = candidates
            .iter()
            .filter(|c| c.condition.is_none())
            .cloned()
            .collect();

        let mut base = ComputedStyle::inherited_from(parent_base);
        for candidate in &unconditional {
            apply_entry(&mut base, parent_base, &candidate.entry);
        }
        self.filter_font_families(&mut base);

        let mut condition_defs: BTreeMap<String, Condition> = BTreeMap::new();
        for (key, entry) in parent_conds {
            condition_defs.insert(key.clone(), entry.condition.clone());
        }
        for candidate in &candidates {
            if let Some((key, condition)) = &candidate.condition {
                condition_defs
                    .entry(key.clone())
                    .or_insert_with(|| condition.clone());
            }
        }

        let mut own_map: ConditionMap = BTreeMap::new();
        let mut emitted: Vec<(CascadeKey, String, ConditionalStyle)> = Vec::new();

        for (key, condition) in &condition_defs {
            let parent_entry = parent_conds.get(key);
            let parent_effective = parent_entry
                .map(|entry| &entry.style)
                .unwrap_or(parent_base);
            let mut effective_parent = parent_effective.clone();
            self.filter_font_families(&mut effective_parent);

            let mut style = ComputedStyle::inherited_from(&effective_parent);
            let mut applicable: Vec<&Candidate> = candidates
                .iter()
                .filter(|c| match &c.condition {
                    None => true,
                    Some((candidate_key, _)) => candidate_key == key,
                })
                .collect();
            applicable.sort_by_key(|a| a.key);
            for candidate in applicable {
                apply_entry(&mut style, &effective_parent, &candidate.entry);
            }
            self.filter_font_families(&mut style);

            let declarations = crate::model::Style::diff_properties(&base.style, &style.style);
            if declarations.is_empty() {
                continue;
            }
            for declaration in &declarations {
                if let crate::model::StyleProperty::BackgroundImage(Some(url)) = declaration {
                    validate_url_value(url, "background-image")?;
                }
            }

            let priority = parent_entry
                .map(|entry| entry.priority)
                .into_iter()
                .chain(candidates.iter().filter_map(|c| match &c.condition {
                    Some((candidate_key, _)) if candidate_key == key => Some(c.key),
                    _ => None,
                }))
                .max()
                .unwrap_or(CascadeKey {
                    tier: 0,
                    inline: false,
                    ids: 0,
                    classes: 0,
                    tags: 0,
                    order: 0,
                    index: 0,
                });

            own_map.insert(
                key.clone(),
                ConditionalEntry {
                    condition: condition.clone(),
                    style: style.clone(),
                    priority,
                },
            );
            emitted.push((
                priority,
                key.clone(),
                ConditionalStyle {
                    condition: condition.clone(),
                    declarations,
                },
            ));
        }

        emitted.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let conditional_styles = emitted.into_iter().map(|(_, _, style)| style).collect();
        Ok((base, own_map, conditional_styles))
    }

    fn compile_node(
        &mut self,
        dom_index: usize,
        parent_base: &ComputedStyle,
        parent_conds: &ConditionMap,
    ) -> Result<Option<Node>, CompileError> {
        match &self.dom.nodes[dom_index].kind {
            DomKind::Document | DomKind::ShadowPlaceholder => Ok(None),
            DomKind::Text(text) => {
                if text.is_empty() {
                    return Ok(None);
                }
                let base_text = ComputedStyle::inherited_from(parent_base);
                let mut conditional_styles = Vec::new();
                let mut entries: Vec<&ConditionalEntry> = parent_conds.values().collect();
                entries.sort_by_key(|entry| entry.priority);
                for entry in entries {
                    let effective = ComputedStyle::inherited_from(&entry.style);
                    let declarations =
                        crate::model::Style::diff_properties(&base_text.style, &effective.style);
                    if !declarations.is_empty() {
                        conditional_styles.push(ConditionalStyle {
                            condition: entry.condition.clone(),
                            declarations,
                        });
                    }
                }
                Ok(Some(Node {
                    kind: NodeKind::Text(crate::model::TextNode { text: text.clone() }),
                    style: base_text.style.clone(),
                    conditional_styles,
                    meta: NodeMeta::default(),
                }))
            }
            DomKind::Element(tag) => {
                let lower = tag.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "head" | "title" | "style" | "meta" | "link" | "base"
                ) {
                    return Ok(None);
                }
                let widget_attr = self
                    .dom
                    .attr(dom_index, "data-eir-widget")
                    .map(|value| value.to_ascii_lowercase());
                let is_gallery = lower == "eir-gallery"
                    || matches!(widget_attr.as_deref(), Some("gallery" | "encryb.gallery"));
                let is_table = lower == "eir-table"
                    || matches!(widget_attr.as_deref(), Some("table" | "encryb.table"));
                let is_unknown_widget =
                    lower == "eir-widget" || (widget_attr.is_some() && !is_gallery && !is_table);

                let (computed, conds, conditional_styles) =
                    self.compute_style(dom_index, parent_base, parent_conds)?;

                if let Some(url) = &computed.style.background_image {
                    validate_url_value(url, "background-image")?;
                }

                let meta = self.build_meta(dom_index, tag, &lower)?;

                if is_gallery {
                    let widget = self.build_gallery(dom_index, &computed)?;
                    return Ok(Some(Node {
                        kind: NodeKind::Custom(widget),
                        style: computed.style.clone(),
                        conditional_styles,
                        meta,
                    }));
                }
                if is_table {
                    let widget = self.build_table(dom_index, &computed)?;
                    return Ok(Some(Node {
                        kind: NodeKind::Custom(widget),
                        style: computed.style.clone(),
                        conditional_styles,
                        meta,
                    }));
                }
                if is_unknown_widget {
                    let widget = self.build_unknown_widget(dom_index, &computed)?;
                    return Ok(Some(Node {
                        kind: NodeKind::Custom(widget),
                        style: computed.style.clone(),
                        conditional_styles,
                        meta,
                    }));
                }

                if lower == "img" {
                    let source = self.dom.attr(dom_index, "src").unwrap_or("").to_string();
                    validate_url_value(&source, "img src")?;
                    let alt = self.dom.attr(dom_index, "alt").unwrap_or("").to_string();
                    let intrinsic_size = if source.is_empty() {
                        None
                    } else {
                        self.host.image_size(&source)
                    };
                    let image = ImageNode {
                        source,
                        alt,
                        intrinsic_size,
                        object_fit: computed.extras.object_fit,
                        object_position: computed.extras.object_position,
                        image_rendering: computed.extras.image_rendering,
                    };
                    return Ok(Some(Node {
                        kind: NodeKind::Image(image),
                        style: computed.style.clone(),
                        conditional_styles,
                        meta,
                    }));
                }

                let skip_children = matches!(lower.as_str(), "textarea" | "select" | "br" | "hr");
                let mut children = Vec::new();
                if !skip_children {
                    let child_ids = self.dom.nodes[dom_index].children.clone();
                    for child in child_ids {
                        if let Some(node) = self.compile_node(child, &computed, &conds)? {
                            children.push(node);
                        }
                    }
                }

                Ok(Some(Node {
                    kind: NodeKind::Element(ElementNode {
                        tag: tag.clone(),
                        children,
                    }),
                    style: computed.style.clone(),
                    conditional_styles,
                    meta,
                }))
            }
        }
    }

    fn build_meta(
        &mut self,
        index: usize,
        tag: &str,
        lower: &str,
    ) -> Result<NodeMeta, CompileError> {
        let accessibility = Accessibility {
            role: self.dom.attr(index, "role").map(str::to_string),
            label: self
                .dom
                .attr(index, "aria-label")
                .map(str::to_string)
                .or_else(|| {
                    if lower == "img" {
                        self.dom.attr(index, "alt").map(str::to_string)
                    } else {
                        None
                    }
                }),
            description: self
                .dom
                .attr(index, "aria-description")
                .map(str::to_string)
                .or_else(|| self.dom.attr(index, "title").map(str::to_string)),
            hidden: self
                .dom
                .attr(index, "aria-hidden")
                .is_some_and(|value| value.eq_ignore_ascii_case("true"))
                || self.dom.has_attr(index, "hidden"),
        };

        let interaction = if matches!(lower, "a" | "area") {
            self.dom.attr(index, "href").map(|href| Interaction::Link {
                href: href.to_string(),
            })
        } else if matches!(lower, "button" | "input" | "select" | "textarea") {
            let control = self.build_control(index, tag, lower)?;
            Some(Interaction::Control { control })
        } else {
            None
        };

        let anchor = self
            .dom
            .attr(index, "id")
            .filter(|id| !id.is_empty())
            .map(str::to_string);

        Ok(NodeMeta {
            accessibility,
            interaction,
            anchor,
        })
    }

    fn build_control(
        &mut self,
        index: usize,
        _tag: &str,
        lower: &str,
    ) -> Result<Control, CompileError> {
        let input_type = self
            .dom
            .attr(index, "type")
            .unwrap_or("text")
            .to_ascii_lowercase();
        let kind = match lower {
            "textarea" => ControlKind::TextArea,
            "select" => ControlKind::Select,
            "button" => match input_type.as_str() {
                "submit" => ControlKind::Submit,
                "reset" => ControlKind::Reset,
                _ => ControlKind::Button,
            },
            "input" => match input_type.as_str() {
                "submit" => ControlKind::Submit,
                "reset" => ControlKind::Reset,
                "checkbox" => ControlKind::Checkbox,
                "radio" => ControlKind::Radio,
                _ => ControlKind::TextInput,
            },
            _ => ControlKind::TextInput,
        };

        let initial_value = match lower {
            "textarea" => Some(self.dom.text_content(index)),
            _ => self.dom.attr(index, "value").map(str::to_string),
        };

        let mut options = Vec::new();
        if kind == ControlKind::Select {
            let mut option_indices = Vec::new();
            collect_descendants(self.dom, index, "option", &mut option_indices);
            let any_selected = option_indices
                .iter()
                .any(|option| self.dom.has_attr(*option, "selected"));
            for (option_position, option) in option_indices.into_iter().enumerate() {
                let text = collapse_whitespace(&self.dom.text_content(option));
                let value = self
                    .dom
                    .attr(option, "value")
                    .map(str::to_string)
                    .unwrap_or_else(|| text.clone());
                let label = self
                    .dom
                    .attr(option, "label")
                    .map(str::to_string)
                    .unwrap_or_else(|| text.clone());
                let selected = self.dom.has_attr(option, "selected")
                    || (!any_selected && option_position == 0);
                options.push(ControlOption {
                    label,
                    value,
                    selected,
                });
            }
        }

        let control = Control {
            kind,
            name: self.dom.attr(index, "name").map(str::to_string),
            initial_value,
            placeholder: self.dom.attr(index, "placeholder").map(str::to_string),
            checked: self.dom.has_attr(index, "checked"),
            disabled: self.dom.has_attr(index, "disabled"),
            read_only: self.dom.has_attr(index, "readonly"),
            required: self.dom.has_attr(index, "required"),
            options,
        };
        Ok(control)
    }

    fn build_fallback(
        &self,
        index: usize,
        style: &crate::model::Style,
        accessible_text: String,
        description: Option<String>,
    ) -> CustomFallback {
        let fixed_from_dimension = |dimension: Dimension| -> Option<Fixed256> {
            match dimension {
                Dimension::Length(Length::Px(value)) => Some(value),
                _ => None,
            }
        };
        let attr_fixed = |name: &str| -> Option<Fixed256> {
            self.dom
                .attr(index, name)
                .and_then(|value| value.trim().parse::<f32>().ok())
                .filter(|value| value.is_finite())
                .map(Fixed256::from_px)
        };
        let reserved_width =
            attr_fixed("data-reserved-width").or_else(|| fixed_from_dimension(style.width));
        let reserved_height =
            attr_fixed("data-reserved-height").or_else(|| fixed_from_dimension(style.height));
        CustomFallback {
            accessible_text,
            description,
            reserved_width,
            reserved_height,
            aspect_ratio: style.aspect_ratio,
        }
    }

    fn build_gallery(
        &mut self,
        index: usize,
        computed: &ComputedStyle,
    ) -> Result<CustomWidget, CompileError> {
        let columns_text = self
            .dom
            .attr(index, "data-columns")
            .or_else(|| self.dom.attr(index, "columns"))
            .unwrap_or("3");
        let columns: u16 = columns_text.trim().parse::<u16>().map_err(|_| {
            CompileError::InvalidMarkup(format!("invalid gallery columns `{columns_text}`"))
        })?;
        if columns == 0 {
            return Err(CompileError::InvalidMarkup(
                "gallery columns must be at least 1".to_string(),
            ));
        }
        let gap = match self
            .dom
            .attr(index, "data-gap")
            .or_else(|| self.dom.attr(index, "gap"))
        {
            Some(value) => parse_length_attribute(value).unwrap_or_else(|| {
                self.warnings
                    .push(format!("ignored invalid gallery gap `{value}`; using 8px"));
                Length::px(8.0)
            }),
            None => Length::px(8.0),
        };

        let mut items = Vec::new();
        for child in self.dom.nodes[index].children.clone() {
            if self.dom.tag(child).is_none() {
                continue;
            }
            let mut image_indices = Vec::new();
            if self.dom.tag(child) == Some("img") {
                image_indices.push(child);
            } else {
                collect_descendants(self.dom, child, "img", &mut image_indices);
            }
            let Some(&image_index) = image_indices.first() else {
                continue;
            };
            let source = self.dom.attr(image_index, "src").unwrap_or("").to_string();
            validate_url_value(&source, "gallery image src")?;
            if source.is_empty() {
                self.warnings
                    .push("gallery item has an image without src".to_string());
            }
            let alt = self.dom.attr(image_index, "alt").unwrap_or("").to_string();
            let image = ImageNode {
                source: source.clone(),
                alt,
                intrinsic_size: if source.is_empty() {
                    None
                } else {
                    self.host.image_size(&source)
                },
                ..ImageNode::new("", "")
            };

            let mut captions = Vec::new();
            collect_descendants(self.dom, child, "figcaption", &mut captions);
            let caption = captions
                .first()
                .map(|caption| collapse_whitespace(&self.dom.text_content(*caption)))
                .filter(|text| !text.is_empty());

            let mut link = None;
            if let Some(href) = self.dom.attr(child, "href") {
                link = Some(href.to_string());
            } else {
                let mut anchors = Vec::new();
                collect_descendants(self.dom, child, "a", &mut anchors);
                if let Some(anchor) = anchors.first()
                    && let Some(href) = self.dom.attr(*anchor, "href")
                {
                    link = Some(href.to_string());
                }
            }
            if let Some(href) = &link {
                validate_url_value(href, "gallery link")?;
            }

            items.push(GalleryItem {
                image,
                caption,
                link,
            });
        }

        let accessible = self
            .dom
            .attr(index, "aria-label")
            .map(str::to_string)
            .unwrap_or_else(|| "Image gallery".to_string());
        let description = self.dom.attr(index, "aria-description").map(str::to_string);
        let fallback = self.build_fallback(index, &computed.style, accessible, description);

        Ok(CustomWidget {
            type_id: GALLERY_TYPE_ID.to_string(),
            schema_version: GALLERY_SCHEMA_VERSION,
            payload: WidgetPayload::Gallery {
                columns,
                gap,
                items,
            },
            fallback,
        })
    }

    fn build_table(
        &mut self,
        index: usize,
        computed: &ComputedStyle,
    ) -> Result<CustomWidget, CompileError> {
        let table_index = if self.dom.tag(index) == Some("table") {
            Some(index)
        } else {
            let mut tables = Vec::new();
            collect_descendants(self.dom, index, "table", &mut tables);
            tables.first().copied()
        };
        let table_index = table_index.unwrap_or(index);

        let mut rows: Vec<(usize, bool)> = Vec::new();
        if self.dom.tag(table_index) == Some("table") {
            collect_table_rows(self.dom, table_index, &mut rows);
        }

        let mut parsed_rows: Vec<Vec<usize>> = Vec::new();
        for (row, _) in &rows {
            let cells: Vec<usize> = self.dom.nodes[*row]
                .children
                .iter()
                .copied()
                .filter(|child| matches!(self.dom.tag(*child), Some("td" | "th")))
                .collect();
            parsed_rows.push(cells);
        }

        let mut columns_count = 0usize;
        for cells in &parsed_rows {
            let mut count = 0usize;
            for cell in cells {
                let span = parse_span(self.dom.attr(*cell, "colspan"))?;
                count += usize::from(span);
            }
            columns_count = columns_count.max(count);
        }

        let mut col_indices = Vec::new();
        if self.dom.tag(table_index) == Some("table") {
            collect_descendants(self.dom, table_index, "col", &mut col_indices);
        }

        let first_row_texts: Vec<String> = parsed_rows
            .first()
            .map(|cells| {
                cells
                    .iter()
                    .map(|cell| collapse_whitespace(&self.dom.text_content(*cell)))
                    .collect()
            })
            .unwrap_or_default();

        let mut columns = Vec::with_capacity(columns_count);
        for column_index in 0..columns_count {
            let col = col_indices.get(column_index).copied();
            let width = col.and_then(|col_idx| {
                self.dom
                    .attr(col_idx, "width")
                    .and_then(parse_plain_px_attribute)
                    .or_else(|| {
                        self.dom
                            .attr(col_idx, "style")
                            .and_then(parse_style_width_attribute)
                    })
            });
            let header = first_row_texts
                .get(column_index)
                .cloned()
                .unwrap_or_default();
            let align = col
                .and_then(|col_idx| cell_alignment(self.dom, col_idx))
                .or_else(|| {
                    parsed_rows
                        .first()
                        .and_then(|cells| cells.get(column_index))
                        .and_then(|cell| cell_alignment(self.dom, *cell))
                })
                .unwrap_or(TextAlign::Start);
            columns.push(TableColumn {
                header,
                width,
                align,
            });
        }

        let mut table_rows = Vec::with_capacity(parsed_rows.len());
        for cells in &parsed_rows {
            let mut row_cells = Vec::with_capacity(cells.len());
            for cell in cells {
                row_cells.push(TableCell {
                    text: collapse_whitespace(&self.dom.text_content(*cell)),
                    colspan: parse_span(self.dom.attr(*cell, "colspan"))?,
                    rowspan: parse_span(self.dom.attr(*cell, "rowspan"))?,
                });
            }
            table_rows.push(TableRow { cells: row_cells });
        }

        let thead_count = rows.iter().filter(|(_, in_thead)| *in_thead).count();
        let header_row_count = if thead_count > 0 {
            thead_count
        } else {
            let mut count = 0usize;
            for (row, _) in &rows {
                let cells: Vec<usize> = self.dom.nodes[*row]
                    .children
                    .iter()
                    .copied()
                    .filter(|child| matches!(self.dom.tag(*child), Some("td" | "th")))
                    .collect();
                if !cells.is_empty() && cells.iter().all(|cell| self.dom.tag(*cell) == Some("th")) {
                    count += 1;
                } else {
                    break;
                }
            }
            count
        };

        let accessible = self
            .dom
            .attr(index, "aria-label")
            .map(str::to_string)
            .unwrap_or_else(|| "Table".to_string());
        let description = self.dom.attr(index, "aria-description").map(str::to_string);
        let fallback = self.build_fallback(index, &computed.style, accessible, description);

        Ok(CustomWidget {
            type_id: TABLE_TYPE_ID.to_string(),
            schema_version: TABLE_SCHEMA_VERSION,
            payload: WidgetPayload::Table {
                columns,
                rows: table_rows,
                header_row_count: header_row_count.min(u16::MAX as usize) as u16,
            },
            fallback,
        })
    }

    fn build_unknown_widget(
        &mut self,
        index: usize,
        computed: &ComputedStyle,
    ) -> Result<CustomWidget, CompileError> {
        let type_id = self
            .dom
            .attr(index, "data-type")
            .or_else(|| self.dom.attr(index, "data-eir-widget"))
            .map(str::to_string)
            .unwrap_or_else(|| "encryb.unknown".to_string());
        let schema_version = self
            .dom
            .attr(index, "data-version")
            .map(|value| {
                value.trim().parse::<u32>().map_err(|_| {
                    CompileError::InvalidMarkup(format!("invalid widget schema version `{value}`"))
                })
            })
            .transpose()?
            .unwrap_or(1);
        let bytes = self
            .dom
            .attr(index, "data-payload")
            .map(|value| value.as_bytes().to_vec())
            .unwrap_or_default();
        let accessible = self
            .dom
            .attr(index, "aria-label")
            .map(str::to_string)
            .or_else(|| {
                let text = collapse_whitespace(&self.dom.text_content(index));
                (!text.is_empty()).then_some(text)
            })
            .unwrap_or_else(|| "Unsupported content block".to_string());
        let description = self.dom.attr(index, "aria-description").map(str::to_string);
        let fallback = self.build_fallback(index, &computed.style, accessible, description);
        Ok(CustomWidget {
            type_id,
            schema_version,
            payload: WidgetPayload::Opaque { bytes },
            fallback,
        })
    }
}

fn collect_descendants(dom: &Dom, root: usize, tag: &str, out: &mut Vec<usize>) {
    let mut stack: Vec<usize> = dom.nodes[root].children.iter().rev().copied().collect();
    while let Some(index) = stack.pop() {
        if dom.tag(index) == Some(tag) {
            out.push(index);
            continue;
        }
        for child in dom.nodes[index].children.iter().rev() {
            stack.push(*child);
        }
    }
}

fn collect_table_rows(dom: &Dom, table_index: usize, out: &mut Vec<(usize, bool)>) {
    let mut stack: Vec<(usize, bool)> = dom.nodes[table_index]
        .children
        .iter()
        .rev()
        .map(|child| (*child, false))
        .collect();
    while let Some((index, in_thead)) = stack.pop() {
        match dom.tag(index) {
            Some("table") => continue,
            Some("thead") => {
                for child in dom.nodes[index].children.iter().rev() {
                    stack.push((*child, true));
                }
            }
            Some("tr") => {
                out.push((index, in_thead));
            }
            Some("tfoot") => {
                for child in dom.nodes[index].children.iter().rev() {
                    stack.push((*child, false));
                }
            }
            _ => {
                for child in dom.nodes[index].children.iter().rev() {
                    stack.push((*child, in_thead));
                }
            }
        }
    }
}

fn parse_span(value: Option<&str>) -> Result<u16, CompileError> {
    let Some(value) = value else {
        return Ok(1);
    };
    let span = value
        .trim()
        .parse::<u16>()
        .map_err(|_| CompileError::InvalidMarkup(format!("invalid table span `{value}`")))?;
    if span == 0 {
        return Err(CompileError::InvalidMarkup(
            "table cell span must be at least 1".to_string(),
        ));
    }
    Ok(span)
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_length_attribute(value: &str) -> Option<Length> {
    let tokens = values::tokenize(value);
    let sig = values::significant(&tokens);
    if sig.len() != 1 {
        return None;
    }
    values::parse_length(sig[0])
}

fn parse_plain_px_attribute(value: &str) -> Option<Length> {
    let trimmed = value.trim();
    let numeric = trimmed
        .strip_suffix("px")
        .unwrap_or(trimmed)
        .trim()
        .parse::<f32>()
        .ok()?;
    if !numeric.is_finite() || numeric < 0.0 {
        return None;
    }
    Some(Length::px(numeric))
}

fn parse_style_width_attribute(style: &str) -> Option<Length> {
    for declaration in style.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("width") {
            return parse_length_attribute(value);
        }
    }
    None
}

fn cell_alignment(dom: &Dom, index: usize) -> Option<TextAlign> {
    if let Some(align) = dom.attr(index, "align") {
        return parse_text_align_name(align);
    }
    let style = dom.attr(index, "style")?;
    for declaration in style.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("text-align") {
            return parse_text_align_name(value);
        }
    }
    None
}

fn parse_text_align_name(value: &str) -> Option<TextAlign> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(TextAlign::Left),
        "right" => Some(TextAlign::Right),
        "center" => Some(TextAlign::Center),
        "justify" => Some(TextAlign::Justify),
        "start" => Some(TextAlign::Start),
        "end" => Some(TextAlign::End),
        _ => None,
    }
}

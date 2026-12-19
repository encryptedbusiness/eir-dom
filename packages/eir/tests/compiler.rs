use eir::{
    Color, CompareOp, CompileError, CompileHost, CompileOptions, Condition, ContainerType,
    ControlKind, DefaultCompileHost, Display, EirDocument, Fixed256, ImageNode, Interaction,
    Length, MediaFeature, Node, NodeKind, Size2D, StyleProperty, WidgetPayload, compile,
    compile_report, compile_report_with_options,
};

struct Host;

impl CompileHost for Host {
    fn image_size(&mut self, source: &str) -> Option<Size2D> {
        source.ends_with(".png").then_some(Size2D::new(
            Fixed256::from_px(200.0),
            Fixed256::from_px(100.0),
        ))
    }
}

fn compile_ok(html: &str, css: &str) -> EirDocument {
    compile(html, css, &mut DefaultCompileHost).expect("compile should succeed")
}

fn find(node: &Node, predicate: impl Fn(&Node) -> bool + Copy) -> Option<&Node> {
    if predicate(node) {
        return Some(node);
    }
    if let NodeKind::Element(element) = &node.kind {
        for child in &element.children {
            if let Some(found) = find(child, predicate) {
                return Some(found);
            }
        }
    }
    None
}

fn tag(node: &Node) -> Option<&str> {
    match &node.kind {
        NodeKind::Element(element) => Some(&element.tag),
        _ => None,
    }
}

fn element<'a>(document: &'a EirDocument, tag_name: &str) -> &'a Node {
    find(&document.root, |node| tag(node) == Some(tag_name))
        .unwrap_or_else(|| panic!("missing element {tag_name}"))
}

fn text_nodes<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    if matches!(node.kind, NodeKind::Text(_)) {
        out.push(node);
    } else if let NodeKind::Element(element) = &node.kind {
        for child in &element.children {
            text_nodes(child, out);
        }
    }
}

#[test]
fn compiles_basic_html_and_metadata() {
    let doc = compile_ok(
        "<!doctype html><html lang=\"fr\" dir=\"rtl\"><head><title>Hello</title><style>.x{color:#ff0000}</style></head><body><p class=\"x\">Hi</p></body></html>",
        "",
    );
    assert_eq!(doc.metadata.title.as_deref(), Some("Hello"));
    assert_eq!(doc.metadata.language.as_deref(), Some("fr"));
    assert_eq!(doc.metadata.direction, eir::Direction::Rtl);
    assert_eq!(tag(&doc.root), Some("html"));
    let body = element(&doc, "body");
    assert_eq!(body.style.display, Display::Block);
    assert_eq!(
        body.style.margin.top,
        eir::Dimension::Length(Length::px(8.0))
    );
    let p = element(&doc, "p");
    assert_eq!(p.style.color, Color::rgba(255, 0, 0, 255));
    assert_eq!(p.style.margin.top, eir::Dimension::Length(Length::px(16.0)));
    doc.validate().unwrap();
}

#[test]
fn cascade_specificity_important_and_inline() {
    let doc = compile_ok(
        "<body><div id=\"main\" class=\"card\" style=\"color: blue; padding-left: 3px\"><span>t</span></div></body>",
        "#main { color: green; } .card { color: red !important; } div { padding-left: 10px; padding-top: 4px; }",
    );
    let div = element(&doc, "div");
    // !important author beats inline normal.
    assert_eq!(div.style.color, Color::rgba(255, 0, 0, 255));
    // inline beats normal author rule.
    assert_eq!(div.style.padding.left, Length::px(3.0));
    assert_eq!(div.style.padding.top, Length::px(4.0));
}

#[test]
fn media_and_inherited_conditional_styles() {
    let doc = compile_ok(
        "<body><section class=\"box\"><p>hello</p></section></body>",
        "@media (min-width: 600px) { .box { color: red; } }",
    );
    let section = element(&doc, "section");
    assert_eq!(section.style.color, Color::BLACK);
    assert_eq!(section.conditional_styles.len(), 1);
    let cond = &section.conditional_styles[0];
    match &cond.condition {
        Condition::Media(query) => {
            assert_eq!(query.features.len(), 1);
            match query.features[0] {
                MediaFeature::Width { op, value } => {
                    assert_eq!(op, CompareOp::GreaterOrEqual);
                    assert_eq!(value, Fixed256::from_px(600.0));
                }
                ref other => panic!("unexpected feature {other:?}"),
            }
        }
        other => panic!("unexpected condition {other:?}"),
    }
    assert!(
        cond.declarations
            .contains(&StyleProperty::Color(Color::rgba(255, 0, 0, 255)))
    );

    // Descendant inherits the conditional color.
    let p = element(&doc, "p");
    assert_eq!(p.style.color, Color::BLACK);
    assert_eq!(p.conditional_styles.len(), 1);
    assert!(
        p.conditional_styles[0]
            .declarations
            .contains(&StyleProperty::Color(Color::rgba(255, 0, 0, 255)))
    );
    let mut texts = Vec::new();
    text_nodes(&doc.root, &mut texts);
    assert!(
        texts
            .iter()
            .any(|node| node.conditional_styles.iter().any(|c| c
                .declarations
                .contains(&StyleProperty::Color(Color::rgba(255, 0, 0, 255)))))
    );
}

#[test]
fn container_query_compiles_to_condition() {
    let doc = compile_ok(
        "<body><div class=\"wrap\" style=\"container-type: inline-size\"><p>hi</p></div></body>",
        "@container sidebar (min-width: 300px) { p { font-size: 20px; } }",
    );
    let wrap = element(&doc, "div");
    assert_eq!(wrap.style.container_type, ContainerType::InlineSize);
    let p = element(&doc, "p");
    let cond = &p.conditional_styles[0];
    match &cond.condition {
        Condition::Container(query) => {
            assert_eq!(query.name.as_deref(), Some("sidebar"));
            assert_eq!(query.features.len(), 1);
        }
        other => panic!("unexpected condition {other:?}"),
    }
    assert!(
        cond.declarations
            .contains(&StyleProperty::FontSize(Length::px(20.0)))
    );
}

#[test]
fn images_lookup_size_from_host_never_fetch() {
    let doc = compile(
        "<body><img src=\"hero.png\" alt=\"Hero\" style=\"width: 50%; object-fit: cover\"></body>",
        "",
        &mut Host,
    )
    .unwrap();
    let img = find(&doc.root, |node| matches!(node.kind, NodeKind::Image(_))).unwrap();
    match &img.kind {
        NodeKind::Image(ImageNode {
            source,
            alt,
            intrinsic_size,
            object_fit,
            ..
        }) => {
            assert_eq!(source, "hero.png");
            assert_eq!(alt, "Hero");
            assert_eq!(
                *intrinsic_size,
                Some(Size2D::new(
                    Fixed256::from_px(200.0),
                    Fixed256::from_px(100.0)
                ))
            );
            assert_eq!(*object_fit, eir::ObjectFit::Cover);
        }
        other => panic!("unexpected kind {other:?}"),
    }
    assert!(
        matches!(img.style.width, eir::Dimension::Length(Length::Percent(v)) if v.raw() == 12_800)
    );
}

#[test]
fn gallery_and_table_widgets_map_markup() {
    let html = r#"
        <body>
          <eir-gallery data-columns="2" data-gap="12px" aria-label="Photos">
            <figure><img src="a.png" alt="A"><figcaption>First</figcaption><a href="/a">open</a></figure>
            <figure><img src="b.png" alt="B"></figure>
          </eir-gallery>
          <eir-table aria-label="Scores">
            <table>
              <thead><tr><th>Name</th><th align="right">Score</th></tr></thead>
              <tbody>
                <tr><td>Ada</td><td colspan="1" rowspan="2">10</td></tr>
                <tr><td colspan="1">Bob</td></tr>
              </tbody>
            </table>
          </eir-table>
        </body>
    "#;
    let doc = compile(html, "", &mut Host).unwrap();
    let gallery = find(
        &doc.root,
        |node| matches!(&node.kind, NodeKind::Custom(widget) if widget.type_id == "encryb.gallery"),
    )
    .unwrap();
    match &gallery.kind {
        NodeKind::Custom(widget) => {
            assert_eq!(widget.schema_version, 1);
            match &widget.payload {
                WidgetPayload::Gallery {
                    columns,
                    gap,
                    items,
                } => {
                    assert_eq!(*columns, 2);
                    assert_eq!(*gap, Length::px(12.0));
                    assert_eq!(items.len(), 2);
                    assert_eq!(items[0].image.source, "a.png");
                    assert_eq!(items[0].image.alt, "A");
                    assert_eq!(
                        items[0].image.intrinsic_size.map(|s| s.width.raw()),
                        Some(200 * 256)
                    );
                    assert_eq!(items[0].caption.as_deref(), Some("First"));
                    assert_eq!(items[0].link.as_deref(), Some("/a"));
                    assert_eq!(items[1].image.source, "b.png");
                    assert_eq!(items[1].caption, None);
                }
                other => panic!("unexpected payload {other:?}"),
            }
            assert_eq!(widget.fallback.accessible_text, "Photos");
        }
        _ => unreachable!(),
    }

    let table = find(
        &doc.root,
        |node| matches!(&node.kind, NodeKind::Custom(widget) if widget.type_id == "encryb.table"),
    )
    .unwrap();
    match &table.kind {
        NodeKind::Custom(widget) => match &widget.payload {
            WidgetPayload::Table {
                columns,
                rows,
                header_row_count,
            } => {
                assert_eq!(columns.len(), 2);
                assert_eq!(columns[0].header, "Name");
                assert_eq!(columns[0].align, eir::TextAlign::Start);
                assert_eq!(columns[1].header, "Score");
                assert_eq!(columns[1].align, eir::TextAlign::Right);
                assert_eq!(*header_row_count, 1);
                assert_eq!(rows.len(), 3);
                assert_eq!(rows[0].cells[0].text, "Name");
                assert_eq!(rows[1].cells[0].text, "Ada");
                assert_eq!(rows[1].cells[1].rowspan, 2);
                assert_eq!(rows[2].cells[0].text, "Bob");
            }
            other => panic!("unexpected payload {other:?}"),
        },
        _ => unreachable!(),
    }
}

#[test]
fn unknown_widget_preserves_opaque_payload_and_fallback() {
    let doc = compile(
        "<body><eir-widget data-type=\"encryb.carousel\" data-version=\"3\" data-payload=\"abc\" aria-label=\"Carousel\" data-reserved-width=\"320\" data-reserved-height=\"180\">fallback text</eir-widget></body>",
        "",
        &mut DefaultCompileHost,
    )
    .unwrap();
    let widget = find(&doc.root, |node| matches!(&node.kind, NodeKind::Custom(_))).unwrap();
    match &widget.kind {
        NodeKind::Custom(custom) => {
            assert_eq!(custom.type_id, "encryb.carousel");
            assert_eq!(custom.schema_version, 3);
            assert_eq!(
                custom.payload,
                WidgetPayload::Opaque {
                    bytes: b"abc".to_vec()
                }
            );
            assert_eq!(custom.fallback.accessible_text, "Carousel");
            assert_eq!(
                custom.fallback.reserved_width,
                Some(Fixed256::from_px(320.0))
            );
            assert_eq!(
                custom.fallback.reserved_height,
                Some(Fixed256::from_px(180.0))
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn form_controls_and_links_map_to_metadata() {
    let doc = compile_ok(
        r##"<body>
          <a id="jump" href="#section">go</a>
          <button type="submit" name="go">Send</button>
          <input type="checkbox" name="agree" checked required placeholder="yes">
          <textarea name="bio" readonly>hello</textarea>
          <select name="color"><option value="r">Red</option><option value="g" selected>Green</option></select>
        </body>"##,
        "",
    );
    let a = element(&doc, "a");
    assert_eq!(a.meta.anchor.as_deref(), Some("jump"));
    assert_eq!(
        a.meta.interaction,
        Some(Interaction::Link {
            href: "#section".to_string()
        })
    );

    let button = element(&doc, "button");
    match &button.meta.interaction {
        Some(Interaction::Control { control }) => {
            assert_eq!(control.kind, ControlKind::Submit);
            assert_eq!(control.name.as_deref(), Some("go"));
        }
        other => panic!("unexpected {other:?}"),
    }

    let input = element(&doc, "input");
    match &input.meta.interaction {
        Some(Interaction::Control { control }) => {
            assert_eq!(control.kind, ControlKind::Checkbox);
            assert!(control.checked);
            assert!(control.required);
            assert_eq!(control.placeholder.as_deref(), Some("yes"));
        }
        other => panic!("unexpected {other:?}"),
    }

    let textarea = element(&doc, "textarea");
    match &textarea.meta.interaction {
        Some(Interaction::Control { control }) => {
            assert_eq!(control.kind, ControlKind::TextArea);
            assert_eq!(control.initial_value.as_deref(), Some("hello"));
            assert!(control.read_only);
        }
        other => panic!("unexpected {other:?}"),
    }

    let select = element(&doc, "select");
    match &select.meta.interaction {
        Some(Interaction::Control { control }) => {
            assert_eq!(control.kind, ControlKind::Select);
            assert_eq!(control.options.len(), 2);
            assert_eq!(control.options[0].label, "Red");
            assert!(!control.options[0].selected);
            assert_eq!(control.options[1].value, "g");
            assert!(control.options[1].selected);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn conditional_priority_orders_later_entries() {
    let doc = compile_ok(
        "<body><div class=\"a b\">x</div></body>",
        r#"
        @media (max-width: 400px) { .a { color: red; } }
        @media (min-width: 100px) { .a.b { color: blue; } }
        "#,
    );
    let div = element(&doc, "div");
    assert_eq!(div.conditional_styles.len(), 2);
    // Higher specificity condition comes later so it wins when both match.
    let last = div.conditional_styles.last().unwrap();
    assert!(
        last.declarations
            .contains(&StyleProperty::Color(Color::rgba(0, 0, 255, 255)))
    );
}

#[test]
fn warnings_reported_without_failing() {
    let report = compile_report(
        "<body><p style=\"unknown-prop: 1; color: red\">x</p></body>",
        "div { bogus: 1; }",
        &mut DefaultCompileHost,
    )
    .unwrap();
    assert!(report.warnings.iter().any(
        |w| w.contains("unsupported CSS property `unknown-prop`") || w.contains("unknown-prop")
    ));
}

#[test]
fn custom_ua_css_option() {
    let doc = compile_report_with_options(
        "<body><p>hi</p></body>",
        "",
        &mut DefaultCompileHost,
        &CompileOptions {
            user_agent_css: Some("p { color: #00ff00; }".to_string()),
        },
    )
    .unwrap()
    .document;
    assert_eq!(element(&doc, "p").style.color, Color::rgba(0, 255, 0, 255));
}

#[test]
fn rejects_scripts_handlers_urls_and_animations() {
    let cases: &[(&str, &str)] = &[
        ("<body><script>alert(1)</script></body>", ""),
        ("<body><div onclick=\"x()\">a</div></body>", ""),
        ("<body><a href=\" javascript:alert(1)\">x</a></body>", ""),
        ("<body><iframe src=\"x\"></iframe></body>", ""),
        ("<body><link rel=\"stylesheet\" href=\"x.css\"></body>", ""),
        ("<body><img src=\"javascript:alert(1)\"></body>", ""),
        ("<body><p>x</p></body>", "@import url(x.css);"),
        (
            "<body><p>x</p></body>",
            "@keyframes spin { from { opacity: 0; } to { opacity: 1; } }",
        ),
        (
            "<body><p>x</p></body>",
            "p { animation: spin 1s infinite; }",
        ),
        ("<body><p style=\"transition: color 1s\">x</p></body>", ""),
    ];
    for (html, css) in cases {
        let result = compile(html, css, &mut DefaultCompileHost);
        assert!(
            matches!(
                result,
                Err(CompileError::UnsupportedHtml(_)) | Err(CompileError::UnsupportedCss(_))
            ),
            "expected rejection for html={html:?} css={css:?}, got {result:?}"
        );
    }
}

#[test]
fn invalid_widget_markup_is_rejected() {
    let err = compile(
        "<body><eir-gallery data-columns=\"0\"><img src=\"x\"></eir-gallery></body>",
        "",
        &mut DefaultCompileHost,
    )
    .unwrap_err();
    assert!(matches!(err, CompileError::InvalidMarkup(_)));

    let err = compile(
        "<body><eir-table><table><tr><td colspan=\"0\">x</td></tr></table></eir-table></body>",
        "",
        &mut DefaultCompileHost,
    )
    .unwrap_err();
    assert!(matches!(err, CompileError::InvalidMarkup(_)));
}

#[test]
fn comma_selector_lists_apply_to_each_selector() {
    let doc = compile_ok(
        "<body><p>a</p><span>b</span><div>c</div></body>",
        "p, span { color: #112233; }",
    );
    let p = element(&doc, "p");
    let span = element(&doc, "span");
    let div = element(&doc, "div");
    assert_eq!(p.style.color, Color::rgba(0x11, 0x22, 0x33, 255));
    assert_eq!(span.style.color, Color::rgba(0x11, 0x22, 0x33, 255));
    assert_eq!(div.style.color, Color::BLACK);
}

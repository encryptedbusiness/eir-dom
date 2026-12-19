mod support;

use eir::*;

fn assert_roundtrip(document: &EirDocument) {
    let json = document.to_json().expect("canonical JSON");
    let from_json = EirDocument::from_json(&json).expect("parse JSON");
    assert_eq!(&from_json, document);
    let binary = document.encode().expect("encode binary");
    let decoded = EirDocument::decode(&binary).expect("decode binary");
    assert_eq!(&decoded, document);
    assert_eq!(decoded.to_json().unwrap(), json);
    assert_eq!(decoded.encode().unwrap(), binary);
}

fn doc_with_style(style: Style) -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", Vec::new()).with_style(style),
    }
}

fn doc_with_property(property: StyleProperty) -> EirDocument {
    let mut style = Style::default();
    style.set_property(property);
    doc_with_style(style)
}

fn doc_with_child(child: Node) -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", vec![child]),
    }
}

fn doc_with_conditional(condition: Condition, declarations: Vec<StyleProperty>) -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", Vec::new()).with_conditional_styles(vec![ConditionalStyle {
            condition,
            declarations,
        }]),
    }
}

fn custom_doc(widget: CustomWidget) -> EirDocument {
    doc_with_child(Node::custom(widget))
}

#[test]
fn every_style_fieldless_enum_variant_roundtrips() {
    macro_rules! check_prop_enum {
        ($property:ident, $ty:ident) => {
            for variant in $ty::ALL {
                assert_roundtrip(&doc_with_property(StyleProperty::$property(*variant)));
            }
        };
    }
    macro_rules! check_edges_enum {
        ($property:ident, $ty:ident) => {
            for variant in $ty::ALL {
                assert_roundtrip(&doc_with_property(StyleProperty::$property(Edges::splat(
                    *variant,
                ))));
            }
        };
    }

    check_prop_enum!(Display, Display);
    check_prop_enum!(Position, Position);
    check_prop_enum!(BoxSizing, BoxSizing);
    check_edges_enum!(BorderStyle, BorderStyle);
    check_prop_enum!(OverflowX, Overflow);
    check_prop_enum!(OverflowY, Overflow);
    check_prop_enum!(Visibility, Visibility);
    check_prop_enum!(FlexDirection, FlexDirection);
    check_prop_enum!(FlexWrap, FlexWrap);
    check_prop_enum!(JustifyContent, JustifyContent);
    check_prop_enum!(AlignItems, AlignItems);
    check_prop_enum!(AlignSelf, AlignSelf);
    check_prop_enum!(AlignContent, AlignContent);
    check_prop_enum!(GridAutoFlow, GridAutoFlow);
    check_prop_enum!(Float, Float);
    check_prop_enum!(Clear, Clear);
    check_prop_enum!(FontStyle, FontStyle);
    check_prop_enum!(TextAlign, TextAlign);
    check_prop_enum!(TextTransform, TextTransform);
    check_prop_enum!(WhiteSpace, WhiteSpace);
    check_prop_enum!(WordBreak, WordBreak);
    check_prop_enum!(OverflowWrap, OverflowWrap);
    check_prop_enum!(Direction, Direction);
    check_prop_enum!(BackgroundRepeat, BackgroundRepeat);
    check_prop_enum!(ContainerType, ContainerType);
}

#[test]
fn every_data_and_struct_style_value_roundtrips() {
    for length in [
        Length::Px(Fixed256::from_px(1.5)),
        Length::Percent(Fixed256::from_number(50.0)),
        Length::Em(Fixed256::from_number(2.0)),
        Length::Rem(Fixed256::from_number(3.0)),
        Length::Ch(Fixed256::from_number(4.0)),
        Length::Vw(Fixed256::from_number(25.0)),
        Length::Vh(Fixed256::from_number(75.0)),
        Length::Vmin(Fixed256::from_number(10.0)),
        Length::Vmax(Fixed256::from_number(20.0)),
        Length::px(-4.0),
        Length::zero(),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::Width(Dimension::Length(
            length,
        ))));
    }

    for dimension in [Dimension::Auto, Dimension::Length(Length::px(12.0))] {
        assert_roundtrip(&doc_with_property(StyleProperty::Height(dimension)));
    }

    for line_height in [
        LineHeight::Normal,
        LineHeight::Number(Fixed256::from_number(1.5)),
        LineHeight::Length(Length::px(22.0)),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::LineHeight(line_height)));
    }

    for vertical_align in [
        VerticalAlign::Baseline,
        VerticalAlign::Top,
        VerticalAlign::Middle,
        VerticalAlign::Bottom,
        VerticalAlign::TextTop,
        VerticalAlign::TextBottom,
        VerticalAlign::Sub,
        VerticalAlign::Super,
        VerticalAlign::Length(Length::px(3.0)),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::VerticalAlign(
            vertical_align,
        )));
    }

    for track in [
        GridTrack::Fixed(Length::px(80.0)),
        GridTrack::Auto,
        GridTrack::MinContent,
        GridTrack::MaxContent,
        GridTrack::Fr(Fixed256::new(384)),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::GridTemplateColumns(
            vec![track],
        )));
    }

    for placement in [
        GridPlacement::Auto,
        GridPlacement::Line(-2),
        GridPlacement::Span(3),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::GridColumn(GridLine {
            start: placement,
            end: placement,
        })));
    }

    for family in [
        FontFamily::Named("Inter".to_owned()),
        FontFamily::Generic(GenericFontFamily::Serif),
        FontFamily::Generic(GenericFontFamily::SansSerif),
        FontFamily::Generic(GenericFontFamily::Monospace),
        FontFamily::Generic(GenericFontFamily::Cursive),
        FontFamily::Generic(GenericFontFamily::Fantasy),
        FontFamily::Generic(GenericFontFamily::SystemUi),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::FontFamily(vec![
            family.clone(),
        ])));
    }

    for size in [
        BackgroundSize::Auto,
        BackgroundSize::Cover,
        BackgroundSize::Contain,
        BackgroundSize::Explicit {
            width: Length::px(120.0),
            height: Length::percent(80.0),
        },
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::BackgroundSize(size)));
    }

    for decoration in [
        TextDecoration::default(),
        TextDecoration {
            underline: true,
            overline: false,
            line_through: false,
            color: None,
        },
        TextDecoration {
            underline: false,
            overline: true,
            line_through: false,
            color: Some(Color::WHITE),
        },
        TextDecoration {
            underline: false,
            overline: false,
            line_through: true,
            color: Some(Color::rgba(1, 2, 3, 4)),
        },
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::TextDecoration(
            decoration,
        )));
    }

    for position in [
        Position2D::center(),
        Position2D {
            x: Length::percent(10.0),
            y: Length::px(24.0),
        },
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::BackgroundPosition(
            position,
        )));
    }

    for weight in [FontWeight::NORMAL, FontWeight::BOLD, FontWeight(950)] {
        assert_roundtrip(&doc_with_property(StyleProperty::FontWeight(weight)));
    }

    for color in [
        Color::TRANSPARENT,
        Color::BLACK,
        Color::WHITE,
        Color::rgba(12, 34, 56, 78),
    ] {
        assert_roundtrip(&doc_with_property(StyleProperty::Color(color)));
        assert_roundtrip(&doc_with_property(StyleProperty::BackgroundColor(color)));
        assert_roundtrip(&doc_with_property(StyleProperty::BorderColor(Edges::new(
            color,
            Color::BLACK,
            Color::WHITE,
            Color::TRANSPARENT,
        ))));
    }

    for ratio in [AspectRatio::new(16, 9), AspectRatio::new(1, 1)] {
        assert_roundtrip(&doc_with_property(StyleProperty::AspectRatio(Some(ratio))));
    }
    assert_roundtrip(&doc_with_property(StyleProperty::AspectRatio(None)));
    assert_roundtrip(&doc_with_property(StyleProperty::Opacity(Fixed256::ONE)));
    assert_roundtrip(&doc_with_property(StyleProperty::Opacity(Fixed256::ZERO)));

    assert_roundtrip(&doc_with_property(StyleProperty::Inset(Edges::new(
        Dimension::Auto,
        Dimension::Length(Length::px(1.0)),
        Dimension::Auto,
        Dimension::Length(Length::percent(10.0)),
    ))));
    assert_roundtrip(&doc_with_property(StyleProperty::Margin(Edges::new(
        Dimension::Auto,
        Dimension::Length(Length::px(2.0)),
        Dimension::Auto,
        Dimension::Length(Length::px(3.0)),
    ))));
    assert_roundtrip(&doc_with_property(StyleProperty::Padding(Edges::new(
        Length::px(1.0),
        Length::px(2.0),
        Length::px(3.0),
        Length::px(4.0),
    ))));
    assert_roundtrip(&doc_with_property(StyleProperty::BorderRadius(
        Corners::new(
            Length::px(1.0),
            Length::percent(10.0),
            Length::px(3.0),
            Length::px(4.0),
        ),
    )));
}

#[test]
fn every_node_kind_and_image_variant_roundtrips() {
    assert_roundtrip(&doc_with_child(Node::text("text leaf")));

    for fit in ObjectFit::ALL {
        let mut image = ImageNode::new("https://example.test/image.png", "alt");
        image.object_fit = *fit;
        assert_roundtrip(&doc_with_child(Node::image(image)));
    }
    for rendering in ImageRendering::ALL {
        let mut image = ImageNode::new("https://example.test/image.png", "alt");
        image.image_rendering = *rendering;
        assert_roundtrip(&doc_with_child(Node::image(image)));
    }
    assert_roundtrip(&doc_with_child(Node::image(support::rich_image())));
    assert_roundtrip(&doc_with_child(Node::image(ImageNode::new(
        "https://example.test/default.png",
        "",
    ))));

    assert_roundtrip(&support::rich_document());
    assert_roundtrip(&support::opaque_widget_document());
}

#[test]
fn every_custom_widget_payload_and_fallback_state_roundtrips() {
    let gallery_defaults = CustomWidget {
        type_id: GALLERY_TYPE_ID.to_owned(),
        schema_version: GALLERY_SCHEMA_VERSION,
        payload: WidgetPayload::Gallery {
            columns: 1,
            gap: Length::zero(),
            items: Vec::new(),
        },
        fallback: CustomFallback::default(),
    };
    assert_roundtrip(&custom_doc(gallery_defaults));

    let table_defaults = CustomWidget {
        type_id: TABLE_TYPE_ID.to_owned(),
        schema_version: TABLE_SCHEMA_VERSION,
        payload: WidgetPayload::Table {
            columns: Vec::new(),
            rows: Vec::new(),
            header_row_count: 0,
        },
        fallback: CustomFallback::default(),
    };
    assert_roundtrip(&custom_doc(table_defaults));

    for bytes in [Vec::new(), vec![0x00, 0xff, 0x10], vec![0; 64]] {
        let opaque = CustomWidget {
            type_id: "encryb.unknown".to_owned(),
            schema_version: 1,
            payload: WidgetPayload::Opaque { bytes },
            fallback: support::full_fallback(),
        };
        assert_roundtrip(&custom_doc(opaque));
    }

    // A newer schema of a known widget type is preserved opaquely.
    let newer_gallery = CustomWidget {
        type_id: GALLERY_TYPE_ID.to_owned(),
        schema_version: GALLERY_SCHEMA_VERSION + 1,
        payload: WidgetPayload::Opaque {
            bytes: vec![1, 2, 3],
        },
        fallback: support::full_fallback(),
    };
    assert_roundtrip(&custom_doc(newer_gallery));
}

#[test]
fn every_condition_feature_and_enum_variant_roundtrips() {
    let declaration = vec![StyleProperty::Display(Display::None)];

    for condition in [
        Condition::Always,
        Condition::Not(Box::new(Condition::Always)),
        Condition::All(vec![Condition::Always]),
        Condition::Any(vec![Condition::Always]),
        Condition::Media(support::rich_media_query()),
        Condition::Container(support::rich_container_query()),
    ] {
        assert_roundtrip(&doc_with_conditional(condition, declaration.clone()));
    }

    assert_roundtrip(&doc_with_conditional(Condition::Always, Vec::new()));

    let node = Node::element("div", Vec::new()).with_conditional_styles(vec![
        ConditionalStyle {
            condition: Condition::Always,
            declarations: vec![StyleProperty::Display(Display::Flex)],
        },
        ConditionalStyle {
            condition: Condition::Not(Box::new(Condition::Always)),
            declarations: Vec::new(),
        },
    ]);
    assert_roundtrip(&EirDocument {
        metadata: DocumentMetadata::default(),
        root: node,
    });

    // Media feature variants and their fieldless enums.
    let mut media_features = vec![
        MediaFeature::Width {
            op: CompareOp::Less,
            value: Fixed256::from_whole_px(300),
        },
        MediaFeature::Height {
            op: CompareOp::LessOrEqual,
            value: Fixed256::from_whole_px(500),
        },
        MediaFeature::AspectRatio {
            op: CompareOp::Equal,
            ratio: AspectRatio::new(1, 1),
        },
        MediaFeature::Orientation {
            orientation: Orientation::Portrait,
        },
        MediaFeature::Resolution {
            op: CompareOp::GreaterOrEqual,
            dppx: Fixed256::from_number(1.5),
        },
        MediaFeature::PrefersColorScheme {
            scheme: PreferredColorScheme::Light,
        },
        MediaFeature::PrefersReducedMotion {
            preference: ReducedMotionPreference::NoPreference,
        },
    ];
    for op in CompareOp::ALL {
        media_features.push(MediaFeature::Width {
            op: *op,
            value: Fixed256::from_whole_px(400),
        });
    }
    for orientation in Orientation::ALL {
        media_features.push(MediaFeature::Orientation {
            orientation: *orientation,
        });
    }
    for scheme in PreferredColorScheme::ALL {
        media_features.push(MediaFeature::PrefersColorScheme { scheme: *scheme });
    }
    for preference in ReducedMotionPreference::ALL {
        media_features.push(MediaFeature::PrefersReducedMotion {
            preference: *preference,
        });
    }
    assert_roundtrip(&doc_with_conditional(
        Condition::Media(MediaQuery {
            media_type: None,
            features: Vec::new(),
        }),
        declaration.clone(),
    ));
    for media_type in MediaType::ALL {
        assert_roundtrip(&doc_with_conditional(
            Condition::Media(MediaQuery {
                media_type: Some(*media_type),
                features: Vec::new(),
            }),
            declaration.clone(),
        ));
    }
    for feature in media_features {
        assert_roundtrip(&doc_with_conditional(
            Condition::Media(MediaQuery {
                media_type: None,
                features: vec![feature],
            }),
            declaration.clone(),
        ));
    }
    assert_roundtrip(&doc_with_conditional(
        Condition::Media(MediaQuery {
            media_type: None,
            features: Vec::new(),
        }),
        declaration.clone(),
    ));

    // Container feature variants and their fieldless enums.
    let mut container_features = vec![
        ContainerFeature::Width {
            op: CompareOp::Less,
            value: Length::px(100.0),
        },
        ContainerFeature::Height {
            op: CompareOp::LessOrEqual,
            value: Length::px(200.0),
        },
        ContainerFeature::InlineSize {
            op: CompareOp::Equal,
            value: Length::percent(50.0),
        },
        ContainerFeature::BlockSize {
            op: CompareOp::GreaterOrEqual,
            value: Length::Vw(Fixed256::from_number(10.0)),
        },
        ContainerFeature::AspectRatio {
            op: CompareOp::Greater,
            ratio: AspectRatio::new(4, 3),
        },
        ContainerFeature::Orientation {
            orientation: Orientation::Landscape,
        },
    ];
    for orientation in Orientation::ALL {
        container_features.push(ContainerFeature::Orientation {
            orientation: *orientation,
        });
    }
    for feature in container_features {
        assert_roundtrip(&doc_with_conditional(
            Condition::Container(ContainerQuery {
                name: Some("card".to_owned()),
                features: vec![feature],
            }),
            declaration.clone(),
        ));
    }
    assert_roundtrip(&doc_with_conditional(
        Condition::Container(ContainerQuery {
            name: None,
            features: Vec::new(),
        }),
        declaration.clone(),
    ));
}

#[test]
fn every_control_and_interaction_variant_roundtrips() {
    let base_control = Control {
        kind: ControlKind::Button,
        name: None,
        initial_value: None,
        placeholder: None,
        checked: false,
        disabled: false,
        read_only: false,
        required: false,
        options: Vec::new(),
    };

    for kind in ControlKind::ALL {
        let mut control = base_control.clone();
        control.kind = *kind;
        let document = doc_with_child(Node::element("div", Vec::new()).with_meta(NodeMeta {
            interaction: Some(Interaction::Control { control }),
            ..NodeMeta::default()
        }));
        assert_roundtrip(&document);
    }

    let link_document = doc_with_child(Node::element("a", Vec::new()).with_meta(NodeMeta {
        interaction: Some(Interaction::Link {
            href: "https://example.test".to_owned(),
        }),
        anchor: Some("here".to_owned()),
        accessibility: Accessibility {
            role: Some("link".to_owned()),
            label: Some("Example".to_owned()),
            description: Some("Go to example".to_owned()),
            hidden: true,
        },
    }));
    assert_roundtrip(&link_document);

    let rich_control_document =
        doc_with_child(Node::element("select", Vec::new()).with_meta(NodeMeta {
            interaction: Some(Interaction::Control {
                control: support::rich_control(),
            }),
            ..NodeMeta::default()
        }));
    assert_roundtrip(&rich_control_document);

    // Default metadata and each optional field independently.
    assert_roundtrip(&doc_with_child(Node::element("div", Vec::new())));
    for meta in [
        NodeMeta {
            accessibility: Accessibility {
                role: Some("button".to_owned()),
                ..Accessibility::default()
            },
            ..NodeMeta::default()
        },
        NodeMeta {
            accessibility: Accessibility {
                label: Some("Label".to_owned()),
                ..Accessibility::default()
            },
            ..NodeMeta::default()
        },
        NodeMeta {
            accessibility: Accessibility {
                description: Some("Description".to_owned()),
                ..Accessibility::default()
            },
            ..NodeMeta::default()
        },
        NodeMeta {
            accessibility: Accessibility {
                hidden: true,
                ..Accessibility::default()
            },
            ..NodeMeta::default()
        },
        NodeMeta {
            anchor: Some("anchor".to_owned()),
            ..NodeMeta::default()
        },
    ] {
        assert_roundtrip(&doc_with_child(
            Node::element("div", Vec::new()).with_meta(meta),
        ));
    }

    // Each control optional field / flag independently.
    for control in [
        Control {
            name: Some("name".to_owned()),
            ..base_control.clone()
        },
        Control {
            initial_value: Some("value".to_owned()),
            ..base_control.clone()
        },
        Control {
            placeholder: Some("placeholder".to_owned()),
            ..base_control.clone()
        },
        Control {
            checked: true,
            ..base_control.clone()
        },
        Control {
            disabled: true,
            ..base_control.clone()
        },
        Control {
            read_only: true,
            ..base_control.clone()
        },
        Control {
            required: true,
            ..base_control.clone()
        },
        Control {
            options: vec![ControlOption {
                label: "A".to_owned(),
                value: "a".to_owned(),
                selected: true,
            }],
            ..base_control.clone()
        },
    ] {
        let document = doc_with_child(Node::element("div", Vec::new()).with_meta(NodeMeta {
            interaction: Some(Interaction::Control { control }),
            ..NodeMeta::default()
        }));
        assert_roundtrip(&document);
    }
}

#[test]
fn every_document_metadata_state_roundtrips() {
    for direction in Direction::ALL {
        for (title, language) in [
            (None, None),
            (Some("Title".to_owned()), None),
            (None, Some("en".to_owned())),
            (Some("Title".to_owned()), Some("ne-Latn".to_owned())),
        ] {
            let document = EirDocument {
                metadata: DocumentMetadata {
                    title,
                    language,
                    direction: *direction,
                },
                root: Node::element("div", Vec::new()),
            };
            assert_roundtrip(&document);
        }
    }
}

#[test]
fn fixed_point_helpers_use_256ths() {
    assert_eq!(Fixed256::ZERO.raw(), 0);
    assert_eq!(Fixed256::ONE.raw(), 256);
    assert_eq!(Fixed256::from_px(1.5).raw(), 384);
    assert_eq!(Fixed256::from_number(50.0).raw(), 12800);
    assert_eq!(Fixed256::from_whole_px(3).raw(), 768);
    assert_eq!(Fixed256::new(128).to_number(), 0.5);
    assert_eq!(
        Length::percent(100.0),
        Length::Percent(Fixed256::new(25600))
    );
}

#![allow(dead_code)]

use eir::*;

/// A minimal document with every field left at its default where possible.
pub fn minimal_document() -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", Vec::new()),
    }
}

/// Every style property set to a non-default value, in property declaration
/// order. The exhaustive tests assert this covers all `StyleProperty::NAMES`.
pub fn non_default_style_properties() -> Vec<StyleProperty> {
    vec![
        StyleProperty::Display(Display::Flex),
        StyleProperty::Position(Position::Absolute),
        StyleProperty::BoxSizing(BoxSizing::BorderBox),
        StyleProperty::Width(Dimension::Length(Length::percent(50.0))),
        StyleProperty::Height(Dimension::Length(Length::Vh(Fixed256::from_number(50.0)))),
        StyleProperty::MinWidth(Dimension::Length(Length::Em(Fixed256::from_number(2.0)))),
        StyleProperty::MinHeight(Dimension::Length(Length::Rem(Fixed256::from_number(1.0)))),
        StyleProperty::MaxWidth(Dimension::Length(Length::Ch(Fixed256::from_number(20.0)))),
        StyleProperty::MaxHeight(Dimension::Length(Length::px(500.0))),
        StyleProperty::Inset(Edges::new(
            Dimension::Length(Length::percent(10.0)),
            Dimension::Length(Length::Vmin(Fixed256::from_number(5.0))),
            Dimension::Length(Length::Vmax(Fixed256::from_number(5.0))),
            Dimension::Length(Length::px(4.0)),
        )),
        StyleProperty::Margin(Edges::new(
            Dimension::Auto,
            Dimension::Length(Length::px(8.0)),
            Dimension::Auto,
            Dimension::Length(Length::px(16.0)),
        )),
        StyleProperty::Padding(Edges::new(
            Length::px(1.0),
            Length::px(2.0),
            Length::px(3.0),
            Length::px(4.0),
        )),
        StyleProperty::BorderWidth(Edges::new(
            Length::px(1.0),
            Length::px(2.0),
            Length::px(3.0),
            Length::px(4.0),
        )),
        StyleProperty::BorderStyle(Edges::new(
            BorderStyle::Solid,
            BorderStyle::Dashed,
            BorderStyle::Dotted,
            BorderStyle::Double,
        )),
        StyleProperty::BorderColor(Edges::new(
            Color::rgba(1, 2, 3, 4),
            Color::rgba(5, 6, 7, 8),
            Color::rgba(9, 10, 11, 12),
            Color::rgba(13, 14, 15, 16),
        )),
        StyleProperty::BorderRadius(Corners::new(
            Length::px(2.0),
            Length::percent(10.0),
            Length::px(6.0),
            Length::px(8.0),
        )),
        StyleProperty::OverflowX(Overflow::Hidden),
        StyleProperty::OverflowY(Overflow::Auto),
        StyleProperty::Visibility(Visibility::Hidden),
        StyleProperty::Opacity(Fixed256::new(128)),
        StyleProperty::ZIndex(Some(-3)),
        StyleProperty::FlexDirection(FlexDirection::ColumnReverse),
        StyleProperty::FlexWrap(FlexWrap::WrapReverse),
        StyleProperty::JustifyContent(JustifyContent::SpaceBetween),
        StyleProperty::AlignItems(AlignItems::Center),
        StyleProperty::AlignSelf(AlignSelf::FlexEnd),
        StyleProperty::AlignContent(AlignContent::SpaceAround),
        StyleProperty::RowGap(Length::px(4.0)),
        StyleProperty::ColumnGap(Length::px(8.0)),
        StyleProperty::FlexGrow(Fixed256::ONE),
        StyleProperty::FlexShrink(Fixed256::ZERO),
        StyleProperty::FlexBasis(Dimension::Length(Length::px(100.0))),
        StyleProperty::Order(2),
        StyleProperty::GridTemplateColumns(vec![
            GridTrack::Fixed(Length::px(100.0)),
            GridTrack::Fr(Fixed256::ONE),
            GridTrack::Auto,
            GridTrack::MinContent,
            GridTrack::MaxContent,
        ]),
        StyleProperty::GridTemplateRows(vec![
            GridTrack::Fixed(Length::percent(25.0)),
            GridTrack::Fr(Fixed256::new(512)),
        ]),
        StyleProperty::GridAutoFlow(GridAutoFlow::ColumnDense),
        StyleProperty::GridColumn(GridLine {
            start: GridPlacement::Line(2),
            end: GridPlacement::Span(3),
        }),
        StyleProperty::GridRow(GridLine {
            start: GridPlacement::Span(2),
            end: GridPlacement::Line(-1),
        }),
        StyleProperty::Float(Float::Left),
        StyleProperty::Clear(Clear::Both),
        StyleProperty::AspectRatio(Some(AspectRatio::new(16, 9))),
        StyleProperty::FontFamily(vec![
            FontFamily::Named("Inter".to_owned()),
            FontFamily::Generic(GenericFontFamily::Serif),
            FontFamily::Named("Fallback".to_owned()),
        ]),
        StyleProperty::FontSize(Length::Em(Fixed256::from_number(1.5))),
        StyleProperty::FontWeight(FontWeight(700)),
        StyleProperty::FontStyle(FontStyle::Italic),
        StyleProperty::LineHeight(LineHeight::Number(Fixed256::from_number(1.5))),
        StyleProperty::LetterSpacing(Length::px(0.5)),
        StyleProperty::WordSpacing(Length::px(2.0)),
        StyleProperty::TextAlign(TextAlign::Center),
        StyleProperty::TextDecoration(TextDecoration {
            underline: true,
            overline: true,
            line_through: true,
            color: Some(Color::rgba(200, 100, 50, 255)),
        }),
        StyleProperty::TextTransform(TextTransform::Uppercase),
        StyleProperty::WhiteSpace(WhiteSpace::PreWrap),
        StyleProperty::WordBreak(WordBreak::BreakWord),
        StyleProperty::OverflowWrap(OverflowWrap::Anywhere),
        StyleProperty::Direction(Direction::Rtl),
        StyleProperty::TextIndent(Length::px(12.0)),
        StyleProperty::VerticalAlign(VerticalAlign::Middle),
        StyleProperty::Color(Color::rgba(1, 2, 3, 4)),
        StyleProperty::BackgroundColor(Color::rgba(10, 20, 30, 255)),
        StyleProperty::BackgroundImage(Some("https://example.test/bg.png".to_owned())),
        StyleProperty::BackgroundRepeat(BackgroundRepeat::NoRepeat),
        StyleProperty::BackgroundPosition(Position2D {
            x: Length::percent(10.0),
            y: Length::px(5.0),
        }),
        StyleProperty::BackgroundSize(BackgroundSize::Explicit {
            width: Length::px(100.0),
            height: Length::percent(50.0),
        }),
        StyleProperty::ContainerType(ContainerType::Size),
        StyleProperty::ContainerName(Some("card".to_owned())),
    ]
}

pub fn non_default_style() -> Style {
    let mut style = Style::default();
    for property in non_default_style_properties() {
        style.set_property(property);
    }
    style
}

pub fn full_fallback() -> CustomFallback {
    CustomFallback {
        accessible_text: "Fallback content".to_owned(),
        description: Some("Placeholder for an unavailable widget".to_owned()),
        reserved_width: Some(Fixed256::from_whole_px(320)),
        reserved_height: Some(Fixed256::from_whole_px(180)),
        aspect_ratio: Some(AspectRatio::new(16, 9)),
    }
}

pub fn rich_style() -> Style {
    non_default_style()
}

pub fn rich_image() -> ImageNode {
    ImageNode {
        source: "https://example.test/photo.jpg".to_owned(),
        alt: "A photo".to_owned(),
        intrinsic_size: Some(Size2D::new(
            Fixed256::from_whole_px(640),
            Fixed256::from_whole_px(480),
        )),
        object_fit: ObjectFit::Cover,
        object_position: Position2D {
            x: Length::percent(25.0),
            y: Length::percent(75.0),
        },
        image_rendering: ImageRendering::Pixelated,
    }
}

pub fn rich_media_query() -> MediaQuery {
    MediaQuery {
        media_type: Some(MediaType::Screen),
        features: vec![
            MediaFeature::Width {
                op: CompareOp::LessOrEqual,
                value: Fixed256::from_whole_px(600),
            },
            MediaFeature::Height {
                op: CompareOp::GreaterOrEqual,
                value: Fixed256::from_whole_px(400),
            },
            MediaFeature::AspectRatio {
                op: CompareOp::Equal,
                ratio: AspectRatio::new(16, 9),
            },
            MediaFeature::Orientation {
                orientation: Orientation::Landscape,
            },
            MediaFeature::Resolution {
                op: CompareOp::Greater,
                dppx: Fixed256::from_number(2.0),
            },
            MediaFeature::PrefersColorScheme {
                scheme: PreferredColorScheme::Dark,
            },
            MediaFeature::PrefersReducedMotion {
                preference: ReducedMotionPreference::Reduce,
            },
        ],
    }
}

pub fn rich_container_query() -> ContainerQuery {
    ContainerQuery {
        name: Some("card".to_owned()),
        features: vec![
            ContainerFeature::Width {
                op: CompareOp::Less,
                value: Length::px(300.0),
            },
            ContainerFeature::Height {
                op: CompareOp::Greater,
                value: Length::px(200.0),
            },
            ContainerFeature::InlineSize {
                op: CompareOp::LessOrEqual,
                value: Length::px(280.0),
            },
            ContainerFeature::BlockSize {
                op: CompareOp::GreaterOrEqual,
                value: Length::px(180.0),
            },
            ContainerFeature::AspectRatio {
                op: CompareOp::Equal,
                ratio: AspectRatio::new(4, 3),
            },
            ContainerFeature::Orientation {
                orientation: Orientation::Portrait,
            },
        ],
    }
}

pub fn rich_control() -> Control {
    Control {
        kind: ControlKind::Select,
        name: Some("choice".to_owned()),
        initial_value: Some("two".to_owned()),
        placeholder: Some("Pick one".to_owned()),
        checked: true,
        disabled: true,
        read_only: true,
        required: true,
        options: vec![
            ControlOption {
                label: "One".to_owned(),
                value: "one".to_owned(),
                selected: false,
            },
            ControlOption {
                label: "Two".to_owned(),
                value: "two".to_owned(),
                selected: true,
            },
        ],
    }
}

/// A document exercising every node kind, custom widget payload, condition
/// shape, interaction kind, metadata field, and non-default style field.
pub fn rich_document() -> EirDocument {
    let rich_meta = NodeMeta {
        accessibility: Accessibility {
            role: Some("main".to_owned()),
            label: Some("Main content".to_owned()),
            description: Some("The primary article".to_owned()),
            hidden: true,
        },
        interaction: Some(Interaction::Control {
            control: rich_control(),
        }),
        anchor: Some("top".to_owned()),
    };

    let rich_conditions = vec![
        ConditionalStyle {
            condition: Condition::Media(rich_media_query()),
            declarations: vec![
                StyleProperty::Display(Display::None),
                StyleProperty::FontSize(Length::px(14.0)),
                StyleProperty::BackgroundColor(Color::rgba(250, 250, 250, 255)),
            ],
        },
        ConditionalStyle {
            condition: Condition::Container(rich_container_query()),
            declarations: vec![
                StyleProperty::ColumnGap(Length::px(12.0)),
                StyleProperty::Padding(Edges::new(
                    Length::px(4.0),
                    Length::px(8.0),
                    Length::px(4.0),
                    Length::px(8.0),
                )),
            ],
        },
        ConditionalStyle {
            condition: Condition::Any(vec![
                Condition::Always,
                Condition::Not(Box::new(Condition::All(vec![Condition::Media(
                    MediaQuery {
                        media_type: None,
                        features: vec![MediaFeature::Orientation {
                            orientation: Orientation::Portrait,
                        }],
                    },
                )]))),
            ]),
            declarations: vec![StyleProperty::Visibility(Visibility::Hidden)],
        },
    ];

    let gallery = CustomWidget {
        type_id: GALLERY_TYPE_ID.to_owned(),
        schema_version: GALLERY_SCHEMA_VERSION,
        payload: WidgetPayload::Gallery {
            columns: 2,
            gap: Length::px(8.0),
            items: vec![
                GalleryItem {
                    image: rich_image(),
                    caption: Some("First".to_owned()),
                    link: Some("https://example.test/first".to_owned()),
                },
                GalleryItem {
                    image: ImageNode::new("https://example.test/plain.png", ""),
                    caption: None,
                    link: None,
                },
            ],
        },
        fallback: full_fallback(),
    };

    let table = CustomWidget {
        type_id: TABLE_TYPE_ID.to_owned(),
        schema_version: TABLE_SCHEMA_VERSION,
        payload: WidgetPayload::Table {
            columns: vec![
                TableColumn {
                    header: "Name".to_owned(),
                    width: Some(Length::px(180.0)),
                    align: TextAlign::Start,
                },
                TableColumn {
                    header: "Value".to_owned(),
                    width: None,
                    align: TextAlign::Center,
                },
            ],
            rows: vec![
                TableRow {
                    cells: vec![
                        TableCell {
                            text: "Alpha".to_owned(),
                            colspan: 1,
                            rowspan: 1,
                        },
                        TableCell {
                            text: "One".to_owned(),
                            colspan: 1,
                            rowspan: 1,
                        },
                    ],
                },
                TableRow {
                    cells: vec![TableCell {
                        text: "Merged".to_owned(),
                        colspan: 2,
                        rowspan: 2,
                    }],
                },
            ],
            header_row_count: 1,
        },
        fallback: CustomFallback {
            accessible_text: "A table".to_owned(),
            ..CustomFallback::default()
        },
    };

    let opaque = CustomWidget {
        type_id: "encryb.future-widget".to_owned(),
        schema_version: 7,
        payload: WidgetPayload::Opaque {
            bytes: vec![0x00, 0x01, 0xfe, 0xff],
        },
        fallback: full_fallback(),
    };

    let link_node = Node::element(
        "a",
        vec![Node::text("Hello, Encryb!").with_style(Style {
            font_family: vec![
                FontFamily::Named("Inter".to_owned()),
                FontFamily::Generic(GenericFontFamily::SansSerif),
            ],
            color: Color::rgba(10, 20, 30, 255),
            ..Style::default()
        })],
    )
    .with_meta(NodeMeta {
        accessibility: Accessibility::default(),
        interaction: Some(Interaction::Link {
            href: "https://example.test/article".to_owned(),
        }),
        anchor: Some("article".to_owned()),
    });

    let image_node = Node::image(rich_image());

    let root = Node::element(
        "main",
        vec![
            Node::element("section", vec![link_node, image_node]),
            Node::custom(gallery),
            Node::custom(table),
            Node::custom(opaque),
            Node::element("div", Vec::new()),
        ],
    )
    .with_style(rich_style())
    .with_conditional_styles(rich_conditions)
    .with_meta(rich_meta);

    EirDocument {
        metadata: DocumentMetadata {
            title: Some("Rich fixture".to_owned()),
            language: Some("en".to_owned()),
            direction: Direction::Rtl,
        },
        root,
    }
}

/// A more realistic article-shaped document: the rich fixture plus many
/// paragraphs sharing one resolved paragraph style (as a compiled stylesheet
/// would produce).
pub fn article_document() -> EirDocument {
    let mut document = rich_document();
    let paragraph_style = Style {
        font_family: vec![
            FontFamily::Named("Inter".to_owned()),
            FontFamily::Generic(GenericFontFamily::SansSerif),
        ],
        font_size: Length::px(15.0),
        line_height: LineHeight::Number(Fixed256::from_number(1.5)),
        color: Color::rgba(30, 30, 30, 255),
        margin: Edges::new(
            Dimension::Length(Length::zero()),
            Dimension::Length(Length::zero()),
            Dimension::Length(Length::px(12.0)),
            Dimension::Length(Length::zero()),
        ),
        ..Style::default()
    };
    if let NodeKind::Element(root) = &mut document.root.kind {
        for index in 0..64 {
            root.children.push(
                Node::element(
                    "p",
                    vec![Node::text(format!(
                        "Paragraph {index} with reflowable body copy."
                    ))],
                )
                .with_style(paragraph_style.clone()),
            );
        }
    }
    document
}

pub fn opaque_widget_document() -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element(
            "div",
            vec![Node::custom(CustomWidget {
                type_id: "encryb.unknown-widget".to_owned(),
                schema_version: 9,
                payload: WidgetPayload::Opaque { bytes: Vec::new() },
                fallback: CustomFallback {
                    accessible_text: "Unavailable widget".to_owned(),
                    description: Some("This client does not know this widget type".to_owned()),
                    reserved_width: Some(Fixed256::from_whole_px(240)),
                    reserved_height: None,
                    aspect_ratio: Some(AspectRatio::new(3, 2)),
                },
            })],
        ),
    }
}

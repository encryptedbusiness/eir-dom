mod support;

use eir::*;

fn make_document(root: Node) -> EirDocument {
    EirDocument {
        metadata: DocumentMetadata::default(),
        root,
    }
}

fn px(value: f32) -> Length {
    Length::px(value)
}

fn edge_px(top: f32, right: f32, bottom: f32, left: f32) -> Edges<Length> {
    Edges::new(px(top), px(right), px(bottom), px(left))
}

fn style(mutate: impl FnOnce(&mut Style)) -> Style {
    let mut style = Style::default();
    mutate(&mut style);
    style
}

fn fixed_px(value: Fixed256) -> f32 {
    value.to_px()
}

#[test]
fn block_flex_grid_and_percentages() {
    let with_box = style(|s| {
        s.width = Dimension::Length(Length::percent(50.0));
        s.height = Dimension::Length(px(20.0));
        s.padding = edge_px(5.0, 5.0, 5.0, 5.0);
        s.border_width = edge_px(2.0, 2.0, 2.0, 2.0);
        s.border_style = Edges::splat(BorderStyle::Solid);
    });
    let flex_child = |grow: bool| {
        style(move |s| {
            s.height = if grow {
                Dimension::Auto
            } else {
                Dimension::Length(px(10.0))
            };
            s.width = if grow {
                Dimension::Auto
            } else {
                Dimension::Length(px(50.0))
            };
            s.flex_grow = if grow { Fixed256::ONE } else { Fixed256::ZERO };
        })
    };
    let root = Node::element(
        "div",
        vec![
            Node::element("div", Vec::new()).with_style(with_box),
            Node::element(
                "div",
                vec![
                    Node::element("span", Vec::new()).with_style(flex_child(false)),
                    Node::element("span", Vec::new()).with_style(flex_child(true)),
                ],
            )
            .with_style(style(|s| {
                s.display = Display::Flex;
                s.width = Dimension::Length(px(300.0));
                s.height = Dimension::Length(px(50.0));
                s.column_gap = px(10.0);
            })),
            Node::element(
                "div",
                vec![
                    Node::element("div", Vec::new()).with_style(style(|s| {
                        s.height = Dimension::Length(px(20.0));
                    })),
                    Node::element("div", Vec::new()).with_style(style(|s| {
                        s.height = Dimension::Length(px(20.0));
                    })),
                ],
            )
            .with_style(style(|s| {
                s.display = Display::Grid;
                s.width = Dimension::Length(px(300.0));
                s.grid_template_columns =
                    vec![GridTrack::Fixed(px(100.0)), GridTrack::Fr(Fixed256::ONE)];
            })),
        ],
    )
    .with_style(style(|s| {
        s.width = Dimension::Length(px(400.0));
    }));

    let fragment = layout(&make_document(root), &LayoutOptions::default()).unwrap();
    // Box node 1: 50% width is against the root's 400px content box.
    let boxed = &fragment.boxes[1];
    assert_eq!(fixed_px(boxed.content_rect.width), 200.0);
    assert_eq!(fixed_px(boxed.content_rect.height), 20.0);
    assert_eq!(fixed_px(boxed.border_rect.width), 214.0);
    assert_eq!(fixed_px(boxed.border_rect.height), 34.0);
    assert_eq!(fixed_px(boxed.content_rect.x), 7.0);
    assert_eq!(fixed_px(boxed.content_rect.y), 7.0);

    // Flex node 2 with children 3 and 4.
    let flex = &fragment.boxes[2];
    assert_eq!(fixed_px(flex.border_rect.height), 50.0);
    let fixed = &fragment.boxes[3];
    let grown = &fragment.boxes[4];
    assert_eq!(fixed_px(fixed.border_rect.width), 50.0);
    assert_eq!(fixed_px(grown.border_rect.width), 240.0);
    assert_eq!(
        fixed_px(grown.border_rect.x) - fixed_px(fixed.border_rect.x),
        60.0
    );

    // Grid node 5: 100px + 1fr over 300px = 100px + 200px.
    let grid = &fragment.boxes[5];
    let first = &fragment.boxes[6];
    let second = &fragment.boxes[7];
    assert_eq!(fixed_px(grid.border_rect.width), 300.0);
    assert_eq!(fixed_px(first.border_rect.width), 100.0);
    assert_eq!(fixed_px(second.border_rect.width), 200.0);
    assert_eq!(
        fixed_px(second.border_rect.x) - fixed_px(grid.border_rect.x),
        100.0
    );
}

#[test]
fn text_wrapping_fallback_metrics_and_inline_styles() {
    let text_style = style(|s| {
        s.font_size = px(10.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
    });
    let p = Node::element(
        "p",
        vec![Node::text("hello world hello").with_style(text_style.clone())],
    )
    .with_style(style(|s| {
        s.width = Dimension::Length(px(60.0));
        s.font_size = px(10.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
    }));
    let fragment = layout(&make_document(p), &LayoutOptions::default()).unwrap();
    let text = fragment.boxes[1]
        .text
        .as_ref()
        .expect("text layout on text node");
    assert_eq!(text.text, "hello world hello");
    assert_eq!(text.lines.len(), 2);
    let first = &text.lines[0];
    assert_eq!(fixed_px(first.width), 55.0);
    assert_eq!(fixed_px(first.height), 15.0);
    let first_run = &first.runs[0];
    let glyphs = &first_run.glyphs;
    assert_eq!(glyphs.len(), 11);
    assert_eq!(glyphs[0].glyph_id, 'h' as u32);
    assert_eq!(fixed_px(glyphs[0].advance), 5.0);
    assert_eq!(fixed_px(glyphs[0].x), 0.0);
    assert_eq!(fixed_px(glyphs[1].x), 5.0);
    let second = &text.lines[1];
    assert_eq!(fixed_px(second.width), 25.0);
    assert_eq!(fixed_px(second.y), 15.0);
    assert_eq!(fixed_px(fragment.boxes[0].border_rect.height), 30.0);

    // Inline styles, text-transform, <br>, and whitespace collapsing.
    let normal = style(|s| {
        s.font_size = px(10.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
    });
    let accent = style(|s| {
        s.display = Display::Inline;
        s.font_size = px(20.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
        s.color = Color::rgba(255, 0, 0, 255);
        s.text_decoration.underline = true;
    });
    let accent_text = style(|s| {
        s.font_size = px(20.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
        s.color = Color::rgba(255, 0, 0, 255);
        s.text_decoration.underline = true;
        s.text_transform = TextTransform::Uppercase;
    });
    let rich = Node::element(
        "p",
        vec![
            Node::text("a   ").with_style(normal.clone()),
            Node::element("span", vec![Node::text("bee").with_style(accent_text)])
                .with_style(accent),
            Node::text(" c").with_style(normal.clone()),
            Node::element("br", Vec::new()).with_style(style(|s| {
                s.display = Display::Inline;
            })),
            Node::text("d").with_style(normal.clone()),
        ],
    )
    .with_style(style(|s| {
        s.width = Dimension::Length(px(300.0));
        s.font_size = px(10.0);
        s.line_height = LineHeight::Number(Fixed256::from_number(1.5));
    }));
    let fragment = layout(&make_document(rich), &LayoutOptions::default()).unwrap();
    let first_text = fragment.boxes[1].text.as_ref().unwrap();
    assert_eq!(first_text.text, "a ");
    assert_eq!(first_text.lines.len(), 1);
    let accent_layout = fragment.boxes[3].text.as_ref().unwrap();
    assert_eq!(accent_layout.text, "BEE");
    let accent_run = &accent_layout.lines[0].runs[0];
    assert!(accent_run.underline);
    assert_eq!(accent_run.color, Color::rgba(255, 0, 0, 255));
    assert_eq!(fixed_px(accent_run.font_size), 20.0);
    // "a "(5px) + "BEE"(30px) + " c"(10px) = 45px before the break.
    let last_text = fragment.boxes[6].text.as_ref().unwrap();
    assert_eq!(fixed_px(last_text.lines[0].x), 0.0);
    assert_eq!(fixed_px(last_text.lines[0].y), 30.0);
    assert_eq!(fixed_px(fragment.boxes[0].border_rect.height), 45.0);
}

#[test]
fn host_fonts_shape_deterministically_and_invalid_fonts_fall_back() {
    let root = Node::element(
        "p",
        vec![Node::text("•").with_style(style(|s| {
            s.font_size = px(24.0);
            s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
        }))],
    )
    .with_style(style(|s| {
        s.width = Dimension::Length(px(100.0));
        s.font_size = px(24.0);
    }));
    let document = make_document(root);
    let font_bytes = include_bytes!("../../blitz-dom/assets/moz-bullet-font.otf");
    let options = LayoutOptions {
        fonts: vec![FontFace::new("Bullet", font_bytes.to_vec())],
        ..Default::default()
    };
    let first = layout(&document, &options).unwrap();
    let second = layout(&document, &options).unwrap();
    assert_eq!(first, second);
    let text = first.boxes[1].text.as_ref().unwrap();
    let glyphs = &text.lines[0].runs[0].glyphs;
    assert_eq!(glyphs.len(), 1);
    assert!(glyphs[0].advance.raw() > 0);
    // The host font supplies a real bullet glyph id rather than the
    // deterministic fallback's char-code glyph.
    assert_ne!(glyphs[0].glyph_id, '•' as u32);

    // Garbage font bytes are ignored and fall back to deterministic metrics.
    let invalid_options = LayoutOptions {
        fonts: vec![FontFace::new("Broken", vec![1, 2, 3, 4])],
        ..Default::default()
    };
    let invalid = layout(&document, &invalid_options).unwrap();
    let fallback = layout(&document, &LayoutOptions::default()).unwrap();
    assert_eq!(invalid, fallback);
    assert_eq!(
        fallback.boxes[1].text.as_ref().unwrap().lines[0].runs[0].glyphs[0].glyph_id,
        '•' as u32
    );
}

#[test]
fn media_conditions_zoom_font_scale_and_display_none() {
    let child = Node::element(
        "p",
        vec![Node::text("Hi").with_style(style(|s| {
            s.font_size = px(20.0);
        }))],
    )
    .with_style(style(|s| {
        s.width = Dimension::Length(px(100.0));
        s.font_size = px(20.0);
    }))
    .with_conditional_styles(vec![
        ConditionalStyle {
            condition: Condition::Media(MediaQuery {
                media_type: Some(MediaType::Screen),
                features: vec![MediaFeature::Width {
                    op: CompareOp::Less,
                    value: Fixed256::from_whole_px(500),
                }],
            }),
            declarations: vec![StyleProperty::Display(Display::None)],
        },
        ConditionalStyle {
            condition: Condition::Media(MediaQuery {
                media_type: None,
                features: vec![MediaFeature::Resolution {
                    op: CompareOp::GreaterOrEqual,
                    dppx: Fixed256::from_number(2.0),
                }],
            }),
            declarations: vec![StyleProperty::BackgroundColor(Color::rgba(0, 255, 0, 255))],
        },
    ]);
    let root = Node::element("div", vec![child]).with_style(style(|s| {
        s.font_size = px(20.0);
    }));
    let document = make_document(root);

    // Narrow viewport hides the child; wide viewport shows it.
    let narrow = layout(
        &document,
        &LayoutOptions::default().with_viewport(400.0, 300.0),
    )
    .unwrap();
    assert!(!narrow.boxes[1].visible);
    assert!(
        narrow
            .paint
            .iter()
            .all(|op| !matches!(op, PaintOp::Text { node: 1 | 2 }))
    );
    let wide = layout(
        &document,
        &LayoutOptions::default().with_viewport(800.0, 300.0),
    )
    .unwrap();
    assert!(wide.boxes[1].visible);
    assert_eq!(fixed_px(wide.boxes[1].border_rect.width), 100.0);

    // DPR media condition.
    let dpr_options = LayoutOptions {
        device_pixel_ratio: 2.0,
        ..Default::default()
    };
    let high_dpr = layout(&document, &dpr_options).unwrap();
    assert_eq!(
        high_dpr.boxes[1].background.color,
        Color::rgba(0, 255, 0, 255)
    );

    // Zoom scales absolute lengths and computed font sizes; font_scale scales
    // computed font sizes only.
    let zoom_options = LayoutOptions {
        zoom: 2.0,
        ..Default::default()
    };
    let zoomed = layout(&document, &zoom_options).unwrap();
    assert_eq!(fixed_px(zoomed.viewport.zoom), 2.0);
    assert_eq!(fixed_px(zoomed.boxes[1].border_rect.width), 200.0);
    let glyph = &zoomed.boxes[2].text.as_ref().unwrap().lines[0].runs[0].glyphs[0];
    assert_eq!(fixed_px(glyph.advance), 20.0);

    let scale_options = LayoutOptions {
        font_scale: 1.5,
        ..Default::default()
    };
    let scaled = layout(&document, &scale_options).unwrap();
    assert_eq!(fixed_px(scaled.boxes[1].border_rect.width), 100.0);
    let glyph = &scaled.boxes[2].text.as_ref().unwrap().lines[0].runs[0].glyphs[0];
    assert_eq!(fixed_px(glyph.advance), 15.0);
}

#[test]
fn container_queries_iterate_and_respect_limits() {
    let queried = Node::element("div", Vec::new())
        .with_style(style(|s| {
            s.width = Dimension::Length(px(50.0));
            s.height = Dimension::Length(px(10.0));
        }))
        .with_conditional_styles(vec![ConditionalStyle {
            condition: Condition::Container(ContainerQuery {
                name: None,
                features: vec![ContainerFeature::Width {
                    op: CompareOp::Less,
                    value: px(200.0),
                }],
            }),
            declarations: vec![StyleProperty::Width(Dimension::Length(px(100.0)))],
        }]);
    let root = Node::element("div", vec![queried.clone()]).with_style(style(|s| {
        s.width = Dimension::Length(px(150.0));
        s.container_type = ContainerType::Size;
    }));
    let document = make_document(root.clone());
    let fragment = layout(&document, &LayoutOptions::default()).unwrap();
    assert_eq!(fixed_px(fragment.boxes[1].border_rect.width), 100.0);

    // With only one iteration, the first pass has no container sizes yet.
    let options = LayoutOptions {
        max_container_iterations: 1,
        ..Default::default()
    };
    let single = layout(&document, &options).unwrap();
    assert_eq!(fixed_px(single.boxes[1].border_rect.width), 50.0);

    // Named container and inline-size container semantics.
    let mut named = root.clone();
    if let NodeKind::Element(element) = &mut named.kind {
        element.children[0].conditional_styles[0].condition =
            Condition::Container(ContainerQuery {
                name: Some("card".to_string()),
                features: vec![ContainerFeature::Width {
                    op: CompareOp::Less,
                    value: px(200.0),
                }],
            });
    }
    named.style.container_name = Some("card".to_string());
    let matched = layout(&make_document(named.clone()), &LayoutOptions::default()).unwrap();
    assert_eq!(fixed_px(matched.boxes[1].border_rect.width), 100.0);
    let mut other_name = named.clone();
    if let NodeKind::Element(element) = &mut other_name.kind {
        element.children[0].conditional_styles[0].condition =
            Condition::Container(ContainerQuery {
                name: Some("other".to_string()),
                features: vec![ContainerFeature::Width {
                    op: CompareOp::Less,
                    value: px(200.0),
                }],
            });
    }
    let unmatched = layout(&make_document(other_name), &LayoutOptions::default()).unwrap();
    assert_eq!(fixed_px(unmatched.boxes[1].border_rect.width), 50.0);

    let mut inline_only = root;
    inline_only.style.container_type = ContainerType::InlineSize;
    if let NodeKind::Element(element) = &mut inline_only.kind {
        element.children[0].conditional_styles[0].condition =
            Condition::Container(ContainerQuery {
                name: None,
                features: vec![ContainerFeature::Height {
                    op: CompareOp::Less,
                    value: px(200.0),
                }],
            });
    }
    let inline_result = layout(&make_document(inline_only), &LayoutOptions::default()).unwrap();
    assert_eq!(fixed_px(inline_result.boxes[1].border_rect.width), 50.0);
}

#[test]
fn image_object_fit_sizing_and_crop() {
    let image = ImageNode {
        source: "photo.png".to_string(),
        alt: "Photo".to_string(),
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
    };
    let root = Node::element(
        "div",
        vec![
            Node::image(image.clone()).with_style(style(|s| {
                s.display = Display::Block;
                s.width = Dimension::Length(px(200.0));
                s.height = Dimension::Length(px(100.0));
            })),
            Node::image(ImageNode {
                object_fit: ObjectFit::Contain,
                object_position: Position2D::center(),
                ..image.clone()
            })
            .with_style(style(|s| {
                s.display = Display::Block;
                s.width = Dimension::Length(px(200.0));
                s.height = Dimension::Length(px(100.0));
            })),
            Node::image(image).with_style(style(|s| {
                s.display = Display::Block;
                s.width = Dimension::Length(px(200.0));
            })),
        ],
    );
    let fragment = layout(&make_document(root), &LayoutOptions::default()).unwrap();
    let cover = fragment.boxes[1].image.as_ref().unwrap();
    assert_eq!(cover.fit, ObjectFit::Cover);
    assert_eq!(cover.rendering, ImageRendering::Pixelated);
    assert_eq!(fixed_px(cover.dest.width), 200.0);
    assert_eq!(fixed_px(cover.dest.height), 100.0);
    assert_eq!(fixed_px(cover.source_crop.x), 0.0);
    assert_eq!(fixed_px(cover.source_crop.y), 120.0);
    assert_eq!(fixed_px(cover.source_crop.width), 640.0);
    assert_eq!(fixed_px(cover.source_crop.height), 320.0);
    let intrinsic = cover.intrinsic_size.unwrap();
    assert_eq!(intrinsic.width.raw(), 640 * 256);

    let contain = fragment.boxes[2].image.as_ref().unwrap();
    assert_eq!(contain.dest.width, Fixed256::from_px(400.0 / 3.0));
    assert_eq!(fixed_px(contain.dest.height), 100.0);
    assert_eq!(contain.dest.x, Fixed256::from_px(100.0 / 3.0));
    assert_eq!(fixed_px(contain.source_crop.width), 640.0);

    // Width 200 with auto height derives height from the 4:3 intrinsic ratio.
    assert_eq!(fixed_px(fragment.boxes[3].border_rect.width), 200.0);
    assert_eq!(fixed_px(fragment.boxes[3].border_rect.height), 150.0);
}

#[test]
fn gallery_table_and_unknown_fallback_widgets() {
    let gallery_widget = CustomWidget {
        type_id: GALLERY_TYPE_ID.to_string(),
        schema_version: GALLERY_SCHEMA_VERSION,
        payload: WidgetPayload::Gallery {
            columns: 2,
            gap: px(10.0),
            items: vec![
                GalleryItem {
                    image: ImageNode {
                        source: "a.png".to_string(),
                        alt: "First".to_string(),
                        intrinsic_size: Some(Size2D::new(
                            Fixed256::from_whole_px(200),
                            Fixed256::from_whole_px(100),
                        )),
                        object_fit: ObjectFit::Fill,
                        object_position: Position2D::center(),
                        image_rendering: ImageRendering::Auto,
                    },
                    caption: Some("One".to_string()),
                    link: Some("/first".to_string()),
                },
                GalleryItem {
                    image: ImageNode {
                        source: "b.png".to_string(),
                        alt: String::new(),
                        intrinsic_size: Some(Size2D::new(
                            Fixed256::from_whole_px(100),
                            Fixed256::from_whole_px(100),
                        )),
                        object_fit: ObjectFit::Fill,
                        object_position: Position2D::center(),
                        image_rendering: ImageRendering::Auto,
                    },
                    caption: None,
                    link: None,
                },
            ],
        },
        fallback: CustomFallback {
            accessible_text: "Photos".to_string(),
            ..CustomFallback::default()
        },
    };
    let table_widget = CustomWidget {
        type_id: TABLE_TYPE_ID.to_string(),
        schema_version: TABLE_SCHEMA_VERSION,
        payload: WidgetPayload::Table {
            columns: vec![
                TableColumn {
                    header: "Name".to_string(),
                    width: Some(px(80.0)),
                    align: TextAlign::Start,
                },
                TableColumn {
                    header: "Value".to_string(),
                    width: None,
                    align: TextAlign::Center,
                },
            ],
            rows: vec![
                TableRow {
                    cells: vec![
                        TableCell {
                            text: "Alpha".to_string(),
                            colspan: 1,
                            rowspan: 1,
                        },
                        TableCell {
                            text: "One".to_string(),
                            colspan: 1,
                            rowspan: 1,
                        },
                    ],
                },
                TableRow {
                    cells: vec![TableCell {
                        text: "Merged".to_string(),
                        colspan: 2,
                        rowspan: 1,
                    }],
                },
                TableRow {
                    cells: vec![
                        TableCell {
                            text: "Bob".to_string(),
                            colspan: 1,
                            rowspan: 1,
                        },
                        TableCell {
                            text: "Two".to_string(),
                            colspan: 1,
                            rowspan: 1,
                        },
                    ],
                },
            ],
            header_row_count: 1,
        },
        fallback: CustomFallback {
            accessible_text: "Scores".to_string(),
            ..CustomFallback::default()
        },
    };
    let fallback_widget = CustomWidget {
        type_id: "encryb.future".to_string(),
        schema_version: 7,
        payload: WidgetPayload::Opaque {
            bytes: vec![0, 1, 254, 255],
        },
        fallback: CustomFallback {
            accessible_text: "Unavailable widget".to_string(),
            description: Some("Reserved placeholder".to_string()),
            reserved_width: Some(Fixed256::from_whole_px(240)),
            reserved_height: None,
            aspect_ratio: Some(AspectRatio::new(3, 2)),
        },
    };
    let widget_style = |width: f32| {
        style(move |s| {
            s.display = Display::Block;
            s.width = Dimension::Length(px(width));
            s.font_size = px(10.0);
        })
    };
    let root = Node::element(
        "div",
        vec![
            Node::custom(gallery_widget).with_style(widget_style(300.0)),
            Node::custom(table_widget).with_style(widget_style(300.0)),
            Node::custom(fallback_widget).with_style(style(|s| {
                s.display = Display::Block;
                s.font_size = px(10.0);
            })),
        ],
    );
    let document = make_document(root);
    document.validate().unwrap();
    let fragment = layout(&document, &LayoutOptions::default()).unwrap();

    let gallery = match fragment.boxes[1].widget.as_ref().unwrap() {
        WidgetLayout::Gallery {
            columns,
            gap,
            items,
        } => {
            assert_eq!(*columns, 2);
            assert_eq!(fixed_px(*gap), 10.0);
            items.clone()
        }
        other => panic!("unexpected gallery layout {other:?}"),
    };
    assert_eq!(gallery.len(), 2);
    assert_eq!(fixed_px(gallery[0].rect.width), 145.0);
    assert_eq!(fixed_px(gallery[0].rect.height), 145.0);
    assert_eq!(fixed_px(gallery[1].rect.x), 155.0);
    assert_eq!(fixed_px(gallery[0].image.dest.width), 145.0);
    assert_eq!(fixed_px(gallery[0].image.dest.height), 72.5);
    let caption = gallery[0].caption.as_ref().unwrap();
    assert_eq!(caption.text, "One");
    assert_eq!(fixed_px(caption.lines[0].y), 72.5);
    assert_eq!(fixed_px(caption.lines[0].height), 12.0);
    assert_eq!(fixed_px(fragment.boxes[1].border_rect.height), 145.0);

    let table_cells = match fragment.boxes[2].widget.as_ref().unwrap() {
        WidgetLayout::Table {
            column_widths,
            row_heights,
            header_row_count,
            cells,
        } => {
            assert_eq!(column_widths.len(), 2);
            assert_eq!(fixed_px(column_widths[0]), 80.0);
            assert_eq!(fixed_px(column_widths[1]), 220.0);
            assert_eq!(*header_row_count, 1);
            assert_eq!(row_heights.len(), 3);
            assert!(row_heights.iter().all(|h| fixed_px(*h) == 12.0));
            cells.clone()
        }
        other => panic!("unexpected table layout {other:?}"),
    };
    assert_eq!(table_cells.len(), 5);
    let alpha = &table_cells[0];
    assert_eq!(alpha.row, 0);
    assert_eq!(alpha.column, 0);
    assert!(alpha.header);
    assert_eq!(fixed_px(alpha.rect.width), 80.0);
    assert_eq!(alpha.text.text, "Alpha");
    let one = &table_cells[1];
    assert_eq!(one.align, TextAlign::Center);
    assert_eq!(fixed_px(one.rect.width), 220.0);
    // Centered "One" (15px wide) in a 220px cell starting at x=80.
    assert_eq!(fixed_px(one.text.lines[0].x), 80.0 + 102.5);
    let merged = &table_cells[2];
    assert_eq!(merged.column_span, 2);
    assert_eq!(fixed_px(merged.rect.width), 300.0);
    assert!(!merged.header);
    assert_eq!(fixed_px(fragment.boxes[2].border_rect.height), 36.0);

    match fragment.boxes[3].widget.as_ref().unwrap() {
        WidgetLayout::Fallback {
            type_id,
            schema_version,
            accessible_text,
            description,
        } => {
            assert_eq!(type_id, "encryb.future");
            assert_eq!(*schema_version, 7);
            assert_eq!(accessible_text, "Unavailable widget");
            assert_eq!(description.as_deref(), Some("Reserved placeholder"));
        }
        other => panic!("unexpected fallback layout {other:?}"),
    }
    assert_eq!(fixed_px(fragment.boxes[3].border_rect.width), 240.0);
    assert_eq!(fixed_px(fragment.boxes[3].border_rect.height), 160.0);

    // Gallery item links produce deterministic hit regions.
    let item_hits: Vec<_> = fragment
        .hit_regions
        .iter()
        .filter(|region| matches!(region.target, HitTarget::WidgetItem { .. }))
        .collect();
    assert_eq!(item_hits.len(), 1);
    assert_eq!(item_hits[0].node, 1);
    assert_eq!(
        item_hits[0].target,
        HitTarget::WidgetItem {
            item: 0,
            href: Some("/first".to_string())
        }
    );
    assert_eq!(item_hits[0].rect, gallery[0].rect);

    // Accessibility entries: widget items, table cells, and fallback text.
    let ids: Vec<_> = fragment
        .accessibility
        .iter()
        .filter_map(|entry| entry.id.clone())
        .collect();
    assert!(ids.contains(&"gallery-item-0".to_string()));
    assert!(ids.contains(&"table-cell-0-0".to_string()));
    let fallback_entry = fragment
        .accessibility
        .iter()
        .find(|entry| entry.node == 3)
        .unwrap();
    assert_eq!(fallback_entry.role, "group");
    assert_eq!(fallback_entry.label.as_deref(), Some("Unavailable widget"));
    assert_eq!(
        fallback_entry.description.as_deref(),
        Some("Reserved placeholder")
    );
    let caption_entry = fragment
        .accessibility
        .iter()
        .find(|entry| entry.id.as_deref() == Some("gallery-item-0"))
        .unwrap();
    assert_eq!(caption_entry.role, "link");
    assert_eq!(caption_entry.text.as_deref(), Some("One"));
}

#[test]
fn hit_regions_accessibility_determinism_and_option_errors() {
    let link_text = Node::text("Go").with_style(style(|s| {
        s.color = Color::rgba(0, 0, 255, 255);
        s.text_decoration.underline = true;
    }));
    let link = Node::element("a", vec![link_text])
        .with_style(style(|s| {
            s.display = Display::Inline;
        }))
        .with_meta(NodeMeta {
            accessibility: Accessibility {
                role: Some("link".to_string()),
                label: Some("Go link".to_string()),
                description: Some("Navigates".to_string()),
                hidden: false,
            },
            interaction: Some(Interaction::Link {
                href: "https://example.test/go".to_string(),
            }),
            anchor: Some("go".to_string()),
        });
    let button = Node::element("button", Vec::new())
        .with_style(style(|s| {
            s.display = Display::InlineBlock;
            s.width = Dimension::Length(px(40.0));
            s.height = Dimension::Length(px(20.0));
        }))
        .with_meta(NodeMeta {
            interaction: Some(Interaction::Control {
                control: Control {
                    kind: ControlKind::Button,
                    name: Some("submit".to_string()),
                    initial_value: None,
                    placeholder: None,
                    checked: false,
                    disabled: false,
                    read_only: false,
                    required: false,
                    options: Vec::new(),
                },
            }),
            ..NodeMeta::default()
        });
    let root = Node::element("div", vec![link, button]).with_style(style(|s| {
        s.width = Dimension::Length(px(200.0));
    }));
    let document = make_document(root);
    let options = LayoutOptions::default().with_viewport(640.0, 480.0);
    let first = layout(&document, &options).unwrap();
    let second = layout(&document, &options).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.to_json().unwrap(), second.to_json().unwrap());
    assert_eq!(
        Fragment::from_json(&first.to_json().unwrap()).unwrap(),
        first
    );

    assert_eq!(first.hit_regions.len(), 2);
    assert!(matches!(
        &first.hit_regions[0].target,
        HitTarget::Link { href } if href == "https://example.test/go"
    ));
    assert_eq!(first.hit_regions[0].node, 1);
    assert!(matches!(
        &first.hit_regions[1].target,
        HitTarget::Control { control } if control.kind == ControlKind::Button
    ));
    let link_entry = first
        .accessibility
        .iter()
        .find(|entry| entry.node == 1)
        .unwrap();
    assert_eq!(link_entry.id.as_deref(), Some("go"));
    assert_eq!(link_entry.role, "link");
    assert_eq!(link_entry.label.as_deref(), Some("Go link"));
    assert_eq!(link_entry.description.as_deref(), Some("Navigates"));
    let button_entry = first
        .accessibility
        .iter()
        .find(|entry| entry.node == 3)
        .unwrap();
    assert_eq!(button_entry.role, "button");
    assert_eq!(fixed_px(first.viewport.width), 640.0);

    // Invalid options are rejected.
    let invalid = LayoutOptions {
        viewport_width: 0.0,
        ..Default::default()
    };
    assert!(matches!(
        layout(&document, &invalid),
        Err(LayoutError::InvalidOptions(_))
    ));
    let invalid = LayoutOptions {
        zoom: f32::NAN,
        ..Default::default()
    };
    assert!(matches!(
        layout(&document, &invalid),
        Err(LayoutError::InvalidOptions(_))
    ));
    let invalid = LayoutOptions {
        fonts: vec![FontFace::new("Empty", Vec::new())],
        ..Default::default()
    };
    assert!(matches!(
        layout(&document, &invalid),
        Err(LayoutError::InvalidOptions(_))
    ));
}

fn find_index(
    node: &Node,
    predicate: &impl Fn(&Node) -> bool,
    counter: &mut usize,
) -> Option<usize> {
    let index = *counter;
    *counter += 1;
    if predicate(node) {
        return Some(index);
    }
    if let NodeKind::Element(element) = &node.kind {
        for child in &element.children {
            if let Some(found) = find_index(child, predicate, counter) {
                return Some(found);
            }
        }
    }
    None
}

#[test]
fn text_alignment_whitespace_modes_and_direction() {
    let base_text_style = |extra: &dyn Fn(&mut Style)| {
        let mut s = Style {
            font_size: px(10.0),
            line_height: LineHeight::Number(Fixed256::from_number(1.0)),
            ..Default::default()
        };
        extra(&mut s);
        s
    };
    let p = |text: &str, text_style: Style, p_style: Style| {
        Node::element("p", vec![Node::text(text).with_style(text_style)]).with_style(p_style)
    };
    let normal_text = base_text_style(&|_| {});
    let pre_text = base_text_style(&|s| s.white_space = WhiteSpace::Pre);
    let nowrap_text = base_text_style(&|s| s.white_space = WhiteSpace::NoWrap);

    let root = Node::element(
        "div",
        vec![
            p(
                "aa",
                normal_text.clone(),
                style(|s| {
                    s.width = Dimension::Length(px(100.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.text_align = TextAlign::Center;
                }),
            ),
            p(
                "aa",
                normal_text.clone(),
                style(|s| {
                    s.width = Dimension::Length(px(100.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.text_align = TextAlign::Right;
                }),
            ),
            p(
                "a\nbb",
                pre_text,
                style(|s| {
                    s.width = Dimension::Length(px(100.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.white_space = WhiteSpace::Pre;
                }),
            ),
            p(
                "hello world",
                nowrap_text,
                style(|s| {
                    s.width = Dimension::Length(px(40.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.white_space = WhiteSpace::NoWrap;
                }),
            ),
            p(
                "aa",
                normal_text.clone(),
                style(|s| {
                    s.width = Dimension::Length(px(100.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.text_indent = px(10.0);
                }),
            ),
            p(
                "aa",
                normal_text,
                style(|s| {
                    s.width = Dimension::Length(px(100.0));
                    s.font_size = px(10.0);
                    s.line_height = LineHeight::Number(Fixed256::from_number(1.0));
                    s.direction = Direction::Rtl;
                    s.text_align = TextAlign::Start;
                }),
            ),
        ],
    );
    let fragment = layout(&make_document(root), &LayoutOptions::default()).unwrap();
    let centered = fragment.boxes[2].text.as_ref().unwrap();
    assert_eq!(fixed_px(centered.lines[0].x), 45.0);
    let right = fragment.boxes[4].text.as_ref().unwrap();
    assert_eq!(fixed_px(right.lines[0].x), 90.0);
    let pre = fragment.boxes[6].text.as_ref().unwrap();
    assert_eq!(pre.text, "a\nbb");
    assert_eq!(pre.lines.len(), 2);
    assert_eq!(fixed_px(pre.lines[0].width), 5.0);
    assert_eq!(fixed_px(pre.lines[1].width), 10.0);
    let nowrap = fragment.boxes[8].text.as_ref().unwrap();
    assert_eq!(nowrap.lines.len(), 1);
    assert_eq!(fixed_px(nowrap.lines[0].width), 55.0);
    let indented = fragment.boxes[10].text.as_ref().unwrap();
    assert_eq!(fixed_px(indented.lines[0].x), 10.0);
    let rtl = fragment.boxes[12].text.as_ref().unwrap();
    assert_eq!(fixed_px(rtl.lines[0].x), 90.0);
    assert_eq!(fixed_px(fragment.boxes[0].border_rect.height), 70.0);
}

struct CompileHostSizes;

impl CompileHost for CompileHostSizes {
    fn image_size(&mut self, source: &str) -> Option<Size2D> {
        match source {
            "a.png" => Some(Size2D::new(
                Fixed256::from_whole_px(100),
                Fixed256::from_whole_px(50),
            )),
            "b.png" => Some(Size2D::new(
                Fixed256::from_whole_px(50),
                Fixed256::from_whole_px(50),
            )),
            _ => None,
        }
    }
}

#[test]
fn compiled_html_conditions_and_widgets_layout_end_to_end() {
    let html = r#"
        <body>
          <h1>Title</h1>
          <p>Hello <strong>world</strong> <span class="box">X</span> tail</p>
          <a href="/docs" aria-label="Docs">Docs</a>
          <eir-gallery data-columns="2" data-gap="8px" aria-label="Pics">
            <figure><img src="a.png" alt="A"><figcaption>Cap</figcaption><a href="/a">open</a></figure>
            <figure><img src="b.png" alt="B"></figure>
          </eir-gallery>
        </body>
    "#;
    let css = r#"
        span.box { display: inline-block; width: 20px; height: 20px; }
        @media (max-width: 300px) { p { display: none; } }
    "#;
    let document = compile(html, css, &mut CompileHostSizes).unwrap();
    let wide = layout(
        &document,
        &LayoutOptions::default().with_viewport(400.0, 600.0),
    )
    .unwrap();
    let narrow = layout(
        &document,
        &LayoutOptions::default().with_viewport(250.0, 600.0),
    )
    .unwrap();

    let mut counter = 0;
    let p_index = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Element(e) if e.tag == "p"),
        &mut counter,
    )
    .unwrap();
    assert!(wide.boxes[p_index].visible);
    assert!(!narrow.boxes[p_index].visible);

    let mut counter = 0;
    let strong_text = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Text(t) if t.text.contains("world")),
        &mut counter,
    )
    .unwrap();
    let runs = &wide.boxes[strong_text].text.as_ref().unwrap().lines[0].runs;
    assert!(runs.iter().any(|run| run.weight == 700));

    let mut counter = 0;
    let box_index = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Element(e) if e.tag == "span"),
        &mut counter,
    )
    .unwrap();
    assert_eq!(fixed_px(wide.boxes[box_index].border_rect.width), 20.0);
    assert_eq!(fixed_px(wide.boxes[box_index].border_rect.height), 20.0);
    let mut counter = 0;
    let tail_index = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Text(t) if t.text.contains("tail")),
        &mut counter,
    )
    .unwrap();
    let tail_layout = wide.boxes[tail_index].text.as_ref().unwrap();
    assert!(tail_layout.lines[0].x.raw() >= wide.boxes[box_index].border_rect.x.raw());

    let mut counter = 0;
    let anchor_index = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Element(e) if e.tag == "a" && node.meta.interaction.is_some()),
        &mut counter,
    )
    .unwrap();
    assert!(wide.hit_regions.iter().any(|region| {
        region.node == anchor_index as u32
            && matches!(&region.target, HitTarget::Link { href } if href == "/docs")
    }));
    let anchor_entry = wide
        .accessibility
        .iter()
        .find(|entry| entry.node == anchor_index as u32)
        .unwrap();
    assert_eq!(anchor_entry.role, "link");
    assert_eq!(anchor_entry.label.as_deref(), Some("Docs"));

    let mut counter = 0;
    let gallery_index = find_index(
        &document.root,
        &|node| matches!(&node.kind, NodeKind::Custom(widget) if widget.type_id == GALLERY_TYPE_ID),
        &mut counter,
    )
    .unwrap();
    let gallery_box = &wide.boxes[gallery_index];
    match gallery_box.widget.as_ref().unwrap() {
        WidgetLayout::Gallery {
            columns,
            gap,
            items,
        } => {
            assert_eq!(*columns, 2);
            assert_eq!(fixed_px(*gap), 8.0);
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].caption.as_ref().unwrap().text, "Cap");
            assert_eq!(items[0].link.as_deref(), Some("/a"));
            assert!(items[0].rect.width.raw() > 0);
        }
        other => panic!("unexpected widget layout {other:?}"),
    }
    assert_eq!(fixed_px(gallery_box.border_rect.width), 384.0);
}

#[test]
fn existing_fixture_documents_layout_deterministically() {
    for doc in [
        support::minimal_document(),
        support::rich_document(),
        support::article_document(),
        support::opaque_widget_document(),
    ] {
        let first = layout(&doc, &LayoutOptions::default()).unwrap();
        let second = layout(&doc, &LayoutOptions::default()).unwrap();
        assert_eq!(first, second);
        assert!(!first.boxes.is_empty());
        assert!(!first.to_json().unwrap().is_empty());
    }

    let opaque = layout(
        &support::opaque_widget_document(),
        &LayoutOptions::default(),
    )
    .unwrap();
    assert_eq!(opaque.boxes.len(), 2);
    assert_eq!(fixed_px(opaque.boxes[1].border_rect.width), 240.0);
    assert_eq!(fixed_px(opaque.boxes[1].border_rect.height), 160.0);
    assert!(matches!(
        opaque.boxes[1].widget,
        Some(WidgetLayout::Fallback { .. })
    ));

    // The same immutable document reflows across inputs without mutation.
    let article = support::article_document();
    let narrow = layout(
        &article,
        &LayoutOptions::default().with_viewport(320.0, 480.0),
    )
    .unwrap();
    let mut wide_options = LayoutOptions::default().with_viewport(1280.0, 800.0);
    wide_options.zoom = 1.25;
    wide_options.device_pixel_ratio = 2.0;
    let wide = layout(&article, &wide_options).unwrap();
    assert_ne!(narrow, wide);
    assert_eq!(fixed_px(wide.viewport.zoom), 1.25);
    assert_eq!(fixed_px(wide.viewport.device_pixel_ratio), 2.0);
}

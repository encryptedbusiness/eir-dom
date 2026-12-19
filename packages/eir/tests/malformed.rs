mod support;

use eir::*;

fn push_varint(bytes: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        bytes.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn header() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    bytes
}

/// Header + raw empty string table + three empty tables + zero metadata flags.
fn empty_document_prefix() -> Vec<u8> {
    let mut bytes = header();
    bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    bytes
}

fn empty_tables_prefix() -> Vec<u8> {
    let mut bytes = header();
    bytes.extend_from_slice(&[0, 0, 0, 0, 0]);
    bytes
}

#[test]
fn every_truncation_errors() {
    for document in [
        support::minimal_document(),
        support::rich_document(),
        support::opaque_widget_document(),
    ] {
        let bytes = document.encode().unwrap();
        for end in 0..bytes.len() {
            assert!(
                EirDocument::decode(&bytes[..end]).is_err(),
                "prefix of {end}/{} bytes must fail",
                bytes.len()
            );
        }
    }
}

#[test]
fn bad_magic_and_versions_are_rejected() {
    let valid = support::minimal_document().encode().unwrap();
    for index in 0..4 {
        let mut bytes = valid.clone();
        bytes[index] ^= 0xff;
        assert!(matches!(
            EirDocument::decode(&bytes),
            Err(DecodeError::InvalidMagic(_))
        ));
    }
    for version in [0u16, 2, 999] {
        let mut bytes = valid.clone();
        bytes[4..6].copy_from_slice(&version.to_le_bytes());
        assert!(matches!(
            EirDocument::decode(&bytes),
            Err(DecodeError::UnsupportedVersion(value)) if value == version
        ));
    }
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut bytes = support::minimal_document().encode().unwrap();
    bytes.push(0);
    assert_eq!(EirDocument::decode(&bytes), Err(DecodeError::TrailingBytes));
}

#[test]
fn malformed_varints_are_rejected() {
    let mut non_minimal = header();
    non_minimal.extend_from_slice(&[0x80, 0x00]);
    assert_eq!(
        EirDocument::decode(&non_minimal),
        Err(DecodeError::NonMinimalVarint)
    );

    let mut too_long = header();
    too_long.extend_from_slice(&[0x80; 10]);
    assert_eq!(
        EirDocument::decode(&too_long),
        Err(DecodeError::InvalidVarint)
    );
}

#[test]
fn string_table_is_validated_and_bounded() {
    let mut invalid_utf8 = header();
    invalid_utf8.extend_from_slice(&[0, 1, 1, 0xff]);
    assert_eq!(
        EirDocument::decode(&invalid_utf8),
        Err(DecodeError::InvalidUtf8)
    );

    let mut unsorted = header();
    unsorted.extend_from_slice(&[0, 2, 1, b'b', 1, b'a']);
    assert_eq!(
        EirDocument::decode(&unsorted),
        Err(DecodeError::StringTableNotSorted)
    );

    let mut duplicate = header();
    duplicate.extend_from_slice(&[0, 2, 1, b'a', 1, b'a']);
    assert_eq!(
        EirDocument::decode(&duplicate),
        Err(DecodeError::StringTableNotSorted)
    );

    let mut too_many = header();
    too_many.push(0);
    push_varint(&mut too_many, 500_001);
    assert!(matches!(
        EirDocument::decode(&too_many),
        Err(DecodeError::LimitExceeded("string table"))
    ));

    let mut larger_than_input = header();
    larger_than_input.push(0);
    push_varint(&mut larger_than_input, 100);
    assert!(matches!(
        EirDocument::decode(&larger_than_input),
        Err(DecodeError::LimitExceeded("string table"))
    ));
}

#[test]
fn tokenized_string_table_is_validated() {
    // Unknown string table mode.
    let mut unknown_mode = header();
    unknown_mode.push(2);
    assert_eq!(
        EirDocument::decode(&unknown_mode),
        Err(DecodeError::UnknownEnumVariant {
            type_name: "string table mode",
            tag: 2,
        })
    );

    // Pair definition referencing itself is rejected.
    let mut bad_pair = header();
    bad_pair.extend_from_slice(&[
        1, // tokenized mode
        1, // one string
        2, // two tokens
        1, // one raw token
        1, b'a', // raw token "a"
        0, 5, // pair references token 5 (out of bounds)
    ]);
    assert_eq!(
        EirDocument::decode(&bad_pair),
        Err(DecodeError::BadReference {
            table: "string token",
            index: 5,
        })
    );

    // Bit-packed token code outside the dictionary/literal range is rejected.
    let mut bad_code = header();
    bad_code.extend_from_slice(&[
        1, // tokenized mode
        1, // one string
        2, // two tokens
        2, // two raw tokens
        1, b'a', 1, b'b', // raw tokens
        1,    // one element in string
        1,    // bitstream length
        3,    // code 3 is neither token 0/1 nor literal code 2
    ]);
    assert_eq!(
        EirDocument::decode(&bad_code),
        Err(DecodeError::BadReference {
            table: "string token",
            index: 3,
        })
    );

    // Tokenized strings must still be strictly sorted.
    let mut unsorted = header();
    unsorted.extend_from_slice(&[
        1, // tokenized mode
        2, // two strings
        2, // two raw tokens
        2, // raw token count
        1,
        b'b',
        1,
        b'a', // token 0 = "b", token 1 = "a"
        1,
        1,           // both strings have one element
        1,           // bitstream length
        0b0000_0100, // element codes: 0 then 1 -> "b" then "a"
    ]);
    assert_eq!(
        EirDocument::decode(&unsorted),
        Err(DecodeError::StringTableNotSorted)
    );
}

#[test]
fn bad_table_and_node_references_are_rejected() {
    let mut bad_string = empty_document_prefix();
    bad_string.push(1); // node header: kind text, no flags
    bad_string.push(0); // string ref 0, but string table is empty
    assert_eq!(
        EirDocument::decode(&bad_string),
        Err(DecodeError::BadStringReference(0))
    );

    let mut inherited_root = empty_document_prefix();
    inherited_root.push(0b0100_0000); // element with inherited style mode on root
    assert_eq!(
        EirDocument::decode(&inherited_root),
        Err(DecodeError::InvalidStyleInheritance)
    );

    let mut unknown_flags = empty_document_prefix();
    unknown_flags.push(0b0110_0000); // style mode 3 is reserved
    assert_eq!(
        EirDocument::decode(&unknown_flags),
        Err(DecodeError::UnknownFlags {
            context: "node style mode",
            flags: 3
        })
    );

    let mut metadata_flags = empty_tables_prefix();
    metadata_flags.push(0b1000);
    assert_eq!(
        EirDocument::decode(&metadata_flags),
        Err(DecodeError::UnknownFlags {
            context: "document metadata",
            flags: 0b1000
        })
    );

    let mut bad_style = header();
    bad_style.extend_from_slice(&[
        0,
        1,
        3,
        b'd',
        b'i',
        b'v', // raw string table: ["div"]
        0,
        0,
        0, // empty style, condition, override tables
        0, // metadata flags
        0b0010_0000,
        0, // element node with explicit style mode and out-of-range ref 0
    ]);
    assert_eq!(
        EirDocument::decode(&bad_style),
        Err(DecodeError::BadReference {
            table: "style",
            index: 0
        })
    );

    let mut bad_override = empty_document_prefix();
    bad_override.extend_from_slice(&[0b0001_0001, 1, 0]); // text, conditionals present
    assert_eq!(
        EirDocument::decode(&bad_override),
        Err(DecodeError::BadReference {
            table: "conditional style",
            index: 0
        })
    );

    let mut bad_condition = header();
    bad_condition.extend_from_slice(&[
        0, 0, // raw empty string table
        0, // empty style table
        0, // empty condition table
        1, 0, // one conditional style entry referencing condition 0
    ]);
    assert_eq!(
        EirDocument::decode(&bad_condition),
        Err(DecodeError::BadReference {
            table: "condition",
            index: 0
        })
    );

    let mut bad_property = header();
    bad_property.extend_from_slice(&[0, 0, 1, 2, 99]);
    assert_eq!(
        EirDocument::decode(&bad_property),
        Err(DecodeError::UnknownStyleProperty(99))
    );

    let mut out_of_order = header();
    out_of_order.extend_from_slice(&[
        0, 0, // raw empty string table
        1, // one style table entry
        4, // sparse property count 2 (count << 1)
        1, 0, // Position::Static
        0, 0, // Display::Block
    ]);
    assert_eq!(
        EirDocument::decode(&out_of_order),
        Err(DecodeError::NonCanonicalStyleOrder(0))
    );
}

#[test]
fn excessive_counts_and_recursion_are_rejected() {
    let mut too_many_children = header();
    too_many_children.extend_from_slice(&[
        0, 0, // raw empty string table
        0, 0, 0, // tables
        0, // metadata
        0, // element node header 0
    ]);
    push_varint(&mut too_many_children, 1000 << 5);
    assert!(matches!(
        EirDocument::decode(&too_many_children),
        Err(DecodeError::LimitExceeded("children"))
    ));

    let mut deep = header();
    deep.extend_from_slice(&[
        0, 0, // raw empty string table
        0, 0, 0, // tables
        0, // metadata
    ]);
    for _ in 0..300 {
        deep.extend_from_slice(&[0, 34]); // element header, div tag code, one child
    }
    deep.extend_from_slice(&[0, 2]); // leaf element, div tag code, no children
    assert_eq!(EirDocument::decode(&deep), Err(DecodeError::RecursionLimit));
}

#[test]
fn widget_payload_validation_is_enforced_on_decode_and_json() {
    let mut widget = CustomWidget {
        type_id: GALLERY_TYPE_ID.to_owned(),
        schema_version: GALLERY_SCHEMA_VERSION,
        payload: WidgetPayload::Opaque { bytes: vec![1] },
        fallback: support::full_fallback(),
    };
    let document = EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", vec![Node::custom(widget.clone())]),
    };
    assert!(matches!(
        document.validate(),
        Err(ValidationError::WidgetPayloadMismatch { .. })
    ));
    assert!(document.encode().is_err());
    assert!(document.to_json().is_err());

    widget.type_id = "encryb.other".to_owned();
    widget.payload = WidgetPayload::Gallery {
        columns: 1,
        gap: Length::zero(),
        items: Vec::new(),
    };
    let document = EirDocument {
        metadata: DocumentMetadata::default(),
        root: Node::element("div", vec![Node::custom(widget)]),
    };
    assert!(matches!(
        document.validate(),
        Err(ValidationError::WidgetPayloadMismatch { .. })
    ));
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }
}

#[test]
fn deterministic_mutation_smoke_never_panics() {
    let seeds = [
        support::minimal_document().encode().unwrap(),
        support::rich_document().encode().unwrap(),
        support::opaque_widget_document().encode().unwrap(),
    ];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for iteration in 0..1500 {
        let mut bytes = if iteration % 3 == 0 {
            let len = (rng.next() % 96) as usize;
            let mut random = Vec::with_capacity(len);
            for _ in 0..len {
                random.push(rng.next() as u8);
            }
            random
        } else {
            let mut data = seeds[(rng.next() as usize) % seeds.len()].clone();
            let mutations = 1 + (rng.next() % 4) as usize;
            for _ in 0..mutations {
                match rng.next() % 4 {
                    0 if !data.is_empty() => {
                        let index = (rng.next() as usize) % data.len();
                        data[index] = rng.next() as u8;
                    }
                    1 if !data.is_empty() => {
                        let index = (rng.next() as usize) % data.len();
                        data.truncate(index);
                    }
                    2 => data.push(rng.next() as u8),
                    _ if !data.is_empty() => {
                        let index = (rng.next() as usize) % data.len();
                        data.insert(index, rng.next() as u8);
                    }
                    _ => {}
                }
            }
            data
        };
        if let Ok(document) = EirDocument::decode(&bytes) {
            document.validate().expect("decoded documents validate");
            let json = document.to_json().expect("decoded documents serialize");
            assert_eq!(EirDocument::from_json(&json).unwrap(), document);
            let encoded = document.encode().expect("decoded documents re-encode");
            assert_eq!(EirDocument::decode(&encoded).unwrap(), document);
        }
        bytes.clear();
    }
}

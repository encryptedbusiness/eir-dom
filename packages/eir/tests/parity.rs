mod support;

use eir::*;

fn assert_roundtrip(document: &EirDocument) {
    let json = document.to_json().expect("canonical JSON");
    assert!(!json.contains('\n'), "canonical JSON must be compact");
    let from_json = EirDocument::from_json(&json).expect("parse JSON");
    assert_eq!(&from_json, document, "JSON roundtrip must preserve model");

    let binary = document.encode().expect("encode binary");
    let decoded = EirDocument::decode(&binary).expect("decode binary");
    assert_eq!(&decoded, document, "binary roundtrip must preserve model");
    assert_eq!(decoded.to_json().unwrap(), json);

    let reencoded = decoded.encode().expect("re-encode binary");
    assert_eq!(reencoded, binary, "encoding must be deterministic");
}

#[test]
fn minimal_document_roundtrips() {
    assert_roundtrip(&support::minimal_document());
}

#[test]
fn rich_document_roundtrips() {
    assert_roundtrip(&support::rich_document());
}

#[test]
fn opaque_widget_document_roundtrips() {
    assert_roundtrip(&support::opaque_widget_document());
}

#[test]
fn style_samples_cover_every_property_in_order() {
    let samples = support::non_default_style_properties();
    let sample_names: Vec<&str> = samples.iter().map(StyleProperty::name).collect();
    assert_eq!(sample_names, StyleProperty::NAMES);
    let style = support::non_default_style();
    assert_eq!(
        style.non_default_properties().len(),
        StyleProperty::NAMES.len()
    );
    assert!(!style.is_default());
    assert!(Style::default().is_default());
    assert!(Style::default().non_default_properties().is_empty());
}

#[test]
fn style_property_json_names_match_field_names() {
    for property in support::non_default_style_properties() {
        let value = serde_json::to_value(&property).expect("serialize property");
        assert_eq!(
            value.get("property").and_then(serde_json::Value::as_str),
            Some(property.name())
        );
    }
}

#[test]
fn canonical_json_is_strict_about_unknown_fields() {
    let json = support::minimal_document().to_json().unwrap();
    let with_unknown = json.replacen("{", "{\"unexpected\":1,", 1);
    assert!(EirDocument::from_json(&with_unknown).is_err());
}

#[test]
fn binary_is_at_most_16_percent_of_canonical_json() {
    for (name, document) in [
        ("minimal", support::minimal_document()),
        ("rich", support::rich_document()),
        ("opaque_widget", support::opaque_widget_document()),
    ] {
        let json = document.to_json().unwrap();
        let binary = document.encode().unwrap();
        eprintln!(
            "{name}: binary={} bytes, json={} bytes, ratio={:.2}%",
            binary.len(),
            json.len(),
            (binary.len() as f64 / json.len() as f64) * 100.0
        );
        assert!(
            binary.len() * 100 <= json.len() * 16,
            "{name} binary ({}) must be <= 16% of canonical JSON ({})",
            binary.len(),
            json.len()
        );
    }
}

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use eir::*;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn check_fixture(name: &str, expected: &EirDocument) {
    let dir = fixture_dir();
    let json_path = dir.join(format!("{name}.eir.json"));
    let binary_path = dir.join(format!("{name}.eir"));
    let json = expected.to_json().expect("canonical JSON");
    let binary = expected.encode().expect("encode binary");

    if std::env::var_os("EIR_BLESS_FIXTURES").is_some() {
        fs::create_dir_all(&dir).expect("create fixture directory");
        fs::write(&json_path, &json).expect("write JSON fixture");
        fs::write(&binary_path, &binary).expect("write binary fixture");
        return;
    }

    let stored_json = fs::read_to_string(&json_path)
        .unwrap_or_else(|error| panic!("missing fixture {}: {error}", json_path.display()));
    let stored_binary = fs::read(&binary_path)
        .unwrap_or_else(|error| panic!("missing fixture {}: {error}", binary_path.display()));

    assert_eq!(stored_json, json, "JSON fixture {name} drifted");
    assert_eq!(stored_binary, binary, "binary fixture {name} drifted");
    assert_eq!(
        EirDocument::from_json(&stored_json).unwrap(),
        *expected,
        "JSON fixture {name} model mismatch"
    );
    assert_eq!(
        EirDocument::decode(&stored_binary).unwrap(),
        *expected,
        "binary fixture {name} model mismatch"
    );
}

#[test]
fn fixture_files_match_model() {
    check_fixture("minimal", &support::minimal_document());
    check_fixture("rich", &support::rich_document());
    check_fixture("opaque_widget", &support::opaque_widget_document());
}

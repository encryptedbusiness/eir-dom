#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(document) = eir::EirDocument::decode(data) {
        let _ = document.validate();
        if let Ok(json) = document.to_json() {
            let _ = eir::EirDocument::from_json(&json);
        }
        let _ = document.encode();
    }
    let _ = eir::EirDocument::from_json(&String::from_utf8_lossy(data));
});

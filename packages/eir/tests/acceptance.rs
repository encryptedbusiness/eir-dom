mod support;

use std::hint::black_box;
use std::time::Instant;

use eir::*;

#[test]
fn binary_size_gate_for_fixtures() {
    for (name, document) in [
        ("rich", support::rich_document()),
        ("article", support::article_document()),
    ] {
        let json = document.to_json().unwrap();
        let binary = document.encode().unwrap();
        let ratio = binary.len() as f64 / json.len() as f64;
        eprintln!(
            "{name}: {} binary bytes / {} JSON bytes = {:.2}%",
            binary.len(),
            json.len(),
            ratio * 100.0
        );
        assert!(ratio <= 0.16, "{name} binary size exceeds 16% of JSON");
    }
}

#[test]
#[ignore = "timing gate: run with `cargo test -p eir --release --test acceptance -- --ignored`"]
fn decode_is_at_least_7x_faster_than_json_parse() {
    let document = support::article_document();
    let json = document.to_json().unwrap();
    let binary = document.encode().unwrap();

    for _ in 0..20 {
        black_box(EirDocument::decode(&binary).unwrap());
        black_box(EirDocument::from_json(&json).unwrap());
    }

    let iterations = 500;
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(EirDocument::decode(&binary).unwrap());
    }
    let decode_time = start.elapsed();

    let start = Instant::now();
    for _ in 0..iterations {
        black_box(EirDocument::from_json(&json).unwrap());
    }
    let json_time = start.elapsed();

    let speedup = json_time.as_secs_f64() / decode_time.as_secs_f64();
    eprintln!(
        "decode: {:?}, JSON parse: {:?}, speedup: {:.1}x",
        decode_time, json_time, speedup
    );
    assert!(
        speedup >= 7.0,
        "binary decode must be at least 7x faster than JSON parse, got {speedup:.2}x"
    );
}

#[test]
#[ignore = "timing gate: run with `cargo test -p eir --release --test acceptance -- --ignored`"]
fn reflow_latency_gate() {
    let document = support::article_document();
    for _ in 0..5 {
        black_box(layout(&document, &LayoutOptions::default()).unwrap());
    }
    let iterations = 50usize;
    let start = Instant::now();
    for i in 0..iterations {
        let options = LayoutOptions {
            viewport_width: [320.0f32, 768.0, 1280.0, 1600.0][i % 4],
            viewport_height: 800.0,
            zoom: if i % 2 == 0 { 1.0 } else { 1.25 },
            ..Default::default()
        };
        black_box(layout(&document, &options).unwrap());
    }
    let elapsed = start.elapsed();
    eprintln!(
        "reflow: {elapsed:?} for {iterations} passes, avg {:?}",
        elapsed / iterations as u32
    );
    assert!(
        elapsed.as_millis() < 5000,
        "reflow of the article document exceeded the 5s budget: {elapsed:?}"
    );
}

/// Representative compiled article with varied prose across 64 paragraphs.
fn representative_article_html() -> String {
    let words = [
        "reflowable",
        "document",
        "layout",
        "engine",
        "content",
        "viewport",
        "measure",
        "typography",
        "render",
        "canvas",
        "paragraph",
        "structured",
        "semantic",
        "dictionary",
        "entropy",
        "binary",
        "client",
        "network",
        "secure",
        "payload",
    ];
    let mut html = String::from(
        "<html><head><title>Article</title></head><body><article><h1>Article heading</h1>",
    );
    let mut state: u32 = 123_456_789;
    for index in 0..64 {
        html.push_str("<p>");
        for _ in 0..18 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let word = words[(state as usize / 7) % words.len()];
            html.push_str(word);
            html.push(' ');
        }
        html.push_str(&format!("number{index}.</p>"));
    }
    html.push_str("</article></body></html>");
    html
}

fn representative_article_css() -> &'static str {
    "body { font-family: sans-serif; font-size: 16px; color: #222; margin: 16px; } \
     h1 { font-size: 32px; margin: 0 0 16px; } \
     p { margin: 0 0 12px; line-height: 1.5; }"
}

#[test]
fn compiled_eir_binary_is_at_least_6x_smaller_than_html() {
    let html = representative_article_html();
    let document = compile(&html, representative_article_css(), &mut DefaultCompileHost).unwrap();
    let binary = document.encode().unwrap();
    let ratio = binary.len() as f64 / html.len() as f64;
    eprintln!(
        "compiled article: {} binary bytes / {} HTML bytes = {:.2}% ({:.2}x smaller)",
        binary.len(),
        html.len(),
        ratio * 100.0,
        html.len() as f64 / binary.len() as f64
    );
    assert!(
        binary.len() * 6 <= html.len(),
        "EIR binary ({} bytes) must be at least 6x smaller than HTML ({} bytes)",
        binary.len(),
        html.len()
    );
}

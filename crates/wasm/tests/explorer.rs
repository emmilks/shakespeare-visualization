//! `Explorer` end to end on the small fixture corpus: native with `cargo test -p shakespeare-wasm`,
//! and as WebAssembly with `wasm-pack test --node crates/wasm`.

use corpus::Corpus;
use shakespeare_wasm::Explorer;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

fn explorer() -> Explorer {
    let text = include_str!("../../corpus/tests/fixtures/mini_pg100.txt");
    let bytes = Corpus::build(text).to_bytes();
    Explorer::new(&bytes).unwrap_or_else(|_| panic!("fixture corpus loads"))
}

fn is_json_object(s: &str) -> bool {
    s.starts_with('{') && s.ends_with('}')
}

#[test]
fn summary_lists_works() {
    let s = explorer().summary();
    assert!(is_json_object(&s));
    assert!(s.contains("\"works\":["), "{s}");
    assert!(s.contains("\"zipf\":[["), "{s}");
}

#[test]
fn stats_found_and_not_found() {
    let ex = explorer();
    let s = ex.stats("love", false);
    assert!(s.starts_with("{\"found\":true,\"query\":\"love\""), "{s}");
    let nf = ex.stats("lvoe", false);
    assert!(nf.starts_with("{\"found\":false"), "{nf}");
    assert!(nf.contains("\"suggestions\":[\"love\""), "{nf}");
}

#[test]
fn kwic_pages() {
    let ex = explorer();
    let k = ex.kwic("love", false, 0, 2);
    assert!(k.starts_with("{\"total\":"), "{k}");
    assert!(k.contains("\"matched\":\""), "{k}");
}

#[test]
fn kwic_sample_lines() {
    let ex = explorer();
    let k = ex.kwic_sample("the", false, 3);
    assert!(k.starts_with("{\"total\":"), "{k}");
    assert_eq!(k.matches("\"matched\":").count(), 3, "{k}");
    assert!(ex.kwic_sample("qzx", false, 3).starts_with("{\"found\":false"));
}

#[test]
fn complete_and_trie_view() {
    let ex = explorer();
    let c = ex.complete("lo", 3, false);
    assert!(c.starts_with("[{\"word\":"), "{c}");
    let v = ex.trie_view("love", false, 0, 0, 0, 0);
    assert!(v.contains("\"found\":true"), "{v}");
    assert!(v.contains("\"role\":\"target\""), "{v}");
    let e = ex.expand(0, false, 3, None);
    assert!(e.starts_with("{\"id\":0,"), "{e}");
}

// `JsError` only exists in a JS host, so this one runs as WebAssembly only.
#[cfg(target_arch = "wasm32")]
#[test]
fn rejects_bad_bytes() {
    assert!(Explorer::new(b"not a corpus").is_err());
}

/// An uploaded text: any text, built with the profile that fits it.
const UPLOAD: &str =
    "Title: A Tale\n\nCHAPTER I.\n\nThe cat sat on the mat.\n\nCHAPTER II.\n\nThe dog sat on the cat.\n";

#[test]
fn from_text_builds_an_uploaded_text() {
    let ex = Explorer::from_text(UPLOAD.as_bytes()).unwrap_or_else(|_| panic!("the text is accepted"));
    let s = ex.summary();
    assert!(s.starts_with("{\"profile\":\"generic\",\"edition\":"), "{s}");
    assert!(s.contains("\"warnings\":[]"), "{s}");
    assert!(s.contains("\"kind\":\"book\""), "{s}");
    let stats = ex.stats("cat", false);
    assert!(stats.starts_with("{\"found\":true,\"query\":\"cat\""), "{stats}");
}

#[test]
fn the_shakespeare_summary_names_its_profile() {
    assert!(explorer().summary().starts_with("{\"profile\":\"shakespeare\","));
}

// The refusal's message, as the page will show it (a `JsError`, so WebAssembly only).
#[cfg(target_arch = "wasm32")]
#[test]
fn from_text_refuses_a_binary_file() {
    let err = Explorer::from_text(b"PK\x03\x04 a zip renamed .txt").err().expect("refused");
    // A JS `Error`; its debug text includes the message.
    let shown = format!("{:?}", wasm_bindgen::JsValue::from(err));
    assert!(shown.contains("Line 1 contains the control character U+0003"), "{shown}");
}

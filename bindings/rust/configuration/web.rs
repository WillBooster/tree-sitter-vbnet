use super::{Branch, scan};
use js_sys::{Array, JsString, Uint32Array};
use serde::Serialize;
use std::ops::Range;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Projection<'a> {
    #[serde(with = "serde_wasm_bindgen::preserve")]
    source: JsString,
    #[serde(with = "serde_wasm_bindgen::preserve")]
    code: JsString,
    excluded: Option<&'a [Range<usize>]>,
    definitions: Vec<Range<usize>>,
    branches: Vec<Branch>,
    tested_symbols: Vec<String>,
    external_symbols: Vec<String>,
    line_starts: &'a [usize],
    #[serde(with = "serde_wasm_bindgen::preserve")]
    byte_offsets: Uint32Array,
}

#[wasm_bindgen(js_name = projectVbnet)]
pub fn project(source: JsString, definitions: Option<Vec<String>>) -> Result<JsValue, JsError> {
    let names = definitions
        .as_ref()
        .map(|v| v.iter().map(String::as_str).collect::<Vec<_>>());
    let text = String::from(&source);
    let (projection, ranges) = scan(&text, names.as_deref()).map_err(|e| JsError::new(&e))?;
    let excluded = ranges.as_deref();
    let code = mask(&source, &text, excluded.unwrap_or_default());
    let mut offsets = Vec::with_capacity(text.len() + 1);
    for (byte, c) in text.char_indices() {
        offsets.extend(std::iter::repeat_n(byte as u32, c.len_utf16()));
    }
    offsets.push(text.len() as u32);
    Ok(serde_wasm_bindgen::to_value(&Projection {
        source,
        code,
        excluded,
        definitions: projection.definitions,
        branches: projection.branches,
        tested_symbols: sorted(projection.tested_symbols),
        external_symbols: sorted(projection.external_symbols),
        line_starts: projection.view.line_index().starts(),
        byte_offsets: Uint32Array::from(offsets.as_slice()),
    })?)
}

fn sorted(names: std::collections::HashSet<String>) -> Vec<String> {
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_unstable();
    names
}

// UTF-8 conversion replaces unpaired surrogates. Copy visible runs from the original JS string.
fn mask(source: &JsString, text: &str, excluded: &[Range<usize>]) -> JsString {
    if excluded.is_empty() {
        return source.clone();
    }
    let parts = Array::new();
    let mut byte = 0;
    let mut unit = 0;
    for range in excluded {
        let start = unit + text[byte..range.start].encode_utf16().count() as u32;
        let width = text[range.clone()].encode_utf16().count() as u32;
        parts.push(&source.slice(unit, start));
        parts.push(&JsString::from(" ").repeat(width as i32));
        unit = start + width;
        byte = range.end;
    }
    parts.push(&source.slice(unit, source.length()));
    parts.join("")
}

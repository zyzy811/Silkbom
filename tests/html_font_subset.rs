//! Integration gate for on-demand `font_data`: both generation entry points
//! must emit exactly the board's text characters plus space, with the `?`
//! outline for codepoints the IBOM table cannot render.

use std::collections::BTreeSet;
use std::io::Read;

use serde_json::Value;
use silkbom::html::config::HtmlConfig;
use silkbom::html::template::Template;
use silkbom::ibom::{Drawing, Drawings, EdgesBbox, FaceLayers, IbomDoc, Metadata, PcbData};

fn text(s: &str) -> Drawing {
    Drawing::Text {
        pos: [0.0, 0.0],
        text: s.to_owned(),
        height: 1.0,
        width: 1.0,
        justify: [0, 0],
        thickness: 0.1,
        attr: vec![],
        angle: 0.0,
        is_ref: 0,
    }
}

fn sample_doc() -> IbomDoc {
    fn empty<T>() -> FaceLayers<Vec<T>> {
        FaceLayers {
            front: vec![],
            back: vec![],
        }
    }
    let drawings = Drawings {
        fabrication: empty(),
        silkscreen: FaceLayers {
            front: vec![text("ABα中")],
            back: vec![],
        },
    };
    let font_data = silkbom::stroke_font::font_data_for_drawings(&drawings);
    let pcbdata = PcbData {
        drawings,
        edges: vec![],
        edges_bbox: EdgesBbox {
            maxx: 0.0,
            maxy: 0.0,
            minx: 0.0,
            miny: 0.0,
        },
        font_data,
        footprints: vec![],
        metadata: Metadata {
            company: String::new(),
            date: String::new(),
            revision: String::new(),
            title: String::new(),
        },
        nets: vec![],
        tracks: empty(),
        zones: empty(),
        bom: None,
        ibom_version: None,
    };
    IbomDoc {
        components: vec![],
        pad_payload: Default::default(),
        pcbdata,
        spec_version: 3,
    }
}

fn base64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => panic!("unexpected base64 byte {c}"),
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    out
}

/// Extract the injected gzip+base64 `pcbdata` blob from a generated HTML.
fn decode_pcbdata(html: &str) -> Value {
    let marker = "var pcbdataGz = \"";
    let start = html.find(marker).expect("pcbdataGz marker") + marker.len();
    let end = html[start..].find('"').expect("base64 end") + start;
    let gz = base64_decode(&html[start..end]);
    let mut decoder = flate2::read::GzDecoder::new(&gz[..]);
    let mut json = String::new();
    decoder.read_to_string(&mut json).expect("gunzip pcbdata");
    serde_json::from_str(&json).expect("parse pcbdata json")
}

fn question_glyph() -> Value {
    let subset = silkbom::stroke_font::font_data_for_chars(['?'].into_iter());
    let mut glyph = serde_json::to_value(&subset["?"]).unwrap();
    // The HTML blob is rounded to 6 decimals by both generation paths.
    silkbom::html::serialize::round_floats(&mut glyph);
    glyph
}

fn assert_subset(html: &str) {
    let pcbdata = decode_pcbdata(html);
    let font_data = pcbdata["font_data"].as_object().expect("font_data object");
    let expected: BTreeSet<String> = [' ', 'A', 'B', 'α', '中']
        .iter()
        .map(|c| c.to_string())
        .collect();
    let actual: BTreeSet<String> = font_data.keys().cloned().collect();
    assert_eq!(actual, expected);
    assert_eq!(
        font_data["中"],
        question_glyph(),
        "missing glyph falls back to ?"
    );
}

#[test]
fn preview_path_subsets_font_data_and_is_idempotent() {
    let tpl = Template::load(None).unwrap();
    let cfg = HtmlConfig::default();
    let html = silkbom::html::generate_from_doc_to_string(sample_doc(), &tpl, &cfg).unwrap();
    assert_subset(&html);
    let again = silkbom::html::generate_from_doc_to_string(sample_doc(), &tpl, &cfg).unwrap();
    assert_eq!(html, again, "same doc must produce byte-identical HTML");
}

#[test]
fn render_path_subsets_font_data() {
    let tpl = Template::load(None).unwrap();
    let value = serde_json::to_value(sample_doc()).unwrap();
    let html = silkbom::html::generate_to_string(value, &tpl, &HtmlConfig::default()).unwrap();
    assert_subset(&html);
}

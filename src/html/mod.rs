//! JSON -> interactive BOM HTML generation (Rust port of the Python IBOM
//! `generate_file` pipeline, optimized rather than copied verbatim).
//!
//! Scope (P0): non-compressed single-pass template injection.
//!   - Read `assets/ibom/ibom.html` (and its css/js companions) from disk.
//!   - Inject `///CONFIG///` and `///PCBDATA///` (and the other placeholders)
//!     into the template in one pass.
//!   - `///PCBDATA///` is injected LAST (the largest chunk, single write).
//!
//! Deliberate divergences from the Python implementation (better, not copied):
//!   - `serde_json` emits UTF-8 raw text (no `\uXXXX` escaping) and no
//!     inter-token spaces, so the payload is smaller than Python's default
//!     `json.dumps` (which uses `ensure_ascii=True` + `", "` separators).
//!   - `-0.0` is normalized to `0.0` during float rounding so identical input
//!     always yields byte-identical HTML (Python leaks `-0.0`).
//!   - Template placeholders are replaced in a single scan, not N `str.replace`.

pub mod bom;
pub mod config;
mod font_subset;
pub mod padnumbers;
pub mod serialize;
pub mod template;
pub mod value;

use std::fs;
use std::path::Path;

use config::HtmlConfig;
use template::Template;

/// Result alias for the module's public entry points.
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// I/O or template/asset resolution failure.
    Io(String),
    /// Input JSON parse failure (not a valid genericjson/IBOM document).
    Parse(String),
    /// A required template placeholder was missing from the template.
    Template(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(m) => write!(f, "html io: {m}"),
            Error::Parse(m) => write!(f, "html parse: {m}"),
            Error::Template(m) => write!(f, "html template: {m}"),
        }
    }
}

impl std::error::Error for Error {}

/// Generate an interactive BOM HTML file from an IBOM genericjson document.
///
/// `input` is a `*.ibom.json` (genericjson v1 with a top-level `pcbdata` and
/// `components`). It may be either a mapper-produced file (Rust strong-typed
/// schema) or an official Cadence exportJson (Python-adapted, a *looser*
/// superset — extra component `attr`/pad `offset` fields, `arc` drawings,
/// typeless `svgpath` drawings). `output` is the `.html` to write.
/// `template_dir` defaults to the compiled-in `assets/ibom` snapshot when
/// `None`; pass `Some(dir)` to use an external, independently-versioned
/// template set (hot-upgradable without recompiling).
///
/// This file-I/O boundary reads into a `serde_json::Value` tree deliberately:
/// it must accept *any* legal IBOM variant, and a loose `Value` parse is the
/// correct shape for that. The memory-direct `preview` path (own mapper output,
/// exact schema) uses `generate_from_doc` instead and skips the tree entirely.
pub fn generate(
    input: &Path,
    output: &Path,
    template_dir: Option<&Path>,
    config: &HtmlConfig,
) -> Result<()> {
    let text = fs::read_to_string(input)
        .map_err(|e| Error::Io(format!("read {}: {e}", input.display())))?;
    let doc: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| Error::Parse(format!("{input:?}: {e}")))?;
    let tpl = Template::load(template_dir)?;
    let html = generate_to_string(doc, &tpl, config)?;
    fs::write(output, html).map_err(|e| Error::Io(format!("write {}: {e}", output.display())))?;
    Ok(())
}

/// Pure-memory counterpart of [`generate`]: a loose genericjson `Value` in,
/// HTML text out. No path is read or written; the caller owns the template
/// (built-in or external) and decides where the HTML goes.
///
/// Computes the BOM from `components`, moves `pcbdata` out (no deep copy),
/// rounds floats in place, and injects into the supplied template. This is the
/// only entry point for official exportJson documents, whose schema is a loose
/// superset of our strong-typed mapper output.
pub fn generate_to_string(
    mut doc: serde_json::Value,
    template: &Template,
    config: &HtmlConfig,
) -> Result<String> {
    // Extract the components array into the strong type (a small, one-time
    // `from_value` — not a whole-document tree) so `generate_bom` is shared
    // with the strong-typed `preview` path instead of duplicated.
    let components: Vec<crate::ibom::Component> = serde_json::from_value(
        doc.get("components")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    )
    .map_err(|e| Error::Parse(format!("parse components: {e}")))?;
    let bom = bom::generate_bom(&components, &config.fields);

    let inner = doc
        .get_mut("pcbdata")
        .map(serde_json::Value::take)
        .ok_or_else(|| Error::Parse("input has no pcbdata object".to_string()))?;
    let mut pcbdata = match inner {
        serde_json::Value::Object(m) => m,
        other => {
            return Err(Error::Parse(format!(
                "pcbdata must be an object, got {}",
                other
            )))
        }
    };
    if !bom.is_null() {
        pcbdata.insert("bom".to_string(), bom);
    }
    pcbdata.insert(
        "ibom_version".to_string(),
        serde_json::Value::String(config.ibom_version.clone()),
    );
    // External JSON may carry a stale/incomplete `font_data`; regenerate it
    // from the text drawings (plus space) before render_value rounds the tree.
    // The `.ibom.json` file itself is untouched.
    let chars = font_subset::collect_chars_value(pcbdata.get("drawings"));
    let font_data =
        serde_json::to_value(crate::stroke_font::font_data_for_chars(chars.into_iter()))
            .map_err(|e| Error::Parse(format!("serialize font_data: {e}")))?;
    pcbdata.insert("font_data".to_string(), font_data);
    let mut pcbdata_value = serde_json::Value::Object(pcbdata);
    template.render_value(&mut pcbdata_value, config)
}

/// Generate HTML directly from an in-memory `IbomDoc`, skipping the JSON file
/// round-trip. This is the memory-direct path used by `silkbom preview`
/// (BoardIR -> IBOM projection -> HTML, no intermediate `.ibom.json` file).
///
/// Takes `doc` **by value** so the inner `pcbdata` can be moved out with no
/// deep copy. The BOM is computed from `components` first, then `pcbdata` is
/// rounded (6-dec half-to-even, matching Python `round(x,6)`) and moved into
/// the template in place — no `Value` tree anywhere.
pub fn generate_from_doc(
    doc: crate::ibom::IbomDoc,
    output: &Path,
    template_dir: Option<&Path>,
    config: &HtmlConfig,
) -> Result<()> {
    let tpl = Template::load(template_dir)?;
    let html = generate_from_doc_to_string(doc, &tpl, config)?;
    fs::write(output, html).map_err(|e| Error::Io(format!("write {}: {e}", output.display())))?;
    Ok(())
}

/// Pure-memory counterpart of [`generate_from_doc`] for our own mapper output.
///
/// Takes `doc` **by value** so the inner `pcbdata` can be moved out with no
/// deep copy. The BOM is computed first, floats are rounded (6-decimal
/// half-to-even, matching Python `round(x,6)`), then the supplied template is
/// injected. No path is read or written.
pub fn generate_from_doc_to_string(
    doc: crate::ibom::IbomDoc,
    template: &Template,
    config: &HtmlConfig,
) -> Result<String> {
    let bom = bom::generate_bom(&doc.components, &config.fields);

    // The pad payload is a first-class projection field; the renderer only
    // serialises it. Kept before the `pcbdata` move below.
    let padnumbers_js = padnumbers::pad_numbers_js(&doc.pad_payload);

    let mut pcbdata = doc.pcbdata;
    if !bom.is_null() {
        pcbdata.bom = Some(bom);
    }
    pcbdata.ibom_version = Some(config.ibom_version.clone());

    let mut full = crate::ibom::IbomDoc {
        components: doc.components,
        pad_payload: crate::ibom::PadPayload::default(),
        pcbdata,
        spec_version: doc.spec_version,
    };
    // The mapper already emitted an on-demand `font_data`; just apply the same
    // 6-decimal half-to-even rounding as geometry.
    full.round_floats();

    template.render_with(
        &serialize::pcbdata_js(&full.pcbdata),
        &padnumbers_js,
        config,
    )
}

//! Template loading and single-pass placeholder injection.
//!
//! The default template set is compiled into the binary via `include_str!`,
//! so a released `silkbom` is a single self-contained executable. Developers
//! can still override it with `--template-dir <dir>` to hot-swap HTML/CSS/JS
//! without recompiling. `template.json` records the placeholder->file mapping
//! and a schema version for both sources.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::config::HtmlConfig;
use super::serialize::pcbdata_js;
use super::{Error, Result};

// 与 build.rs 共用同一剥离器；[cfg(test)] 下编译，不进发布二进制。
#[cfg(test)]
#[path = "../../dev/build-tools/strip_comments.rs"]
mod strip_comments;

/// The `template.json` manifest (schema 1).
#[derive(Debug, Deserialize)]
struct Manifest {
    schema: u32,
    template: String,
    files: BTreeMap<String, String>,
    #[serde(default)]
    optional_files: BTreeMap<String, String>,
}

/// Compile-time snapshot of `assets/ibom/`. CSS/JS comments are stripped by
/// `build.rs` into `OUT_DIR/ibom_min`; sources keep their comments.
const BUILTIN_MANIFEST: &str = include_str!("../../assets/ibom/template.json");
// build.rs 从上面的 template.json 生成 BUILTIN_FILES / CSS_PART / JS_PARTS。
// 清单只在 manifest 一处维护，debug/release 共用。
include!(concat!(env!("OUT_DIR"), "/ibom_min/manifest.rs"));

/// A loaded template set, ready to render.
pub struct Template {
    /// The `ibom.html` template text (placeholder-bearing).
    template: String,
    /// Placeholder `///XXX///` -> replacement content (already loaded from disk).
    parts: BTreeMap<String, String>,
}

impl Template {
    /// Load the template set. `None` uses the compiled-in snapshot; `Some(dir)`
    /// reads an external directory (developer override via `--template-dir`).
    pub fn load(dir: Option<&Path>) -> Result<Self> {
        match dir {
            Some(dir) => Self::load_from_disk(dir),
            None => Self::load_builtin(),
        }
    }

    fn load_builtin() -> Result<Self> {
        let manifest = parse_manifest(BUILTIN_MANIFEST, "builtin template.json")?;
        assemble(
            manifest,
            |name| {
                builtin_file(name).ok_or_else(|| {
                    Error::Template(format!("builtin template missing required file {name}"))
                })
            },
            |name| Ok(builtin_file(name).unwrap_or_default()),
        )
    }

    fn load_from_disk(dir: &Path) -> Result<Self> {
        let manifest_path = dir.join("template.json");
        let manifest_text = fs::read_to_string(&manifest_path)
            .map_err(|e| Error::Io(format!("read {}: {e}", manifest_path.display())))?;
        let manifest = parse_manifest(&manifest_text, &format!("{}", manifest_path.display()))?;
        assemble(
            manifest,
            |name| {
                let path = dir.join(name);
                fs::read_to_string(&path).map_err(|e| {
                    Error::Io(format!(
                        "read required template file {}: {e}",
                        path.display()
                    ))
                })
            },
            |name| read_or_empty(&dir.join(name)),
        )
    }

    /// Render the final HTML for a strong-typed `PcbData` (the `preview` path;
    /// the caller has already float-rounded it via `IbomDoc::round_floats`).
    pub fn render(&self, doc: &crate::ibom::PcbData, config: &HtmlConfig) -> Result<String> {
        self.render_with(
            &pcbdata_js(doc),
            super::padnumbers::no_pad_numbers_js(),
            config,
        )
    }

    /// Render the final HTML for a loose `Value` pcbdata (the `render` file-I/O
    /// path; floats are rounded in place here). The official path has no
    /// BRD-only pad numbers, so it injects the neutral `null` payload.
    pub fn render_value(&self, doc: &mut serde_json::Value, config: &HtmlConfig) -> Result<String> {
        self.render_with(
            &super::serialize::pcbdata_js_value(doc),
            super::padnumbers::no_pad_numbers_js(),
            config,
        )
    }

    /// Core single-pass placeholder injection given the already-built
    /// `///PCBDATA///` and `///PADNUMBERS///` JS chunks.
    ///
    /// Public so the pipeline can render a loaded `&Template` without binding
    /// to any source/output path; callers own loading and writing.
    pub fn render_with(
        &self,
        pcbdata: &str,
        padnumbers: &str,
        config: &HtmlConfig,
    ) -> Result<String> {
        let template = &self.template;
        let config_js = config.to_config_js();

        // Single-pass placeholder scan: replace every known placeholder in one
        // walk instead of N `.replace()` calls (each of which rescans + copies).
        //
        // Placeholders are exactly `///NAME///` (no `/` inside NAME). The
        // template also contains separator lines of many `/` (e.g. `///////`),
        // which must NOT be mistaken for placeholders — so we match the tight
        // `///` + name + `///` shape explicitly.
        //
        // Non-placeholder runs are copied as whole `&str` slices (NOT
        // byte-by-byte `u8 as char`), which preserves multi-byte UTF-8 exactly.
        let mut out =
            String::with_capacity(template.len() + pcbdata.len() + padnumbers.len() + 4096);
        let bytes = template.as_bytes();
        let mut i = 0;
        let mut literal_start = 0; // byte offset of the current literal run
        while i < bytes.len() {
            if bytes[i] == b'/'
                && i + 5 < bytes.len()
                && bytes[i + 1] == b'/'
                && bytes[i + 2] == b'/'
            {
                if let Some(rel) = find_placeholder_end(&bytes[i + 3..]) {
                    let close = i + 3 + rel; // index of the closing '/'
                                             // Flush the literal run before this placeholder.
                    if literal_start < i {
                        out.push_str(&template[literal_start..i]);
                    }
                    let name = &template[i..close + 3];
                    let content = match name {
                        "///CONFIG///" => &config_js,
                        "///PCBDATA///" => pcbdata,
                        "///PADNUMBERS///" => padnumbers,
                        _ => self.parts.get(name).map(String::as_str).unwrap_or(""),
                    };
                    out.push_str(content);
                    i = close + 3;
                    literal_start = i;
                    continue;
                }
            }
            i += 1;
        }
        // Flush the trailing literal run.
        if literal_start < template.len() {
            out.push_str(&template[literal_start..]);
        }
        Ok(out)
    }
}

/// Find the end of a `///NAME///` placeholder starting right after the opening
/// `///`. Returns the byte offset (relative to the slice start) of the closing
/// `/`, or `None` if the following bytes are not a well-formed placeholder.
///
/// NAME is exactly `[A-Z_]+` (uppercase letters + underscore). Any other byte —
/// a slash (separator run), a newline, a lowercase letter — rejects the match.
fn find_placeholder_end(s: &[u8]) -> Option<usize> {
    let mut j = 0;
    while j < s.len() {
        match s[j] {
            b'A'..=b'Z' | b'_' => j += 1,
            b'/' => {
                // Closing "///": valid only if we consumed a non-empty name.
                if j > 0 && j + 2 < s.len() && s[j + 1] == b'/' && s[j + 2] == b'/' {
                    return Some(j);
                }
                return None;
            }
            _ => return None,
        }
    }
    None
}

fn parse_manifest(text: &str, source: &str) -> Result<Manifest> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|e| Error::Template(format!("parse {source}: {e}")))?;
    if manifest.schema != 1 {
        return Err(Error::Template(format!(
            "unsupported template schema {} in {source} (expected 1)",
            manifest.schema
        )));
    }
    Ok(manifest)
}

fn assemble<F, G>(manifest: Manifest, mut required: F, mut optional: G) -> Result<Template>
where
    F: FnMut(&str) -> Result<String>,
    G: FnMut(&str) -> Result<String>,
{
    let template = required(&manifest.template)?;
    if template.is_empty() {
        return Err(Error::Template(format!(
            "{} missing or empty",
            manifest.template
        )));
    }

    let mut parts = BTreeMap::new();
    for (file, placeholder) in &manifest.files {
        parts.insert(placeholder.clone(), required(file)?);
    }
    // Optional user files: empty when absent (Python behavior).
    for (file, placeholder) in &manifest.optional_files {
        parts.insert(placeholder.clone(), optional(file)?);
    }
    Ok(Template { template, parts })
}

fn builtin_file(name: &str) -> Option<String> {
    BUILTIN_FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, content)| (*content).to_string())
}

fn read_or_empty(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::Io(format!("read {}: {e}", path.display()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression guard: multi-byte UTF-8 (Chinese) in the template must
    /// survive the single-pass scan byte-for-byte. The old implementation
    /// pushed `bytes[i] as char`, which mojibake'd every non-ASCII byte.
    #[test]
    fn utf8_template_survives_scan() {
        let template = Template {
            template: "<div>深色模式</div>\n///PCBDATA///\n<span>全屏</span>".to_string(),
            parts: BTreeMap::new(),
        };
        let doc = crate::ibom::PcbData {
            drawings: crate::ibom::Drawings {
                fabrication: crate::ibom::FaceLayers {
                    front: vec![],
                    back: vec![],
                },
                silkscreen: crate::ibom::FaceLayers {
                    front: vec![],
                    back: vec![],
                },
            },
            edges: vec![],
            edges_bbox: crate::ibom::EdgesBbox {
                maxx: 0.0,
                maxy: 0.0,
                minx: 0.0,
                miny: 0.0,
            },
            font_data: BTreeMap::new(),
            footprints: vec![],
            metadata: crate::ibom::Metadata {
                company: String::new(),
                date: String::new(),
                revision: String::new(),
                title: String::new(),
            },
            nets: vec![],
            tracks: crate::ibom::FaceLayers {
                front: vec![],
                back: vec![],
            },
            zones: crate::ibom::FaceLayers {
                front: vec![],
                back: vec![],
            },
            bom: None,
            ibom_version: None,
        };
        let cfg = HtmlConfig::default();
        let out = template.render(&doc, &cfg).unwrap();
        assert!(out.contains("深色模式"), "utf8 literal corrupted: {out}");
        assert!(out.contains("全屏"));
        assert!(!out.contains("///PCBDATA///"), "placeholder not replaced");
        assert!(out.contains("var pcbdata"));
    }

    /// Regression guard: the compiled-in snapshot must stay identical to
    /// `assets/ibom/` used by `--template-dir` in development, modulo the
    /// compile-time comment stripping. Without this, a template edit passes
    /// local tests but never reaches released binaries.
    #[test]
    fn builtin_snapshot_matches_disk_assets() {
        let builtin = Template::load(None).expect("builtin template");
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ibom");
        let disk = Template::load(Some(&assets)).expect("disk template");
        assert_eq!(builtin.template, disk.template, "ibom.html drifted");
        let stripped = fs::read_to_string(Path::new(env!("OUT_DIR")).join("ibom_min/stripped.txt"))
            .expect("read strip marker")
            .trim()
            == "1";
        assert_eq!(
            builtin.parts.len(),
            disk.parts.len(),
            "template file set drifted"
        );
        for (name, builtin_text) in &builtin.parts {
            let disk_text = disk
                .parts
                .get(name)
                .unwrap_or_else(|| panic!("disk template missing {name}"));
            let expected = if !stripped {
                disk_text.clone()
            } else if name == super::CSS_PART {
                super::strip_comments::strip_css_comments(disk_text)
            } else if super::JS_PARTS.contains(&name.as_str()) {
                super::strip_comments::strip_js_comments(disk_text)
            } else {
                disk_text.clone()
            };
            assert_eq!(
                *builtin_text, expected,
                "embedded template file {name} drifted"
            );
        }
    }
}

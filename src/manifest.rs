//! Sample registry — the single source of truth for test/demo boards.
//!
//! `tests/samples_manifest.json` used to be parsed by seven shell/Python
//! here-doc fragments across `build.sh` and `dev/scripts/gen_verify_html.sh`.
//! This module is the one implementation; the `silkbom samples` subcommand and
//! all library callers share these queries.
//!
//! The manifest is data, not product configuration: it never affects a BRD
//! conversion. Its only job is resolving role/name/group/version → board path.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Deserialize)]
pub struct SampleManifest {
    pub schema: u32,
    /// Root relative to the repository, normally `data/samples`.
    pub root: PathBuf,
    #[serde(default)]
    pub eda_roots: Vec<String>,
    #[serde(default)]
    pub samples: Vec<Sample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    pub id: String,
    pub eda: String,
    pub version: String,
    pub group: String,
    pub name: String,
    pub magic: String,
    pub path: PathBuf,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub copper_layers: Option<u32>,
}

/// Query shape matching every lookup the build scripts need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleQuery {
    /// `role == key` (primary / parity).
    Role(String),
    /// `name == key` or `key` is in aliases.
    Name(String),
    /// `name == key`, `group == key`, or `key` is in aliases.
    Selector(String),
    /// `group == key`.
    Group(String),
    /// All samples whose version starts with `"17."`.
    Supported17,
    All,
}

/// Scalar projection of a sample for shell consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleField {
    Id,
    Name,
    Group,
    /// Group, falling back to name (used as the golden/BOARD name).
    GoldenName,
    Path,
    /// Raw manifest value.
    Role,
    Version,
    /// Full sample as JSON (one object per line).
    Json,
}

impl SampleManifest {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::io(format!("read {}: {}", path.display(), e)))?;
        let manifest: Self = serde_json::from_str(&text).map_err(Error::from)?;
        if manifest.schema != 2 {
            return Err(Error::parse(format!(
                "unsupported samples manifest schema {} (expected 2)",
                manifest.schema
            )));
        }
        Ok(manifest)
    }

    pub fn query(&self, query: &SampleQuery) -> Vec<&Sample> {
        match query {
            SampleQuery::Role(role) => self.samples.iter().filter(|s| s.role == *role).collect(),
            SampleQuery::Name(key) => self
                .samples
                .iter()
                .filter(|s| s.name == *key || s.aliases.iter().any(|a| a == key))
                .collect(),
            SampleQuery::Selector(key) => self
                .samples
                .iter()
                .filter(|s| s.name == *key || s.group == *key || s.aliases.iter().any(|a| a == key))
                .collect(),
            SampleQuery::Group(key) => self.samples.iter().filter(|s| s.group == *key).collect(),
            SampleQuery::Supported17 => self
                .samples
                .iter()
                .filter(|s| s.version.starts_with("17."))
                .collect(),
            SampleQuery::All => self.samples.iter().collect(),
        }
    }

    /// Resolve a board path relative to `repo_root`. No existence check: the
    /// caller decides whether a missing sample is fatal (build.sh warns for
    /// optional parity boards).
    pub fn board_path(&self, repo_root: &Path, sample: &Sample) -> PathBuf {
        repo_root.join(&self.root).join(&sample.path)
    }
}

/// Format query results as deterministic plain text lines (shell-friendly).
pub fn format_results(
    manifest: &SampleManifest,
    results: &[&Sample],
    field: SampleField,
    repo_root: Option<&Path>,
) -> Result<String> {
    let mut out = String::new();
    for sample in results {
        let value = match field {
            SampleField::Id => sample.id.clone(),
            SampleField::Name => sample.name.clone(),
            SampleField::Group => sample.group.clone(),
            SampleField::GoldenName => {
                if sample.group.is_empty() {
                    sample.name.clone()
                } else {
                    sample.group.clone()
                }
            }
            SampleField::Path => match repo_root {
                Some(root) => manifest
                    .board_path(root, sample)
                    .to_string_lossy()
                    .into_owned(),
                None => sample.path.to_string_lossy().into_owned(),
            },
            SampleField::Role => sample.role.clone(),
            SampleField::Version => sample.version.clone(),
            SampleField::Json => serde_json::to_string(sample).map_err(Error::from)?,
        };
        out.push_str(&value);
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> SampleManifest {
        serde_json::from_str(
            r#"{
              "schema": 2,
              "root": "data/samples",
              "eda_roots": ["Allegro"],
              "samples": [
                {"id":"a","eda":"Allegro","version":"17.2","group":"g1","name":"n1","magic":"0x1","path":"p1.brd","role":"primary","aliases":["alias1"]},
                {"id":"b","eda":"Allegro","version":"16.4","group":"g2","name":"n2","magic":"0x2","path":"p2.brd","role":"parity"}
              ]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn role_and_name_queries_match_shell_semantics() {
        let m = fixture();
        let primary = m.query(&SampleQuery::Role("primary".into()));
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].name, "n1");
        assert_eq!(m.query(&SampleQuery::Name("alias1".into())).len(), 1);
        assert_eq!(m.query(&SampleQuery::Selector("g2".into())).len(), 1);
        assert_eq!(m.query(&SampleQuery::Supported17).len(), 1);
    }

    #[test]
    fn board_path_joins_repo_root_and_manifest_root() {
        let m = fixture();
        let s = &m.query(&SampleQuery::All)[0];
        assert_eq!(
            m.board_path(Path::new("repo"), s),
            Path::new("repo/data/samples/p1.brd")
        );
    }
}

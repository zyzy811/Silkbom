//! BoardIR document version seam (L2-01).
//!
//! `schema_version` is a semantic version string (`major.minor.patch`),
//! currently `1.0.0`. There is no separate minor field: additive changes are
//! carried by the patch component and still require the strong type to match.
//! A major bump is breaking and needs an explicit upgrade arm here; this
//! module is that single entry point.
//!
//! The JSON Schema pins the field with `const: "1.0.0"`. An unknown version is
//! always an error — never a silent `serde(default)` that drops
//! diagnostics/provenance (ADR-001, L2-02).

use serde::de::{DeserializeSeed, MapAccess, Visitor};
use serde_json::Value;

/// Current BoardIR version, `major.minor.patch`.
pub const CURRENT_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub fn current() -> Self {
        Self {
            major: 1,
            minor: 0,
            patch: 0,
        }
    }

    fn parse(s: &str) -> Result<Self, String> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(format!(
                "schema_version must be a semantic version \"major.minor.patch\", got '{}'",
                s
            ));
        }
        let mut nums = [0u32; 3];
        for (slot, part) in nums.iter_mut().zip(parts) {
            *slot = part.parse::<u32>().map_err(|_| {
                format!(
                    "schema_version must contain non-negative integer parts, got '{}'",
                    s
                )
            })?;
        }
        Ok(Self {
            major: nums[0],
            minor: nums[1],
            patch: nums[2],
        })
    }
}

/// Shared parse for the `schema_version` field, with actionable errors.
///
/// Both the `Value` path (`upgrade`) and the streaming text path
/// (`upgrade_str`) call this exact function, so a caller switching between
/// them cannot observe different diagnostics.
fn version_from_value(v: Option<&Value>) -> Result<Version, String> {
    match v {
        None => Err(format!(
            "BoardIR is missing schema_version (expected {})",
            CURRENT_VERSION
        )),
        Some(Value::String(s)) => Version::parse(s),
        Some(x) => Err(format!(
            "schema_version must be a string like \"{}\", got {}",
            CURRENT_VERSION, x
        )),
    }
}

/// Parse the version field from a BoardIR JSON object.
pub fn version_of(v: &Value) -> Result<Version, String> {
    version_from_value(v.get("schema_version"))
}

/// Reject any version other than the current one with one canonical text.
fn check_version(ver: &Version) -> Result<(), String> {
    if *ver == Version::current() {
        Ok(())
    } else {
        Err(format!(
            "unsupported BoardIR version {}.{}.{} (supported {}); re-export with `silkbom parse`",
            ver.major, ver.minor, ver.patch, CURRENT_VERSION
        ))
    }
}

/// Upgrade / validate entry point for every BoardIR consumer.
///
/// Only one version is loadable today; additive fields are handled by serde
/// defaults in the strong type, so no transformation is needed. A future
/// breaking change adds an upgrade arm in [`check_version`] — callers never
/// branch on the version themselves.
pub fn upgrade(v: Value) -> Result<Value, String> {
    let ver = version_of(&v)?;
    check_version(&ver)?;
    Ok(v)
}

/// Validate a BoardIR document's version straight from its JSON text without
/// building a `serde_json::Value` tree.
///
/// This streams a tiny `VersionProbe` over the input to read just
/// `schema_version`, runs the same parse and check as [`upgrade`], and leaves
/// the caller to `from_str::<BoardIr>` the text directly — one parse, no Value
/// tree. Actionable error strings are identical to [`upgrade`].
pub fn upgrade_str(text: &str) -> Result<Version, String> {
    let mut de = serde_json::Deserializer::from_str(text);
    let raw = VersionProbe
        .deserialize(&mut de)
        .map_err(|e| format!("parse BoardIR version: {}", e))?;
    let version = version_from_value(raw.as_ref())?;
    check_version(&version)?;
    Ok(version)
}

/// Validate and deserialise a BoardIR document from JSON text in one pass.
///
/// `upgrade_str` streams only the version field (no `Value` tree), then
/// `from_str::<BoardIr>` parses the text directly into the strong type. This
/// is the library-level replacement for the CLI-private helper that used to
/// live in `bin/silkbom.rs`; every BoardIR consumer shares it.
///
/// # Errors
///
/// Returns an error for missing/unsupported versions, malformed JSON, or a
/// document that does not satisfy the BoardIR 1.0.0 strong type.
pub fn board_ir_from_str(text: &str) -> crate::error::Result<crate::ir::BoardIr> {
    upgrade_str(text)?;
    serde_json::from_str(text).map_err(crate::error::Error::from)
}

/// Streams just `schema_version` out of a BoardIR document.
///
/// This visitor ignores every other key and value (via `IgnoredAny`), so a
/// 5 MB document costs a single pass with no retained `Value` nodes — the
/// whole point of [`upgrade_str`].
struct VersionProbe;

impl<'de> DeserializeSeed<'de> for VersionProbe {
    type Value = Option<Value>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for VersionProbe {
    type Value = Option<Value>;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a BoardIR object with a schema_version field")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        // Only this one tiny value is materialised; every other field is
        // skipped with IgnoredAny, so a 5 MB document still costs no Value tree.
        let mut version: Option<Value> = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == "schema_version" {
                version = Some(map.next_value::<Value>()?);
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_current_version() {
        let v = json!({"schema_version": "1.0.0"});
        assert_eq!(version_of(&v).unwrap(), Version::current());
        assert!(upgrade(v).is_ok());
    }

    #[test]
    fn rejects_missing_wrong_type_and_other_versions() {
        assert!(version_of(&json!({})).unwrap_err().contains("missing"));
        assert!(version_of(&json!({"schema_version": 4}))
            .unwrap_err()
            .contains("string"));
        assert!(version_of(&json!({"schema_version": "4"}))
            .unwrap_err()
            .contains("major.minor.patch"));
        assert!(version_of(&json!({"schema_version": "1.0"}))
            .unwrap_err()
            .contains("major.minor.patch"));
        assert!(version_of(&json!({"schema_version": "1.a.0"}))
            .unwrap_err()
            .contains("non-negative integer"));
        for other in ["1.0.1", "4.0.0"] {
            assert!(
                upgrade(json!({"schema_version": other}))
                    .unwrap_err()
                    .contains("unsupported"),
                "{other} must be unsupported"
            );
        }
    }

    #[test]
    fn upgrade_str_streams_version_without_value_tree() {
        // Valid current document, including a large nested field the probe
        // must skip via IgnoredAny.
        let text = r#"{"schema_version":"1.0.0","board":{"title":"x"},"nets":[{"name":"GND","pins":[[1,2],[3,4]]}],"footprints":[{"component_ref":"U1","center":[0.0,0.0],"pads":[]}]}"#;
        assert_eq!(upgrade_str(text).unwrap(), Version::current());

        // Same actionable errors as `upgrade`, from raw text.
        assert!(upgrade_str(r#"{}"#).unwrap_err().contains("missing"));
        assert!(upgrade_str(r#"{"schema_version":4}"#)
            .unwrap_err()
            .contains("string"));
        assert!(upgrade_str(r#"{"schema_version":"4.0.0"}"#)
            .unwrap_err()
            .contains("unsupported"));
    }

    #[test]
    fn value_and_streaming_paths_emit_identical_semantic_errors() {
        let cases = [
            (json!({}), "{}".to_owned()),
            (
                json!({"schema_version": 4}),
                r#"{"schema_version":4}"#.to_owned(),
            ),
            (
                json!({"schema_version": "1.0"}),
                r#"{"schema_version":"1.0"}"#.to_owned(),
            ),
            (
                json!({"schema_version": "1.a.0"}),
                r#"{"schema_version":"1.a.0"}"#.to_owned(),
            ),
        ];
        for (value, text) in cases {
            assert_eq!(
                version_of(&value).unwrap_err(),
                upgrade_str(&text).unwrap_err(),
                "diagnostics drifted for {text}"
            );
        }
    }
}

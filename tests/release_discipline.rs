//! Release discipline gate: version and schema contracts stay consistent with
//! Cargo.toml, CHANGELOG.md and the Rust exporter. C++ reference artifacts are
//! archived and no longer participate in release gates.

use serde_json::Value;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Concatenate every source file of the split `field_reader` module. The
/// exporter assertions below apply to the module as a whole, not to whichever
/// submodule happens to hold the matching text today.
fn field_reader_sources() -> String {
    let dir = root().join("src/field_reader");
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().map(|e| e == "rs").unwrap_or(false) {
            out.push_str(&std::fs::read_to_string(path).unwrap());
        }
    }
    out
}

fn cargo_version() -> String {
    let toml = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    toml.lines()
        .find(|l| l.starts_with("version = "))
        .and_then(|l| l.split('"').nth(1))
        .expect("Cargo.toml version")
        .to_owned()
}

#[test]
fn cargo_version_is_three_component_semver() {
    let v = cargo_version();
    let parts: Vec<&str> = v.split('.').collect();
    assert_eq!(parts.len(), 3, "version {v} must be MAJOR.MINOR.PATCH");
    for p in parts {
        let n: u64 = p.parse().expect("numeric semver component");
        assert!(!p.starts_with('0') || p == "0", "no leading zeros: {v}");
        let _ = n;
    }
    assert!(
        !v.starts_with('v'),
        "Cargo.toml version must not carry 'v' prefix"
    );
}

#[test]
fn changelog_has_current_version_section() {
    let log = std::fs::read_to_string(root().join("CHANGELOG.md")).unwrap();
    let v = cargo_version();
    assert!(
        log.contains(&format!("## {v} ")),
        "CHANGELOG.md missing section '## {v} '"
    );
}

#[test]
fn schema_version_contract_is_1_0_0() {
    // The data contract version is semantic, not a code version. It is a single
    // `major.minor.patch` string; there is no separate minor field.
    let schema = std::fs::read_to_string(root().join("schemas/board_ir.schema.json")).unwrap();
    assert!(
        schema.contains("\"schema_version\": {")
            && schema.contains("\"type\": \"string\"")
            && schema.contains("\"const\": \"1.0.0\""),
        "BoardIR schema must pin schema_version to the string 1.0.0"
    );
    // Every consumer funnels through the library version seam. The CLI is the
    // only decoding port: it calls `schema_version::board_ir_from_str` directly
    // before `Pipeline::project`. The pipeline itself never decodes JSON — its
    // former `board_ir_from_json` pass-through was removed as dead code.
    let seam = std::fs::read_to_string(root().join("src/schema_version.rs")).unwrap();
    let commands = std::fs::read_to_string(root().join("src/bin/silkbom/commands.rs")).unwrap();
    assert!(
        seam.contains("pub fn upgrade_str") && seam.contains("pub fn board_ir_from_str"),
        "schema_version must expose the shared version + decode entry points"
    );
    assert!(
        commands.contains("schema_version::board_ir_from_str"),
        "CLI must decode BoardIR through the shared version seam"
    );
}

#[test]
fn board_ir_schema_graphic_width_is_unambiguous() {
    // L2-04: `graphic.width` used to be declared twice (line width and font
    // CharWidth). JSON keeps only the last key, so the line-width contract
    // was silently shadowed. Font width now has its own field name.
    let schema = std::fs::read_to_string(root().join("schemas/board_ir.schema.json")).unwrap();
    let start = schema.find("\"graphic\": {").expect("graphic definition");
    let rest = &schema[start..];
    let end = rest
        .find("\n    \"track\": {")
        .expect("next definition after graphic");
    let graphic = &rest[..end];
    assert_eq!(
        graphic.matches("\"width\":").count(),
        1,
        "graphic must declare exactly one `width` key (line width only)"
    );
    assert_eq!(
        graphic.matches("\"char_width\":").count(),
        1,
        "font CharWidth must have its own unambiguous key"
    );

    let reader = field_reader_sources();
    assert!(
        reader.contains("char_width: nm(width)"),
        "Rust exporter must emit the renamed font-width field as integer nm"
    );
}

#[test]
fn board_ir_has_no_zero_entropy_fields() {
    // L2-07: every net had `constraint_set: null` and every via had
    // `type: "via"`. Neither carried information nor had a consumer, so the
    // faithful core must not pretend they are meaningful fields.
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("schemas/board_ir.schema.json")).unwrap(),
    )
    .unwrap();
    assert!(
        schema["properties"]["nets"]["items"]["properties"]
            .get("constraint_set")
            .is_none(),
        "net constraint_set must not be declared when it is always null"
    );
    assert!(
        schema["definitions"]["via"]["properties"]
            .get("type")
            .is_none(),
        "via.type must not be declared when it is always the literal 'via'"
    );

    let reader = field_reader_sources();
    assert!(
        !reader.contains("\"constraint_set\":"),
        "Rust exporter must not fabricate a JSON constraint_set key"
    );
    assert!(
        !reader.contains("\"type\": \"via\""),
        "Rust exporter must not emit the constant via.type"
    );
    assert!(
        reader.contains("W-CONSTRAINT-UNMODELED"),
        "unmodeled x1D/x2C constraint objects must be recorded explicitly"
    );
}

#[test]
fn board_ir_copper_collections_are_strong_typed() {
    // L2-06: every observed pad number is a string, and tracks/vias/zones
    // have stable object shapes. Keep the numeric leaves as raw JSON values
    // so int-vs-float spelling survives, but stop treating whole collections
    // as untyped `serde_json::Value`.
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("schemas/board_ir.schema.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        schema["definitions"]["pad"]["properties"]["number"]["type"],
        Value::String("string".to_owned()),
        "pad.number must be typed as a string"
    );

    let ir = std::fs::read_to_string(root().join("src/ir.rs")).unwrap();
    for declaration in [
        "pub tracks: BTreeMap<String, Vec<Track>>",
        "pub vias: Vec<Via>",
        "pub zones: BTreeMap<String, Vec<Zone>>",
    ] {
        assert!(
            ir.contains(declaration),
            "missing typed field: {declaration}"
        );
    }
    for raw in [
        "pub tracks: serde_json::Value",
        "pub vias: serde_json::Value",
        "pub zones: serde_json::Value",
    ] {
        assert!(!ir.contains(raw), "untyped field still present: {raw}");
    }
}

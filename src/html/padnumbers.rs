//! JS injection for the pad-number payload carried by `IbomDoc`.
//!
//! The payload data (`numbers` / `mounts`) is a first-class field produced by
//! the mapper; this module only serialises it into the gzip+base64 chunk
//! injected through `///PADNUMBERS///`, using the same loader shape as
//! `pcbdata`. The official `render` (`.ibom.json`) path has no such data and
//! injects `null` for both globals plus a resolved ready promise.

use crate::html::serialize::{base64_encode, gzip_compress};
use crate::ibom::PadPayload;

/// Same gzip(level 6, mtime=0) + base64 + `DecompressionStream` loading scheme
/// as `pcbdata_wrapper`, so the payload size and async semantics match. Both
/// globals are set from the single decompressed payload so front-end code
/// never sees a half-initialized side channel.
fn pad_numbers_wrapper(json: &str) -> String {
    let gz = gzip_compress(json.as_bytes());
    let b64 = base64_encode(&gz);
    format!(
        "var padnumbers = null;\n\
         var padmounts = null;\n\
         var padnumbersGz = \"{b64}\";\n\
         var padnumbersReady = (async function () {{\n\
           var bin = Uint8Array.from(atob(padnumbersGz), function (c) {{ return c.charCodeAt(0); }});\n\
           var text = await new Response(new Blob([bin]).stream()\n\
             .pipeThrough(new DecompressionStream('gzip'))).text();\n\
           var payload = JSON.parse(text);\n\
           padnumbers = payload.numbers;\n\
           padmounts = payload.mounts;\n\
         }})();\n\
         padnumbersReady.catch(function () {{}});"
    )
}

/// JS chunk for the `///PADNUMBERS///` placeholder (BRD path).
///
/// Takes the typed payload from `IbomDoc`. Serialisation uses struct field
/// order (`mounts` then `numbers`, alphabetical), matching the historical
/// `json!({"numbers":..., "mounts":...})` BTreeMap byte order exactly.
pub fn pad_numbers_js(payload: &PadPayload) -> String {
    let json = serde_json::to_string(payload)
        .unwrap_or_else(|_| "{\"mounts\":{},\"numbers\":{}}".to_string());
    pad_numbers_wrapper(&json)
}

/// Official `.ibom.json` render path: no BRD-only numbers, but the global
/// names and their ready promise still exist so front-end code needs no
/// `typeof` guards and callers can `await padnumbersReady` uniformly.
pub fn no_pad_numbers_js() -> &'static str {
    "var padnumbers = null;\nvar padmounts = null;\nvar padnumbersReady = Promise.resolve();"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn wrapper_defines_both_globals_and_loads_one_payload() {
        let js = pad_numbers_js(&PadPayload::default());
        assert!(js.starts_with("var padnumbers = null;\nvar padmounts = null;\n"));
        assert!(js.contains("var padnumbersGz = \""));
        assert!(js.contains("DecompressionStream('gzip')"));
        assert!(js.contains("var payload = JSON.parse(text);"));
        assert!(js.contains("padnumbers = payload.numbers;"));
        assert!(js.contains("padmounts = payload.mounts;"));
        assert!(js.contains("padnumbersReady.catch(function () {});"));
        let start = js.find("var padnumbersGz = \"").unwrap() + "var padnumbersGz = \"".len();
        let end = js[start..].find('"').unwrap() + start;
        assert!(!js[start..end].contains("</"), "base64 must be script-safe");
    }

    #[test]
    fn payload_serialisation_keeps_historical_key_order() {
        let mut payload = PadPayload::default();
        payload
            .numbers
            .insert("C1".to_owned(), vec![("1".to_owned(), 1.0, -2.0)]);
        payload.mounts.insert("C1".to_owned(), "SMT".to_owned());
        let json = serde_json::to_string(&payload).unwrap();
        assert_eq!(
            json, r#"{"mounts":{"C1":"SMT"},"numbers":{"C1":[["1",1.0,-2.0]]}}"#,
            "serialised key/triple order must match the pre-scheme-B payload"
        );
        let _: Value = serde_json::from_str(&json).unwrap();
    }

    #[test]
    fn official_path_defines_padmounts_too() {
        assert_eq!(
            no_pad_numbers_js(),
            "var padnumbers = null;\nvar padmounts = null;\nvar padnumbersReady = Promise.resolve();"
        );
    }
}

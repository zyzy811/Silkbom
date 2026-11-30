//! Payload serialization for the inline `<script>` data blob.
//!
//! The pcbdata JSON is gzip-compressed (level 6, `mtime=0` for deterministic
//! output) then base64-encoded, and wrapped in an async `DecompressionStream`
//! loader — the same scheme the upstream InteractiveHtmlBom fork ships. This
//! keeps the HTML a single self-contained file (base64 is decoded in-memory,
//! no `fetch`, so `file://` works) while cutting the payload to ~1/6 of the
//! plain JSON. See `docs/HTML_LOAD_PERF_PLAN.md` for measurements and rationale.

use std::io::Write;

use flate2::{Compression, GzBuilder};
use serde_json::Value;

/// Escape a JSON string for safe embedding inside a `<script>` element:
/// `</` -> `<\/` prevents premature closing of the script tag. Python's
/// `escape_script_json` does exactly this on the final string.
///
/// Note: the gzip path no longer needs this (base64 output has no `</`), but
/// it is retained for the potential non-compressed path and for tests.
///
/// Fast path: `</` is vanishingly rare in PCB data (it only appears if a
/// metadata/component string literally contains `</`), so we first probe with
/// `find` and return the input untouched (zero-copy) when absent — avoiding
/// `str::replace`'s unconditional full allocation on the ~2MB payload.
pub fn escape_script_json(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains("</") {
        return std::borrow::Cow::Borrowed(s);
    }
    std::borrow::Cow::Owned(s.replace("</", "<\\/"))
}

/// Round a float for JSON emission with canonical zero.
///
/// Half-to-even (banker's) rounding — the IEEE 754 default, exposed as
/// `f64::round_ties_even`: `round(2.5)==2`, `round(3.5)==4`,
/// `round(-2.5)==-2`, `round(-3.5)==-4`. Ties go to the nearest *even*.
///
/// This is deliberately NOT an exact copy of Python's `round()`: Python's
/// `round(2.675, 2)` returns `2.67` because `2.675` is not representable in
/// binary floating point, whereas this returns `2.68` (the mathematically
/// nearest, and the same result a "×factor → round → ÷factor" pipeline must
/// yield). PCB coordinates come from integer database units scaled by a
/// simple factor, so a pure-decimal half-value like `2.675` cannot occur in
/// practice, and the two behaviours never diverge on real geometry. What
/// matters here is determinism and idempotence, which both provide.
///
/// Every float reaching a JSON payload goes through this ONE function. It
/// halves-to-even, then folds `-0.0` into `0.0`: JSON serialisers write the
/// sign bit literally (`"-0.0"`), so otherwise identical geometry would
/// produce different bytes. The JS consumer treats both as numerically
/// equal; no information is lost. Non-zero signs are preserved
/// (`-2.5 -> -2.0`), only zero is canonical.
///
/// Note: Python's `round()` itself keeps `-0.0`; this normalization is a fork
/// byte-stability decision, not Python parity. Keeping it inside the
/// primitive (instead of a separate adapter) means a new caller cannot forget
/// it: the adapter layer was skipped once and leaked `-0.0` into the
/// padnumbers payload. IR-layer bit fidelity (`cadence_double_from_words`,
/// `board_coord`) does not call this function and stays untouched.
pub fn round_half_even(f: f64, digits: i32) -> f64 {
    if !f.is_finite() {
        return f;
    }
    let factor = 10f64.powi(digits);
    let r = (f * factor).round_ties_even() / factor;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Build the `///PCBDATA///` JavaScript source.
///
/// Compresses the JSON with gzip (level 6, `mtime=0`) and base64-encodes it,
/// then emits the upstream fork's exact decompressor snippet: an async IIFE
/// that base64-decodes -> gunzips via `DecompressionStream('gzip')` -> parses
/// JSON into the global `pcbdata`. `pcbdataReady` stays a Promise so the
/// existing `window.onload` (`await window.pcbdataReady`) is unchanged.
/// A noop `catch` is attached immediately to suppress unhandled-rejection
/// warnings when the IIFE rejects before onload attaches its await handler;
/// the original rejected Promise is left intact so onload still alerts.
///
/// Takes the strong-typed `&PcbData` (already rounded by the caller via
/// `IbomDoc::round_floats`) and serializes it directly — no `Value` tree.
pub fn pcbdata_js(doc: &crate::ibom::PcbData) -> String {
    let json = serde_json::to_string(doc).expect("pcbdata serialization cannot fail");
    pcbdata_wrapper(&json)
}

/// Value-tree variant of [`pcbdata_js`] for the loose file-I/O path: rounds the
/// floats in place (matching [`pcbdata_js`]'s caller-side rounding) then
/// serializes. Used by `generate_from_value` where the input is a `Value`.
pub fn pcbdata_js_value(doc: &mut Value) -> String {
    round_floats(doc);
    let json = serde_json::to_string(doc).expect("pcbdata serialization cannot fail");
    pcbdata_wrapper(&json)
}

fn pcbdata_wrapper(json: &str) -> String {
    let gz = gzip_compress(json.as_bytes());
    let b64 = base64_encode(&gz);
    // The base64 alphabet is pure ASCII with no `</` sequence, so the payload
    // is script-safe by construction (no `escape_script_json` needed).
    format!(
        "var pcbdata = null;\n\
         var pcbdataGz = \"{b64}\";\n\
         var pcbdataReady = (async function () {{\n\
           var bin = Uint8Array.from(atob(pcbdataGz), function (c) {{ return c.charCodeAt(0); }});\n\
           var text = await new Response(new Blob([bin]).stream()\n\
             .pipeThrough(new DecompressionStream('gzip'))).text();\n\
           pcbdata = JSON.parse(text);\n\
         }})();\n\
         pcbdataReady.catch(function () {{}});"
    )
}

/// gzip-compress `data` at level 6 with the gzip header's modification time
/// forced to zero. `mtime=0` makes the output byte-deterministic for a given
/// input, so golden tests keep comparing whole-HTML bytes (only a `flate2`
/// version bump would change the stream, and that is covered by Cargo.lock).
pub(crate) fn gzip_compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::with_capacity(data.len() / 4), Compression::new(6));
    encoder.write_all(data).expect("gzip write cannot fail");
    encoder.finish().expect("gzip finish cannot fail")
}

/// RFC 4648 standard base64 (with `=` padding). Self-contained (~30 lines) to
/// avoid pulling a `base64` crate for one call site.
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut chunks = data.chunks_exact(3);
    for c in &mut chunks {
        let n = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(TABLE[(n >> 6) as usize & 63] as char);
        out.push(TABLE[n as usize & 63] as char);
    }
    match chunks.remainder() {
        [a] => {
            let n = (*a as u32) << 16;
            out.push(TABLE[(n >> 18) as usize & 63] as char);
            out.push(TABLE[(n >> 12) as usize & 63] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = ((*a as u32) << 16) | ((*b as u32) << 8);
            out.push(TABLE[(n >> 18) as usize & 63] as char);
            out.push(TABLE[(n >> 12) as usize & 63] as char);
            out.push(TABLE[(n >> 6) as usize & 63] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Recursively round all floats to 6 decimals via [`round_half_even`],
/// matching Python `round(x, 6)` numerically; the shared primitive also
/// canonicalizes `-0.0` to `0.0` for byte-identical output.
///
/// Unlike the old implementation this does **not** collapse whole floats to
/// integers (`90.0` stays `90.0`): Python's `round(90.0, 6)` returns a float
/// and `json.dumps(90.0)` emits `"90.0"`, so integer-collapsing was a
/// divergence from the authoritative renderer. The strong-typed
/// `IbomDoc::round_floats` shares the same numeric semantics.
pub fn round_floats(value: &mut Value) {
    match value {
        // Upstream `ibom.py::round_floats` only rounds `isinstance(o, float)`;
        // Python ints stay ints. `as_f64()` also succeeds for integers, so
        // using it here silently rewrote `justify:[0,0]` as `[0.0,0.0]` and
        // diverged byte-for-byte from the authoritative renderer.
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().expect("is_f64 guarantees a float");
            let r = round_half_even(f, 6);
            *value = serde_json::Number::from_f64(r)
                .map(Value::Number)
                .unwrap_or_else(|| Value::from(r));
        }
        Value::Number(_) => {}
        Value::Array(items) => {
            for item in items {
                round_floats(item);
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                round_floats(v);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_even_matches_python_round() {
        assert_eq!(round_half_even(2.5, 0), 2.0); // Python round(2.5) == 2
        assert_eq!(round_half_even(3.5, 0), 4.0); // Python round(3.5) == 4
        assert_eq!(round_half_even(-2.5, 0), -2.0); // Python round(-2.5) == -2
        assert_eq!(round_half_even(1.234567, 6), 1.234567);
        assert_eq!(round_half_even(1.2345675, 6), 1.234568);
    }

    #[test]
    fn round_half_even_is_idempotent_odd_and_bounded() {
        // Properties that make repeated serialization stages safe:
        //   r(r(x)) = r(x)          (idempotence — stages can re-round)
        //   r(-x)  = -r(x)          (odd symmetry, numeric — IEEE 754 -0 == +0)
        //   |r(x) - x| <= 0.5*10^-d (rounding bound)
        // Canonical zero is checked separately below. Numeric odd symmetry
        // survives it because `f64::eq` ignores the sign of zero; only the
        // bit-level symmetry at zero is intentionally given up.
        let mut lcg = crate::hash::test_support::Lcg(0x1234_5678_9ABC_DEF0);
        let mut rand = || lcg.next_unit();
        for digits in [0i32, 3, 6] {
            let factor = 10f64.powi(digits);
            for _ in 0..1000 {
                let x = (rand() - 0.5) * 2000.0;
                let r = round_half_even(x, digits);
                assert_eq!(
                    round_half_even(r, digits),
                    r,
                    "not idempotent x={x} d={digits}"
                );
                assert_eq!(round_half_even(-x, digits), -r, "not odd x={x} d={digits}");
                assert!(
                    (r - x).abs() <= 0.5 / factor + 1e-9,
                    "bound violated x={x} r={r} d={digits}"
                );
            }
        }
        // Non-finite values pass through untouched (documented contract).
        assert!(round_half_even(f64::INFINITY, 6).is_infinite());
        assert!(round_half_even(f64::NAN, 6).is_nan());
    }

    #[test]
    fn round_half_even_canonicalizes_zero_but_keeps_nonzero_sign() {
        // The single JSON rounding entry point must erase only the zero sign
        // bit; every non-zero sign (and non-finite sign) stays intact. There
        // is no adapter left to skip, so a new caller inherits this for free.
        assert_eq!(round_half_even(-0.0, 6).to_bits(), 0.0f64.to_bits());
        assert_eq!(round_half_even(-1e-7, 6).to_bits(), 0.0f64.to_bits());
        assert_eq!(round_half_even(0.0, 6).to_bits(), 0.0f64.to_bits());
        assert_eq!(round_half_even(-2.5, 0), -2.0);
        assert!(round_half_even(f64::NEG_INFINITY, 6).is_sign_negative());
        assert!(round_half_even(f64::NAN, 6).is_nan());
    }

    #[test]
    fn round_floats_normalizes_negative_zero_for_byte_stable_json() {
        // Both the Value path and the strong-typed path go through round_half_even;
        // verify the composition yields a positive zero so identical input
        // produces byte-identical JSON.
        let mut v = serde_json::json!({ "x": -0.0000001, "a": [-0.0, 90.0] });
        round_floats(&mut v);
        let x = v["x"].as_f64().unwrap();
        assert_eq!(x, 0.0);
        assert!(!x.is_sign_negative(), "-0 leaked into JSON value");
        let a0 = v["a"][0].as_f64().unwrap();
        assert_eq!(a0, 0.0);
        assert!(!a0.is_sign_negative());
        assert_eq!(v["a"][1].as_f64().unwrap(), 90.0);
    }

    #[test]
    fn round_floats_keeps_integers_as_integers_for_byte_parity() {
        // Upstream Python rounds only floats; `justify:[0,0]` must stay an
        // integer array. `as_f64()` alone cannot distinguish these.
        let mut v = serde_json::json!({ "justify": [0, 1], "f": 90.0 });
        round_floats(&mut v);
        assert_eq!(v["justify"][0].as_i64(), Some(0));
        assert_eq!(v["justify"][1].as_i64(), Some(1));
        assert_eq!(v["f"].as_f64(), Some(90.0));
    }

    #[test]
    fn escape_closes_script_safely() {
        assert_eq!(escape_script_json("a</b"), "a<\\/b");
        assert_eq!(escape_script_json("plain"), "plain");
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        // A longer vector (20 bytes, 2-byte remainder -> one '=' pad).
        assert_eq!(
            base64_encode(b"Man is distinguished"),
            "TWFuIGlzIGRpc3Rpbmd1aXNoZWQ="
        );
    }

    #[test]
    fn gzip_round_trip_recovers_input() {
        let data = b"var pcbdata = {\"pos\":[31.242,-14.732]};".repeat(100);
        let gz = gzip_compress(&data);
        assert!(gz.len() < data.len(), "repetitive data must compress");
        // Verify the gzip header mtime is zeroed (bytes 4..8 = little-endian
        // mtime; gzip magic is 0x1f 0x8b).
        assert_eq!(&gz[0..2], &[0x1f, 0x8b], "gzip magic");
        assert_eq!(&gz[4..8], &[0, 0, 0, 0], "mtime must be zeroed");

        // Round-trip via a real decoder (flate2's GzDecoder).
        let mut decoder = flate2::read::GzDecoder::new(&gz[..]);
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut decoder, &mut out).expect("gunzip");
        assert_eq!(out, data, "round-trip must be lossless");
    }

    #[test]
    fn pcbdata_wrapper_emits_decompressor() {
        let json = r#"{"footprints":[],"metadata":{"title":"T"}}"#;
        let js = pcbdata_wrapper(json);
        assert!(js.contains("var pcbdata = null;"), "wrapper shape");
        assert!(js.contains("var pcbdataGz = \""), "base64 payload");
        assert!(
            js.contains("DecompressionStream('gzip')"),
            "gzip decompressor"
        );
        assert!(js.contains("JSON.parse(text)"), "json parse");
        assert!(
            js.contains("pcbdataReady.catch(function () {});"),
            "noop rejection handler"
        );
        // The base64 payload must never contain `</` (script-safe).
        let b64_start = js.find("var pcbdataGz = \"").unwrap() + "var pcbdataGz = \"".len();
        let b64_end = js[b64_start..].find('"').unwrap() + b64_start;
        assert!(!js[b64_start..b64_end].contains("</"), "base64 has no </");
    }
}

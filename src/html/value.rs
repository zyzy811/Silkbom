//! Component value normalization — a Rust port of the Python `units.componentValue`
//! (which itself descends from KiBoM). This is the semantic heart of BOM grouping:
//! `0.1uF` and `100n` must land in the same group.
//!
//! Deliberate simplifications vs the Python original (better, not copied):
//!   - No `locale` decimal-separator handling: the upstream exportJson always
//!     emits ASCII `.` decimals, so we hardcode `.` (and strip thousands `,`).
//!   - `VALUE_REGEX` is replaced by a hand-written tokenizer — faster and
//!     clearer than a compiled regex, with identical semantics.

/// The `^([0-9.]+)(prefix)*(unit)*(\d*)$` structure, tokenized.
struct ValueParts {
    value: String,
    prefix: String,
    unit: String,
    post: String,
}

/// Split a component value string into (value, prefix, unit, post) tokens.
fn tokenize(s: &str) -> Option<ValueParts> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // Strip thousands separators; the dot is the decimal point.
    let s = s.replace(',', "");

    let bytes = s.as_bytes();
    let mut i = 0;
    let mut has_digit = false;

    // value: leading [0-9.]+
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        if bytes[i].is_ascii_digit() {
            has_digit = true;
        }
        i += 1;
    }
    if !has_digit {
        return None;
    }
    let value_end = i;

    // prefix + unit：ASCII 字母外还要收下 Ω/ω/μ/µ，否则它们会被当成
    // 非法尾巴使整个值退回原串（100Ω 无法与 100R 同组）。
    let alpha_start = i;
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if !ch.is_ascii_alphabetic() && !matches!(ch, 'Ω' | 'ω' | 'μ' | 'µ') {
            break;
        }
        i += ch.len_utf8();
    }
    let alpha = &s[alpha_start..i];

    // post: trailing [0-9]*
    let post_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i != bytes.len() {
        // Any trailing garbage invalidates the match (mirrors `$` anchor).
        return None;
    }

    let (prefix, unit) = classify_alpha(alpha);
    Some(ValueParts {
        value: s[..value_end].to_string(),
        prefix: prefix.to_string(),
        unit: unit.to_string(),
        post: s[post_start..].to_string(),
    })
}

/// Classify an alpha run into a (prefix, unit) pair, matching the Python
/// prefix/unit tables and the uppercase-M-is-mega rule.
fn classify_alpha(alpha: &str) -> (&'static str, &'static str) {
    // ASCII-lowercase only (Ω/µ/μ are handled as literal unit suffixes below);
    // avoids Unicode lowercasing changing byte length and breaking slices.
    let lower = alpha.to_ascii_lowercase();

    // Try unit suffixes (longest first).
    for (suffix, unit) in [
        ("farad", "F"),
        ("henry", "H"),
        ("ohms", "R"),
        ("ohm", "R"),
        ("f", "F"),
        ("h", "H"),
        ("r", "R"),
    ] {
        if lower.ends_with(suffix) {
            let prefix_part = &alpha[..alpha.len() - suffix.len()];
            let prefix = classify_prefix(prefix_part);
            return (prefix, unit);
        }
    }
    // Non-ASCII resistance symbols (Ω, ω)；μ/µ 只作前缀，由 classify_prefix 处理。
    if let Some(symbol) = alpha.chars().last().filter(|c| matches!(c, 'Ω' | 'ω')) {
        let prefix_part = &alpha[..alpha.len() - symbol.len_utf8()];
        return (classify_prefix(prefix_part), "R");
    }

    // No unit: entire run is a prefix.
    (classify_prefix(alpha), "")
}

/// Map a prefix string to its canonical form, honoring the case rules:
/// lowercase "m" is milli, uppercase "M" is mega ("1M" = megaohm), and the
/// μ/µ/u/micro, n/nano, p/pico, k/kilo, meg/mega, g/giga spellings.
fn classify_prefix(prefix: &str) -> &'static str {
    if prefix.is_empty() {
        return "";
    }
    // Uppercase "M" alone is mega (e.g. "1M", "4M7"); lowercase "m" is milli.
    if prefix == "M" {
        return "meg";
    }
    match prefix.to_lowercase().as_str() {
        "p" | "pico" => "p",
        "n" | "nano" => "n",
        "u" | "micro" | "μ" | "µ" => "u",
        "m" | "milli" => "m",
        "k" | "kilo" => "k",
        "meg" | "mega" => "meg",
        "g" | "giga" => "g",
        _ => "",
    }
}

fn prefix_value(prefix: &str) -> f64 {
    match prefix {
        "p" => 1e-12,
        "n" => 1e-9,
        "u" => 1e-6,
        "m" => 1e-3,
        "k" => 1e3,
        "meg" => 1e6,
        "g" => 1e9,
        _ => 1.0,
    }
}

/// Normalize a component value + reference into `(value_string, unit)` where
/// `value_string` is the 15-decimal-place normalized numeric value (matching
/// Python's `"{:.15f}"`) and `unit` is `Some("R"|"F"|"H")` or `None`.
///
/// On any parse failure, returns `(original_string, None)` — exactly the
/// Python `componentValue` fallback.
pub fn component_value(val: &str, reference: &str) -> (String, Option<String>) {
    let parts = match tokenize(val) {
        Some(p) => p,
        None => return (val.to_string(), None),
    };

    // Special case: unit in the middle (e.g. "0R05" -> 0.05Ω). The "R" is
    // classified as a unit, and the trailing "05" is the post value.
    let mut numeric = match parts.value.parse::<f64>() {
        Ok(v) => v,
        Err(_) => return (val.to_string(), None),
    };
    if !parts.post.is_empty() && !parts.value.contains('.') {
        // "0R05": value "0", post "05" -> 0.05
        if let Ok(post_val) = parts.post.parse::<f64>() {
            let scale = 10f64.powi(parts.post.len() as i32);
            numeric += post_val / scale;
        } else {
            return (val.to_string(), None);
        }
    }

    let normalized = format!("{:.15}", numeric * prefix_value(&parts.prefix));

    let mut unit = if parts.unit.is_empty() {
        None
    } else {
        Some(parts.unit.to_string())
    };

    // Infer unit from reference when missing (R/RV -> R, C -> F, L -> H).
    if unit.is_none() {
        unit = infer_unit_from_reference(reference).map(|u| u.to_string());
    }

    (normalized, unit)
}

fn infer_unit_from_reference(reference: &str) -> Option<&'static str> {
    let r = reference.to_lowercase();
    // REFERENCE_REGEX = ^(r|rv|c|l)(\d+)$
    let prefix = r
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>();
    match prefix.as_str() {
        "r" | "rv" => Some("R"),
        "c" => Some("F"),
        "l" => Some("H"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(v: &str, r: &str) -> (String, Option<String>) {
        component_value(v, r)
    }

    #[test]
    fn basic_units() {
        // 0.1uF and 100n both normalize to 1.0e-7 F.
        let (a, ua) = norm("0.1uF", "C1");
        let (b, ub) = norm("100n", "C2");
        assert_eq!(ua.as_deref(), Some("F"));
        assert_eq!(ub.as_deref(), Some("F"));
        assert_eq!(a, b, "0.1uF and 100n must be equal");
    }

    #[test]
    fn unit_in_middle() {
        let (v, u) = norm("0R05", "R1");
        assert_eq!(u.as_deref(), Some("R"));
        assert_eq!(v, format!("{:.15}", 0.05));
    }

    #[test]
    fn uppercase_m_is_mega() {
        let (v, u) = norm("1M", "R1"); // 1 megaohm
        assert_eq!(u.as_deref(), Some("R"));
        assert_eq!(v, format!("{:.15}", 1e6));
    }

    #[test]
    fn lowercase_m_is_milli() {
        let (v, u) = norm("3.3mOhm", "R1");
        assert_eq!(u.as_deref(), Some("R"));
        assert_eq!(v, format!("{:.15}", 3.3e-3));
    }

    #[test]
    fn infer_unit_from_ref() {
        let (v, u) = norm("100", "C1");
        assert_eq!(u.as_deref(), Some("F"));
        assert_eq!(v, format!("{:.15}", 100.0));
    }

    #[test]
    fn unparseable_falls_back() {
        let (v, u) = norm("weird-value", "C1");
        assert_eq!(v, "weird-value");
        assert_eq!(u, None);
    }

    #[test]
    fn non_ascii_symbols_normalize_like_ascii() {
        let (ohm, uo) = norm("100Ω", "R1");
        let (ascii, ua) = norm("100R", "R2");
        assert_eq!(uo.as_deref(), Some("R"));
        assert_eq!(ua.as_deref(), Some("R"));
        assert_eq!(ohm, ascii, "100Ω and 100R must land in the same group");

        let (omega, uw) = norm("100ω", "R3");
        assert_eq!(uw.as_deref(), Some("R"));
        assert_eq!(omega, ascii);

        let (mega, um) = norm("1MΩ", "R4");
        assert_eq!(um.as_deref(), Some("R"));
        assert_eq!(mega, format!("{:.15}", 1e6));

        let (mu, uc) = norm("1μF", "C1");
        let (micro_sign, ud) = norm("1µF", "C2");
        let (plain_u, ue) = norm("1uF", "C3");
        assert_eq!(uc.as_deref(), Some("F"));
        assert_eq!(ud.as_deref(), Some("F"));
        assert_eq!(ue.as_deref(), Some("F"));
        assert_eq!(mu, micro_sign);
        assert_eq!(mu, plain_u);
    }

    #[test]
    fn cross_sample_values_normalize_consistently() {
        // Values copied from independent sample libraries; Ω/µ spellings are
        // injected variants, so normalization must not depend on one golden board.
        // Sources: MainCtrlUnitUp_export_mil.json, AD-FMComms3_revA.json,
        // WilfordLethe-/juulsA-AD-FMComms3 authority JSONs.
        let cases = [
            ("10R", "10Ω", "R1"),
            ("1K", "1kΩ", "R2"),
            ("4.7K", "4.7kΩ", "R3"),
            ("75OHM", "75Ω", "R4"),
            ("39OHM", "39ω", "R5"),
            ("100uH", "100µH", "L1"),
            ("2.2uH", "2.2μH", "L2"),
            ("1uF", "1µF", "C1"),
            ("0.1uF", "0.1μF", "C2"),
        ];
        for (ascii, symbol, reference) in cases {
            assert_eq!(
                norm(ascii, reference),
                norm(symbol, reference),
                "{ascii} vs {symbol}"
            );
        }
    }
}

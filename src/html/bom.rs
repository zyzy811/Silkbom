//! BOM generation — the Rust port of Python `generate_bom` / `_build_part_groups`
//! / `skip_component` / `_make_row_sort_key` / `_natural_sort`.
//!
//! Output shape matches what `ibom.js` consumes on `pcbdata.bom`:
//!   { both: [[ [ref, index], ... ], ...], skipped: [i, ...],
//!     fields: { index: [field values in `fields` array order] },
//!     F: [...], B: [...] }
//!
//! Deliberate divergences (better, not copied):
//!   - `IndexMap` preserves grouping insertion order; Python relies on dict
//!     insertion order + a separate sort pass. We still apply the same sort.
//!   - Group keys are pre-formatted `String`s, not `tuple`s, to avoid repeated
//!     re-hashing of the same fields.
//!   - Natural sort uses a `(is_digit, int, lower)` key instead of regex split.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::ibom::Component;

use super::value::component_value;

/// The `bom` object injected into `pcbdata`.
///
/// `fields` is the same array injected into `config.fields`; the BOM row slots
/// follow it exactly so frontend `config.fields.indexOf(name)` always resolves
/// to the right column. Empty/unknown names still occupy a slot (blank value),
/// keeping every row the same width as `config.fields`.
pub fn generate_bom(components: &[Component], fields: &[String]) -> Value {
    if components.is_empty() {
        return Value::Null;
    }

    // Grouping stays on the stable Value/Footprint pair (upstream's
    // `group_fields` is not exposed by HtmlConfig); only the *displayed* column
    // order follows `fields`. This keeps group keys identical across configs.
    let group_fields = ["Value", "Footprint"];

    let mut skipped: Vec<u64> = Vec::new();
    let mut part_groups: Vec<(String, Vec<(String, u64)>)> = Vec::new();
    let mut group_index: HashMap<String, usize> = HashMap::new();
    let mut index_to_fields: HashMap<u64, Vec<Value>> = HashMap::new();

    for (i, comp) in components.iter().enumerate() {
        let idx = i as u64;
        let refdes = comp.refdes.clone();

        if skip_component(comp) {
            skipped.push(idx);
            continue;
        }

        let mut values: Vec<Value> = Vec::new();
        let mut group_key = String::new();

        for field in fields {
            match field.as_str() {
                "Value" => {
                    let val = &comp.val;
                    values.push(Value::String(val.clone()));
                    if group_fields.contains(&"Value") {
                        let (nv, unit) = component_value(val, &refdes);
                        group_key.push_str(&nv);
                        group_key.push('\u{1f}');
                        group_key.push_str(unit.as_deref().unwrap_or(""));
                        group_key.push('\u{1f}');
                    }
                }
                "Footprint" => {
                    let fp_name = &comp.footprint;
                    values.push(Value::String(fp_name.clone()));
                    if group_fields.contains(&"Footprint") {
                        group_key.push_str(fp_name);
                        group_key.push('\u{1f}');
                        // P0: component attributes are not projected into the
                        // strong type, so the attr segment is always empty
                        // (mirrors the old `comp.get("attr").unwrap_or("")`).
                        group_key.push('\u{1f}');
                    }
                }
                other => {
                    // P0: extra_fields not yet wired (only Value/Footprint have data).
                    let _ = other;
                    values.push(Value::String(String::new()));
                }
            }
        }

        index_to_fields.insert(idx, values);

        let gi = match group_index.get(&group_key) {
            Some(&g) => g,
            None => {
                let g = part_groups.len();
                part_groups.push((group_key.clone(), Vec::new()));
                group_index.insert(group_key.clone(), g);
                g
            }
        };
        part_groups[gi].1.push((refdes, idx));
    }

    // Natural-sort each group's refs, then sort groups by prefix order.
    for (_, refs) in part_groups.iter_mut() {
        refs.sort_by(|a, b| natural_cmp(&a.0, &b.0).then(a.1.cmp(&b.1)));
    }
    part_groups.sort_by_key(|a| group_sort_key(&a.1));

    let both: Vec<Value> = part_groups
        .iter()
        .map(|(_, refs)| rows_to_value(refs))
        .collect();

    // F / B layers (from component.layer).
    let mut f = Vec::new();
    let mut b = Vec::new();
    for (_, refs) in &part_groups {
        let layer_rows: Vec<(String, u64)> = refs
            .iter()
            .filter(|(_, i)| components[*i as usize].layer == "F")
            .cloned()
            .collect();
        if !layer_rows.is_empty() {
            f.push(rows_to_value(&layer_rows));
        }
        let layer_rows: Vec<(String, u64)> = refs
            .iter()
            .filter(|(_, i)| components[*i as usize].layer == "B")
            .cloned()
            .collect();
        if !layer_rows.is_empty() {
            b.push(rows_to_value(&layer_rows));
        }
    }

    // Upstream `ibom.py:172-178` normalizes the Value column of every grouped
    // component to the first member's value. Group keys use the normalized
    // numeric form, so `0.1uF` and `100n` share a row but would otherwise
    // display two different values in the fields table.
    // Resolve by field name, not by slot: the display order may put Footprint
    // first when `fields` is reordered. Missing Value column => no normalisation.
    let value_column = fields.iter().position(|f| f == "Value");
    for (_, refs) in &part_groups {
        let Some((_, first_idx)) = refs.first() else {
            continue;
        };
        let canonical = value_column.and_then(|col| {
            index_to_fields
                .get(first_idx)
                .and_then(|v| v.get(col))
                .cloned()
        });
        if let (Some(col), Some(canonical)) = (value_column, canonical) {
            for (_, idx) in refs.iter().skip(1) {
                if let Some(vals) = index_to_fields.get_mut(idx) {
                    if let Some(slot) = vals.get_mut(col) {
                        *slot = canonical.clone();
                    }
                }
            }
        }
    }

    let mut fields_map = Map::new();
    for (idx, vals) in index_to_fields {
        fields_map.insert(idx.to_string(), Value::Array(vals));
    }

    let mut obj = Map::new();
    obj.insert("both".to_string(), Value::Array(both));
    obj.insert(
        "skipped".to_string(),
        Value::Array(skipped.into_iter().map(Value::from).collect()),
    );
    obj.insert("fields".to_string(), Value::Object(fields_map));
    obj.insert("F".to_string(), Value::Array(f));
    obj.insert("B".to_string(), Value::Array(b));
    Value::Object(obj)
}

fn rows_to_value(rows: &[(String, u64)]) -> Value {
    Value::Array(
        rows.iter()
            .map(|(r, i)| Value::Array(vec![Value::String(r.clone()), Value::from(*i)]))
            .collect(),
    )
}

/// Skip rules (Python `skip_component`), P0 subset: empty value / "~" only.
/// The full blacklist/virtual/DNP/variant rules arrive with config (P1).
fn skip_component(comp: &Component) -> bool {
    comp.val.is_empty() || comp.val == "~"
}

/// Natural-order comparison: split into digit/non-digit runs, digits compare
/// numerically (R2 < R10), non-digits case-insensitively.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.bytes().peekable();
    let mut bi = b.bytes().peekable();
    loop {
        match (
            ai.peek().map(|&c| c.is_ascii_digit()),
            bi.peek().map(|&c| c.is_ascii_digit()),
        ) {
            (Some(true), Some(true)) => {
                let na = take_digits(&mut ai);
                let nb = take_digits(&mut bi);
                match na.cmp(&nb) {
                    std::cmp::Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(false), Some(false)) => {
                let ca = ai.next().unwrap().to_ascii_lowercase();
                let cb = bi.next().unwrap().to_ascii_lowercase();
                match ca.cmp(&cb) {
                    std::cmp::Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(true), Some(false)) => return std::cmp::Ordering::Less,
            (Some(false), Some(true)) => return std::cmp::Ordering::Greater,
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
        }
    }
}

/// Consume a run of ASCII digits and return its numeric value (strips leading
/// zeros so "02" == "2"; R2 < R10 numerically).
fn take_digits(it: &mut std::iter::Peekable<std::str::Bytes>) -> u64 {
    let mut v: u64 = 0;
    while let Some(&c) = it.peek() {
        if c.is_ascii_digit() {
            v = v.saturating_mul(10).saturating_add((c - b'0') as u64);
            it.next();
        } else {
            break;
        }
    }
    v
}

/// Group sort key: ref-prefix order (C,R,L,D,U,... then '~'), then fewer
/// components first (larger group = more refs), then natural sort of first ref.
/// P0 uses a simplified prefix order matching common BOM convention.
fn group_sort_key(refs: &[(String, u64)]) -> (usize, isize, String) {
    let first = &refs[0].0;
    let prefix = first
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase();
    let order = prefix_order(&prefix);
    (order, -(refs.len() as isize), first.to_ascii_lowercase())
}

fn prefix_order(prefix: &str) -> usize {
    const ORDER: &[&str] = &["C", "R", "L", "D", "U", "J", "Q", "X", "Y", "T", "TP"];
    ORDER
        .iter()
        .position(|&p| p == prefix)
        .unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_numeric() {
        assert_eq!(natural_cmp("R1", "R2"), std::cmp::Ordering::Less);
        assert_eq!(natural_cmp("R10", "R2"), std::cmp::Ordering::Greater);
        assert_eq!(natural_cmp("C1", "C1"), std::cmp::Ordering::Equal);
    }

    fn component(refdes: &str, val: &str, fp: &str) -> Component {
        Component {
            extra_fields: None,
            footprint: fp.to_string(),
            layer: "F".to_string(),
            refdes: refdes.to_string(),
            val: val.to_string(),
        }
    }

    /// BOM row slots must follow the exact `fields` array passed by HtmlConfig,
    /// so frontend `config.fields.indexOf(name)` always resolves to that slot.
    #[test]
    fn fields_follow_config_order() {
        let comps = [component("U1", "OPA388", "SSOP-8")];
        let default = vec!["Value".to_string(), "Footprint".to_string()];
        let bom = generate_bom(&comps, &default);
        let row = bom.pointer("/fields/0").unwrap().as_array().unwrap();
        assert_eq!(row[0], Value::String("OPA388".to_string()));
        assert_eq!(row[1], Value::String("SSOP-8".to_string()));

        let reversed = vec!["Footprint".to_string(), "Value".to_string()];
        let bom = generate_bom(&comps, &reversed);
        let row = bom.pointer("/fields/0").unwrap().as_array().unwrap();
        assert_eq!(row[0], Value::String("SSOP-8".to_string()));
        assert_eq!(row[1], Value::String("OPA388".to_string()));
    }
}

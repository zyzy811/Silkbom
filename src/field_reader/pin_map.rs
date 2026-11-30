//! x12 schematic-pin / symbol-pad evidence.
//!
//! The C++ parser labels x12 `unknown`, but its three pointer fields are
//! stable across V172/V174 samples: ptr1 -> x10 root or x12 next link,
//! ptr2 -> x11 "Schematic Pin" (string at +8), ptr3 -> x32 "Symbol Pad"
//! (x0D pad-number chain via x32.ptr5). Record the chain in BoardIR as
//! evidence only. The placed footprint pads already carry the board-level
//! netlist, so the IBOM projection must never read this layer.

use super::FieldReader;
use crate::byte_reader::u32_at;
use crate::ir::{PinLink, PinMapEvidence, PinMapSummary};

impl<'a> FieldReader<'a> {
    /// Build optional BoardIR schematic-pin evidence. Returns `None` when the
    /// board has no x12 objects so ordinary boards keep their old IR shape.
    pub(super) fn build_pin_map(&self) -> Option<PinMapEvidence> {
        let x12_count = self.table.counts.get(&0x12).copied().unwrap_or(0);
        if x12_count == 0 {
            return None;
        }

        let mut keys: Vec<u32> = self
            .table
            .objects
            .iter()
            .filter_map(|(&k, &(t, _))| (t == 0x12).then_some(k))
            .collect();
        keys.sort_unstable();

        let links: Vec<PinLink> = keys
            .into_iter()
            .map(|key| self.parse_pin_link(key))
            .collect();
        let summary = pin_map_summary(&links, x12_count);
        Some(PinMapEvidence { summary, links })
    }

    fn parse_pin_link(&self, key: u32) -> PinLink {
        let o = self.off(key).unwrap_or(0);
        let parent_key = u32_at(&self.buf, o + self.offs.t12_ptr1);
        let pin_key = u32_at(&self.buf, o + self.offs.t12_ptr2);
        let pad_key = u32_at(&self.buf, o + self.offs.t12_ptr3);
        let pin_type = self.ty(pin_key);
        let pad_type = self.ty(pad_key);

        let pin_name = self.pin_name_from_x11(pin_key, pin_type);
        let pad_number = self.pad_number_from_x32(pad_key, pad_type);

        // V172 x12 has 28 bytes (no un2); V174 has 32.
        let un2 = (self.table.profile.fixed_size(0x12) == Some(32))
            .then(|| u32_at(&self.buf, o + self.offs.t12_un2));

        PinLink {
            key,
            offset: o,
            parent_key,
            parent_type: self.ty(parent_key),
            pin_key,
            pin_type,
            pin_name,
            pad_key,
            pad_type,
            pad_number,
            un0: u32_at(&self.buf, o + self.offs.t12_un0),
            un1: u32_at(&self.buf, o + self.offs.t12_un1),
            un2,
        }
    }

    /// x11 ptr1 is a string-table key ("Schematic Pin"). Kept separate so the
    /// type guard, missing-object and empty-text branches can be reasoned about
    /// on their own; returns `None` for all three, exactly as before.
    fn pin_name_from_x11(&self, pin_key: u32, pin_type: Option<u8>) -> Option<String> {
        if pin_type != Some(0x11) {
            return None;
        }
        non_empty_owned(
            self.off(pin_key)
                .and_then(|po| self.string(u32_at(&self.buf, po + self.offs.t11_strptr))),
        )
    }

    /// x32.ptr5 -> x0D; x0D.str_ptr -> pad number string. The intermediate
    /// x0D type guard is explicit rather than folded into `and_then`, so a
    /// wrong-type `pad_def` cannot be mistaken for a missing object.
    fn pad_number_from_x32(&self, pad_key: u32, pad_type: Option<u8>) -> Option<String> {
        if pad_type != Some(0x32) {
            return None;
        }
        let pad_def = self
            .off(pad_key)
            .map(|po| u32_at(&self.buf, po + self.offs.t32_ptr5))?;
        if self.ty(pad_def) != Some(0x0D) {
            return None;
        }
        non_empty_owned(
            self.off(pad_def)
                .and_then(|do_| self.string(u32_at(&self.buf, do_ + self.offs.x0d_strptr))),
        )
    }
}

/// Evidence strings count only when present and non-empty. Pure so the empty
/// vs missing policy is testable without a synthetic BRD; both callers apply
/// the same rule.
fn non_empty_owned(s: Option<&str>) -> Option<String> {
    s.filter(|v| !v.is_empty()).map(str::to_owned)
}

/// Pure fold of parsed x12 links. Counting from `links` keeps the summary
/// consistent with the payload even when a malformed link has no type.
fn pin_map_summary(links: &[PinLink], x12_count: usize) -> PinMapSummary {
    let mut summary = PinMapSummary {
        x12_count,
        ..Default::default()
    };
    for link in links {
        *summary
            .parent_type_counts
            .entry(type_key(link.parent_type))
            .or_default() += 1;
        *summary
            .ptr2_type_counts
            .entry(type_key(link.pin_type))
            .or_default() += 1;
        *summary
            .ptr3_type_counts
            .entry(type_key(link.pad_type))
            .or_default() += 1;
        if link.pin_name.is_some() {
            summary.x11_named_count += 1;
        }
        if link.pad_number.is_some() {
            summary.x0d_pad_number_count += 1;
        }
        if link.un0 != 0 {
            summary.un0_nonzero_count += 1;
        }
        if link.un1 != 0 {
            summary.un1_nonzero_count += 1;
        }
    }
    summary
}

fn type_key(t: Option<u8>) -> String {
    t.map(|v| format!("0x{v:02X}"))
        .unwrap_or_else(|| "null".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{non_empty_owned, pin_map_summary, type_key};
    use crate::ir::PinLink;

    #[test]
    fn non_empty_owned_drops_missing_and_blank_evidence() {
        assert_eq!(non_empty_owned(None), None);
        assert_eq!(non_empty_owned(Some("")), None);
        assert_eq!(non_empty_owned(Some("A1")), Some("A1".to_owned()));
    }

    #[test]
    fn type_key_uses_uppercase_hex_and_null() {
        assert_eq!(type_key(None), "null");
        assert_eq!(type_key(Some(0x0D)), "0x0D");
    }

    #[test]
    fn pin_summary_counts_types_and_resolved_fields() {
        let links = vec![
            PinLink {
                parent_type: Some(0x10),
                pin_type: Some(0x11),
                pin_name: Some("A".to_owned()),
                pad_type: Some(0x32),
                pad_number: Some("1".to_owned()),
                un0: 1,
                ..Default::default()
            },
            PinLink {
                pin_name: None,
                pad_number: None,
                ..Default::default()
            },
        ];
        let summary = pin_map_summary(&links, 7);
        assert_eq!(summary.x12_count, 7);
        assert_eq!(summary.x11_named_count, 1);
        assert_eq!(summary.x0d_pad_number_count, 1);
        assert_eq!(summary.un0_nonzero_count, 1);
        assert_eq!(summary.un1_nonzero_count, 0);
        assert_eq!(summary.parent_type_counts.get("0x10"), Some(&1));
        assert_eq!(summary.parent_type_counts.get("null"), Some(&1));
        assert_eq!(summary.ptr2_type_counts.get("0x11"), Some(&1));
        assert_eq!(summary.ptr3_type_counts.get("null"), Some(&1));
    }
}

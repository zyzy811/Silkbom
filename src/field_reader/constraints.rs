//! x1D/x2C constraint evidence.
//!
//! This module records what the BRD carries — via/stackup names from x1D and
//! named constraint/group containers from x2C — into `BoardIR.constraints`.
//! It is deliberately not a DRC model: the IBOM projection never reads these
//! fields and never fabricates `constraint_set`.

use super::{decode_nul_text, FieldReader};
use crate::brd_version::x1d_span_bytes;
use crate::ir::{
    ConstraintBlock, ConstraintEvidence, ConstraintGroup, ConstraintRef, ConstraintStringRef,
    ConstraintSummary, ConstraintTable,
};
use ahash::{AHashMap, AHashSet};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_ASCII_RUNS: usize = 12;
const MAX_ASCII_LEN: usize = 64;

impl<'a> FieldReader<'a> {
    /// Build the optional BoardIR evidence layer. Returns `None` on boards
    /// with no x1D/x2C objects, so ordinary boards keep their old IR shape.
    pub(super) fn build_constraints(&self) -> Option<ConstraintEvidence> {
        let x1d_count = self.table.counts.get(&0x1D).copied().unwrap_or(0);
        let x2c_count = self.table.counts.get(&0x2C).copied().unwrap_or(0);
        if x1d_count + x2c_count == 0 {
            return None;
        }

        let sorted_keys: Vec<u32> = {
            let mut v: Vec<u32> = self.table.objects.keys().copied().collect();
            v.sort_unstable();
            v
        };
        let x1d_keys: Vec<u32> = sorted_keys
            .iter()
            .copied()
            .filter(|&k| self.ty(k) == Some(0x1D))
            .collect();
        let x2c_keys: Vec<u32> = sorted_keys
            .iter()
            .copied()
            .filter(|&k| self.ty(k) == Some(0x2C))
            .collect();

        // reverse_refs probes every aligned word in the BRD; a hash set keeps
        // that inner loop O(1) instead of O(log targets) per word.
        let targets: AHashSet<u32> = x1d_keys.iter().chain(x2c_keys.iter()).copied().collect();
        let reverse = self.reverse_refs(&targets);

        let x1d: Vec<ConstraintTable> = x1d_keys
            .iter()
            .copied()
            .filter_map(|k| self.parse_constraint_table(k))
            .collect();
        let x2c: Vec<ConstraintGroup> = x2c_keys
            .iter()
            .copied()
            .map(|k| self.parse_constraint_group(k, &reverse))
            .collect();
        let ptr1_type_counts = ptr1_type_histogram(&x2c);
        let summary = constraint_summary(&x1d, &x2c, x1d_count, x2c_count, ptr1_type_counts);

        Some(ConstraintEvidence { summary, x1d, x2c })
    }

    fn parse_constraint_table(&self, key: u32) -> Option<ConstraintTable> {
        let o = self.off(key)?;
        let size_a = read_u16(&self.buf, o + 20)? as usize;
        let size_b = read_u16(&self.buf, o + 22)? as usize;
        let fixed = self.table.profile.fixed_size(0x1D).unwrap_or(24);
        // Shared with scanner.rs::object_advance so the scan stride and the
        // evidence span cannot drift apart.
        let span_bytes = x1d_span_bytes(fixed, size_a, size_b);
        let next_key = read_u32(&self.buf, o + 8).unwrap_or(0);
        let blocks_56 = self.constraint_blocks(o + fixed, size_b, 56);
        let blocks_256 = self.constraint_blocks(o + fixed + size_b * 56, size_a, 256);
        Some(ConstraintTable {
            key,
            offset: o,
            size_a,
            size_b,
            span_bytes,
            next_key,
            next_type: self.ty(next_key),
            un_words: vec![
                read_u32(&self.buf, o + 12).unwrap_or(0),
                read_u32(&self.buf, o + 16).unwrap_or(0),
            ],
            blocks_56,
            blocks_256,
        })
    }

    fn constraint_blocks(&self, base: usize, count: usize, stride: usize) -> Vec<ConstraintBlock> {
        let mut out = Vec::with_capacity(count.min(1024));
        for index in 0..count {
            let Some(offset) = base.checked_add(index.saturating_mul(stride)) else {
                break;
            };
            let Some(end) = offset.checked_add(stride) else {
                break;
            };
            if end > self.buf.len() {
                break;
            }
            let slice = &self.buf[offset..end];
            let (object_refs, string_refs) =
                constraint_block_refs(slice, &self.table.objects, &self.table.strings);
            out.push(ConstraintBlock {
                index,
                offset,
                ascii: ascii_runs(slice),
                object_refs,
                string_refs,
            });
        }
        out
    }

    fn parse_constraint_group(
        &self,
        key: u32,
        reverse: &BTreeMap<u32, Vec<(u32, u8, usize)>>,
    ) -> ConstraintGroup {
        let o = self.off(key).unwrap_or(0);
        let next_key = read_u32(&self.buf, o + 8).unwrap_or(0);
        let ptr1_key = read_u32(&self.buf, o + self.offs.t2c_ptr1).unwrap_or(0);
        let ptr2_key = read_u32(&self.buf, o + self.offs.t2c_ptr1 + 4).unwrap_or(0);
        let ptr3_key = read_u32(&self.buf, o + self.offs.t2c_ptr1 + 8).unwrap_or(0);
        let name_key = read_u32(&self.buf, o + 24).unwrap_or(0);
        let name = self
            .string(name_key)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let (x28_owners, x26_owners, referrer_type_counts) = reverse
            .get(&key)
            .map(|refs| classify_constraint_referrers(refs))
            .unwrap_or_default();

        ConstraintGroup {
            key,
            offset: o,
            name,
            next_key,
            next_type: self.ty(next_key),
            un2: read_u32(&self.buf, o + 12).unwrap_or(0),
            un3: read_u32(&self.buf, o + 16).unwrap_or(0),
            un4: read_u32(&self.buf, o + 20).unwrap_or(0),
            ptr1_key,
            ptr1_type: self.ty(ptr1_key),
            ptr2_key,
            ptr2_type: self.ty(ptr2_key),
            ptr2_value: self.x03_text(ptr2_key),
            ptr3_key,
            ptr3_type: self.ty(ptr3_key),
            bitmask: read_u32(&self.buf, o + self.offs.t2c_ptr1 + 12).unwrap_or(0),
            members: self.constraint_members(ptr1_key),
            x28_owners: x28_owners.into_iter().collect(),
            x26_owners: x26_owners.into_iter().collect(),
            referrer_type_counts,
        }
    }

    fn constraint_members(&self, key: u32) -> Vec<ConstraintRef> {
        let Some(t) = self.ty(key) else {
            return Vec::new();
        };
        let o = match self.off(key) {
            Some(v) => v,
            None => return Vec::new(),
        };
        let (count, ptrs_at) = match t {
            0x37 => (
                read_u32(&self.buf, o + self.offs.t37_count).unwrap_or(0) as usize,
                o + self.offs.t37_ptrs,
            ),
            0x3C => (
                read_u32(&self.buf, o + self.table.profile.x3c_size_off).unwrap_or(0) as usize,
                o + self.table.profile.fixed_size(0x3C).unwrap_or(12),
            ),
            _ => return Vec::new(),
        };
        let mut out = Vec::with_capacity(count.min(100));
        for i in 0..count.min(100) {
            let Some(member) = read_u32(&self.buf, ptrs_at + i * 4) else {
                break;
            };
            if let Some(kind) = self.ty(member) {
                out.push(ConstraintRef {
                    key: member,
                    kind,
                    word_offset: i * 4,
                });
            }
        }
        out
    }

    /// Resolve an x03 string/constant pointer into readable text, mirroring
    /// the forensic probe (`t == 0x6A` stores a string-table key at +28).
    fn x03_text(&self, key: u32) -> Option<String> {
        if self.ty(key) != Some(0x03) {
            return None;
        }
        let o = self.off(key)?;
        let subtype = read_u8(&self.buf, o + self.offs.t03_subtype)?;
        if subtype == 0x6A {
            let id = read_u32(&self.buf, o + 28)?;
            return self.string(id).filter(|s| !s.is_empty()).map(str::to_owned);
        }
        let size = read_u16(&self.buf, o + self.offs.t03_size)? as usize;
        if size == 0 || size > 4096 {
            return None;
        }
        let start = o + self.offs.t03_substruct;
        let end = start.checked_add(size)?;
        if end > self.buf.len() {
            return None;
        }
        let text = decode_nul_text(&self.buf[start..end]);
        (!text.is_empty()).then_some(text)
    }

    /// One aligned-word scan over the object area, mapping each x1D/x2C key
    /// to the objects whose bodies reference it. Owner identity comes from the
    /// nearest preceding registered object start.
    fn reverse_refs(&self, targets: &AHashSet<u32>) -> BTreeMap<u32, Vec<(u32, u8, usize)>> {
        let mut starts: Vec<(usize, u32, u8)> = self
            .table
            .objects
            .iter()
            .map(|(&k, &(t, o))| (o, k, t))
            .collect();
        starts.sort_unstable_by_key(|v| v.0);
        let end = (self.table.header.x27_end_offset as usize).min(self.buf.len());
        let mut out: BTreeMap<u32, Vec<(u32, u8, usize)>> = BTreeMap::new();
        for p in (0..end.saturating_sub(3)).step_by(4) {
            let Some(w) = read_u32(&self.buf, p) else {
                break;
            };
            if !targets.contains(&w) {
                continue;
            }
            let Some(owner) = owner_at_offset(&starts, p) else {
                continue;
            };
            out.entry(w)
                .or_default()
                .push((owner.1, owner.2, p - owner.0));
        }
        out
    }
}

/// Owner of an aligned word offset: the nearest registered object whose start
/// is at or before `p`. `starts` must be sorted by byte offset. `Ok` from the
/// binary search is an exact object start; `Err(0)` means `p` precedes every
/// object (no owner) and is skipped. The returned delta `p - owner.0` is the
/// field offset used in evidence diagnostics.
fn owner_at_offset(starts: &[(usize, u32, u8)], p: usize) -> Option<(usize, u32, u8)> {
    match starts.binary_search_by_key(&p, |v| v.0) {
        Ok(i) => Some(starts[i]),
        Err(0) => None,
        Err(i) => Some(starts[i - 1]),
    }
}

/// Pure summary of parsed evidence. Counts come from the parsed vectors so
/// they cannot disagree with the payload; raw object counts stay separate
/// because some objects are recognised but not parsed on malformed boards.
fn constraint_summary(
    x1d: &[ConstraintTable],
    x2c: &[ConstraintGroup],
    x1d_count: usize,
    x2c_count: usize,
    ptr1_type_counts: BTreeMap<String, usize>,
) -> ConstraintSummary {
    ConstraintSummary {
        x1d_count,
        x2c_count,
        x2c_named_count: x2c.iter().filter(|g| g.name.is_some()).count(),
        x2c_with_member_count: x2c.iter().filter(|g| !g.members.is_empty()).count(),
        x2c_with_x28_owner_count: x2c.iter().filter(|g| !g.x28_owners.is_empty()).count(),
        x2c_with_x26_owner_count: x2c.iter().filter(|g| !g.x26_owners.is_empty()).count(),
        x1d_block_56_count: x1d.iter().map(|t| t.blocks_56.len()).sum(),
        x1d_block_256_count: x1d.iter().map(|t| t.blocks_256.len()).sum(),
        ptr1_type_counts,
    }
}

/// Count parsed groups by `ptr1_type`, folding `None` into the `"null"` key.
/// Pure so the histogram can be tested without BRD bytes; keeping it separate
/// from `build_constraints` removes the side effect from the group-collection
/// `map` and guarantees the summary histogram cannot disagree with `x2c`.
fn ptr1_type_histogram(groups: &[ConstraintGroup]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for g in groups {
        *counts.entry(type_key(g.ptr1_type)).or_default() += 1;
    }
    counts
}

/// One aligned-word scan of a constraint block: split resolved object refs
/// from string-table refs. A word may match both tables; the two lists stay
/// independent exactly as before. Pure over `(slice, objects, strings)` so the
/// word-offset/zero-skip contract can be tested without a synthetic BRD.
fn constraint_block_refs(
    slice: &[u8],
    objects: &AHashMap<u32, (u8, usize)>,
    strings: &HashMap<u32, String>,
) -> (Vec<ConstraintRef>, Vec<ConstraintStringRef>) {
    let mut object_refs = Vec::new();
    let mut string_refs = Vec::new();
    let (words, _) = slice.as_chunks::<4>();
    for (wi, word) in words.iter().enumerate() {
        let w = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        if w == 0 {
            continue;
        }
        if let Some(&(t, _)) = objects.get(&w) {
            object_refs.push(ConstraintRef {
                key: w,
                kind: t,
                word_offset: wi * 4,
            });
        }
        if let Some(s) = strings.get(&w) {
            string_refs.push(ConstraintStringRef {
                word_offset: wi * 4,
                value: s.clone(),
            });
        }
    }
    (object_refs, string_refs)
}

/// Fold reverse references into sorted owner keys plus the raw type histogram.
/// Owner identities are deduplicated exactly as before; the histogram still
/// counts every reference.
fn classify_constraint_referrers(
    refs: &[(u32, u8, usize)],
) -> (Vec<u32>, Vec<u32>, BTreeMap<String, usize>) {
    let mut x28 = BTreeSet::new();
    let mut x26 = BTreeSet::new();
    let mut types = BTreeMap::new();
    for &(owner_key, owner_type, _) in refs {
        *types.entry(format!("0x{owner_type:02X}")).or_default() += 1;
        match owner_type {
            0x28 => {
                x28.insert(owner_key);
            }
            0x26 => {
                x26.insert(owner_key);
            }
            _ => {}
        }
    }
    (x28.into_iter().collect(), x26.into_iter().collect(), types)
}

fn type_key(t: Option<u8>) -> String {
    t.map(|v| format!("0x{v:02X}"))
        .unwrap_or_else(|| "null".to_owned())
}

fn read_u8(b: &[u8], o: usize) -> Option<u8> {
    b.get(o).copied()
}

fn read_u16(b: &[u8], o: usize) -> Option<u16> {
    let s = b.get(o..o.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn ascii_runs(slice: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for &b in slice {
        let printable = (0x20..=0x7E).contains(&b) || matches!(b, b'\n' | b'\r' | b'\t');
        if printable {
            cur.push(b);
            continue;
        }
        push_run(&mut out, &mut cur);
    }
    push_run(&mut out, &mut cur);
    out
}

fn push_run(out: &mut Vec<String>, cur: &mut Vec<u8>) {
    if cur.len() >= 3 && out.len() < MAX_ASCII_RUNS {
        let take = cur.len().min(MAX_ASCII_LEN);
        out.push(String::from_utf8_lossy(&cur[..take]).into_owned());
    }
    cur.clear();
}

#[cfg(test)]
mod tests {
    use super::{
        ascii_runs, classify_constraint_referrers, constraint_block_refs, constraint_summary,
        owner_at_offset, ptr1_type_histogram, read_u16, read_u32, read_u8, type_key, MAX_ASCII_LEN,
        MAX_ASCII_RUNS,
    };
    use crate::ir::{ConstraintBlock, ConstraintGroup, ConstraintRef, ConstraintTable};
    use ahash::AHashMap;
    use std::collections::{BTreeMap, HashMap};

    #[test]
    fn safe_field_reads_keep_real_zero_and_only_default_on_out_of_range() {
        // Evidence fields read with `unwrap_or(0)` are legitimately zero in a
        // valid BRD (x2c un3/bitmask/ptr3 are often unused). The readers must
        // return that real zero as Some(0), and only return None when the
        // offset is actually past the buffer — that is what makes the
        // `unwrap_or(0)` default a recorded value, not a swallowed error.
        let b = [0u8, 1, 2, 3, 4];
        assert_eq!(read_u8(&b, 0), Some(0)); // real zero, in range
        assert_eq!(read_u8(&b, 5), None); // past end
        assert_eq!(read_u16(&b, 1), Some(u16::from_le_bytes([1, 2])));
        assert_eq!(read_u16(&b, 4), None); // only 1 byte left
        assert_eq!(read_u16(&b, usize::MAX), None); // checked_add overflow
        assert_eq!(read_u32(&b, 1), Some(u32::from_le_bytes([1, 2, 3, 4])));
        assert_eq!(read_u32(&b, 2), None); // only 3 bytes left
        assert_eq!(read_u32(&b, usize::MAX), None);
    }

    #[test]
    fn owner_at_offset_picks_nearest_start_or_none_before_first() {
        // Starts sorted by byte offset. Evidence owner is the object whose
        // body encloses the referenced word; exact starts and interior words
        // both resolve to their own object, words before the first object
        // have no owner and are skipped.
        let starts = [(0usize, 11u32, 0x28u8), (16, 22, 0x2C), (40, 33, 0x1D)];
        assert_eq!(owner_at_offset(&starts, 0), Some((0, 11, 0x28)));
        assert_eq!(owner_at_offset(&starts, 8), Some((0, 11, 0x28)));
        assert_eq!(owner_at_offset(&starts, 16), Some((16, 22, 0x2C)));
        assert_eq!(owner_at_offset(&starts, 39), Some((16, 22, 0x2C)));
        assert_eq!(owner_at_offset(&starts, 40), Some((40, 33, 0x1D)));
        // No object registered at/before the word.
        assert_eq!(owner_at_offset(&[(16, 22, 0x2C)], 8), None);
    }

    #[test]
    fn ascii_runs_filter_short_sequences_and_apply_both_caps() {
        let mut bytes = b"ab\x00cdef\x00gh".to_vec();
        bytes.push(0);
        bytes.extend(vec![b'x'; 80]);
        let runs = ascii_runs(&bytes);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0], "cdef");
        assert_eq!(runs[1].len(), MAX_ASCII_LEN);

        let many: Vec<u8> = (0..15)
            .flat_map(|i| vec![b'a' + i, b'b' + i, b'c' + i, 0])
            .collect();
        assert_eq!(ascii_runs(&many).len(), MAX_ASCII_RUNS);
    }

    #[test]
    fn type_key_preserves_hex_case_and_null() {
        assert_eq!(type_key(None), "null");
        assert_eq!(type_key(Some(0x28)), "0x28");
        assert_eq!(type_key(Some(0x03)), "0x03");
    }

    #[test]
    fn bounded_reads_reject_truncated_and_overflowing_offsets() {
        assert_eq!(read_u16(&[1, 2, 3], 0), Some(0x0201));
        assert_eq!(read_u16(&[1, 2, 3], 2), None);
        assert_eq!(read_u32(&[1, 2, 3, 4], 0), Some(0x04030201));
        assert_eq!(read_u32(&[1, 2, 3], 0), None);
        assert_eq!(read_u32(&[1, 2, 3, 4], usize::MAX), None);
    }

    #[test]
    fn referrers_dedup_owners_but_count_every_reference() {
        let refs = [
            (7, 0x28u8, 0usize),
            (7, 0x28, 4),
            (9, 0x26, 8),
            (11, 0x37, 12),
        ];
        let (x28, x26, types) = classify_constraint_referrers(&refs);
        assert_eq!(x28, vec![7]);
        assert_eq!(x26, vec![9]);
        assert_eq!(types.get("0x28"), Some(&2));
        assert_eq!(types.get("0x26"), Some(&1));
        assert_eq!(types.get("0x37"), Some(&1));
    }

    #[test]
    fn ptr1_histogram_counts_resolved_types_and_unresolved_key() {
        let groups = [
            ConstraintGroup {
                ptr1_type: Some(0x28),
                ..Default::default()
            },
            ConstraintGroup {
                ptr1_type: Some(0x28),
                ..Default::default()
            },
            ConstraintGroup {
                ptr1_type: None,
                ..Default::default()
            },
            ConstraintGroup {
                ptr1_type: Some(0x03),
                ..Default::default()
            },
        ];
        let counts = ptr1_type_histogram(&groups);
        assert_eq!(counts.get("0x28"), Some(&2));
        assert_eq!(counts.get("null"), Some(&1));
        assert_eq!(counts.get("0x03"), Some(&1));
        assert_eq!(counts.len(), 3);
        assert!(ptr1_type_histogram(&[]).is_empty());
    }

    #[test]
    fn block_refs_split_object_and_string_matches_with_word_offsets() {
        let mut bytes = vec![0u8; 16];
        bytes[0..4].copy_from_slice(&7u32.to_le_bytes()); // object + string
        bytes[4..8].copy_from_slice(&9u32.to_le_bytes()); // object only
        bytes[8..12].copy_from_slice(&11u32.to_le_bytes()); // string only
                                                            // word at offset 12 stays zero and must be skipped

        let mut objects = AHashMap::new();
        objects.insert(7u32, (0x28u8, 100usize));
        objects.insert(9u32, (0x26u8, 200usize));
        let mut strings = HashMap::new();
        strings.insert(7u32, "NET_A".to_owned());
        strings.insert(11u32, "NET_B".to_owned());

        let (object_refs, string_refs) = constraint_block_refs(&bytes, &objects, &strings);
        assert_eq!(object_refs.len(), 2);
        assert_eq!(object_refs[0].key, 7);
        assert_eq!(object_refs[0].kind, 0x28);
        assert_eq!(object_refs[0].word_offset, 0);
        assert_eq!(object_refs[1].key, 9);
        assert_eq!(object_refs[1].word_offset, 4);
        assert_eq!(string_refs.len(), 2);
        assert_eq!(string_refs[0].word_offset, 0);
        assert_eq!(string_refs[0].value, "NET_A");
        assert_eq!(string_refs[1].word_offset, 8);
        assert_eq!(string_refs[1].value, "NET_B");
    }

    #[test]
    fn block_refs_ignore_trailing_partial_word() {
        let mut objects = AHashMap::new();
        objects.insert(7u32, (0x28u8, 100usize));
        objects.insert(9u32, (0x26u8, 200usize));
        // 5 bytes: only the first aligned word (7) is scanned; the trailing 9
        // is not a complete word and must not become a ref.
        let (object_refs, string_refs) =
            constraint_block_refs(&[7, 0, 0, 0, 9], &objects, &HashMap::new());
        assert_eq!(object_refs.len(), 1);
        assert_eq!(object_refs[0].word_offset, 0);
        assert!(string_refs.is_empty());
    }

    #[test]
    fn summary_counts_parsed_payload_not_raw_object_guesses() {
        let table = ConstraintTable {
            blocks_56: vec![ConstraintBlock::default()],
            blocks_256: vec![ConstraintBlock::default(), ConstraintBlock::default()],
            ..Default::default()
        };
        let group = ConstraintGroup {
            name: Some("NET".to_owned()),
            members: vec![ConstraintRef::default()],
            x28_owners: vec![42],
            ..Default::default()
        };
        let empty = ConstraintGroup::default();
        let mut ptr1 = BTreeMap::new();
        ptr1.insert("0x28".to_owned(), 2usize);

        let summary = constraint_summary(&[table], &[group, empty], 8, 320, ptr1.clone());
        assert_eq!(summary.x1d_count, 8);
        assert_eq!(summary.x2c_count, 320);
        assert_eq!(summary.x2c_named_count, 1);
        assert_eq!(summary.x2c_with_member_count, 1);
        assert_eq!(summary.x2c_with_x28_owner_count, 1);
        assert_eq!(summary.x2c_with_x26_owner_count, 0);
        assert_eq!(summary.x1d_block_56_count, 1);
        assert_eq!(summary.x1d_block_256_count, 2);
        assert_eq!(summary.ptr1_type_counts, ptr1);
    }
}

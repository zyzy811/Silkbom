//! One-shot forensic probe: count x06 component definitions and the hdr1 /
//! subtype distribution of their x03 field chains, to answer whether a board
//! actually carries the COMP_VALUE (hdr1 == 0x0002) field. Distinguishes
//! "board has no VALUE data" from "parser misses a VALUE encoding variant".
//!
//!   cargo run --example probe_comp_value -- <board.brd> [more boards...]

use silkbom::brd_version::{FieldOffsets, T03_HDR1_COMP_VALUE};
use silkbom::byte_reader::{u16_at, u32_at, u8_at};
use silkbom::scanner::ObjectTable;
use std::collections::HashMap;
use std::path::Path;

fn main() {
    for path in std::env::args().skip(1) {
        let p = Path::new(&path);
        let table = match ObjectTable::build(p, &|| false) {
            Ok(t) => t,
            Err(e) => {
                println!("{path}: BUILD ERR {e}");
                continue;
            }
        };
        let offs = FieldOffsets::for_layout(table.profile.fields);
        // ObjectTable doesn't retain the raw bytes, so re-read the file for the
        // field walk.
        let buf = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                println!("{path}: READ ERR {e}");
                continue;
            }
        };

        let mut x06: Vec<u32> = table
            .objects
            .iter()
            .filter_map(|(&k, &(t, _))| (t == 0x06).then_some(k))
            .collect();
        x06.sort_unstable();

        // (hdr1, subtype) -> count over every x03 reached from an x06 field chain.
        let mut field_dist: HashMap<(u16, u8), usize> = HashMap::new();
        let mut with_comp_value = 0usize;
        let mut seen = std::collections::HashSet::new();

        for &k06 in &x06 {
            let Some(&(_, o06)) = table.objects.get(&k06) else {
                continue;
            };
            let mut k = u32_at(&buf, o06 + offs.t06_fields);
            seen.clear();
            while k != 0 && table.objects.contains_key(&k) && seen.insert(k) {
                let Some(&(t, o)) = table.objects.get(&k) else {
                    break;
                };
                if t != 0x03 {
                    break;
                }
                let hdr1 = u16_at(&buf, o + offs.t03_hdr1);
                let sub = u8_at(&buf, o + offs.t03_subtype);
                *field_dist.entry((hdr1, sub)).or_insert(0) += 1;
                if hdr1 == T03_HDR1_COMP_VALUE {
                    with_comp_value += 1;
                }
                k = u32_at(&buf, o + offs.t03_next);
            }
        }

        let x03_count: usize = field_dist.values().sum();
        println!(
            "{path}: x06={} x03={} comp_value(hdr1=0x{:04X})={}",
            x06.len(),
            x03_count,
            T03_HDR1_COMP_VALUE,
            with_comp_value
        );
        let mut dist: Vec<_> = field_dist.into_iter().collect();
        dist.sort_unstable();
        for ((h, s), n) in dist {
            println!("  hdr1=0x{h:04X} subtype=0x{s:02X} count={n}");
        }
    }
}

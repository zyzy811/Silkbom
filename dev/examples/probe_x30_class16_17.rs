//! One-shot forensic probe: dump every x30 string graphic whose class is 16
//! (TOLERANCE) or 17 (USER PART NUMBER), with its subclass code and decoded
//! text, to decide whether these texts are design labels or component metadata.
//!
//!   cargo run --example probe_x30_class16_17 -- <board.brd>

use silkbom::brd_version::FieldOffsets;
use silkbom::byte_reader::{u16_at, u32_at, u8_at};
use silkbom::scanner::ObjectTable;
use std::path::Path;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: probe_x30_class16_17 <board.brd>");
    let table = ObjectTable::build(Path::new(&path), &|| false).expect("object table");
    let offs = FieldOffsets::for_layout(table.profile.fields);
    let buf = std::fs::read(&path).expect("read board");

    let mut x30: Vec<u32> = table
        .objects
        .iter()
        .filter_map(|(&k, &(t, _))| (t == 0x30).then_some(k))
        .collect();
    x30.sort_unstable();

    let mut hits = 0usize;
    for k in x30 {
        let Some(&(_, o)) = table.objects.get(&k) else {
            continue;
        };
        let class = u8_at(&buf, o + offs.t30_subtype);
        if class != 16 && class != 17 {
            continue;
        }
        let layer = u8_at(&buf, o + offs.t30_layer);
        let sg = u32_at(&buf, o + offs.t30_strgraphic);
        let text = match table.objects.get(&sg) {
            Some(&(0x31, so)) => {
                let slen = u16_at(&buf, so + offs.t31_len) as usize;
                let start = so + offs.t31_s;
                let end = (start + slen).min(buf.len());
                if start <= end {
                    let raw = &buf[start..end];
                    let nul = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                    String::from_utf8_lossy(&raw[..nul]).into_owned()
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };
        hits += 1;
        println!(
            "key={k} class=0x{class:02X} layer=0x{layer:02X} strgraphic=0x{sg:08X} text={text:?}"
        );
    }
    println!("total class16/17 x30 = {hits}");
}

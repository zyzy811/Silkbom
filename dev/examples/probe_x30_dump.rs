//! Forensic probe: dump every x30 string graphic with its class, subclass and
//! decoded text. Used to attribute W-X30-REFDES-UNMAPPED warnings on secondary
//! samples where the primary sample never exercised those class/subclass codes.
//!
//!   cargo run --example probe_x30_dump -- <board.brd> [only_class]

use silkbom::brd_version::FieldOffsets;
use silkbom::byte_reader::{u16_at, u32_at, u8_at};
use silkbom::scanner::ObjectTable;
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: probe_x30_dump <board.brd> [class]");
    let only: Option<u8> = args.next().and_then(|s| s.parse().ok());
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
        if let Some(c) = only {
            if class != c {
                continue;
            }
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
        println!("class=0x{class:02X} layer=0x{layer:02X} key={k} text={text:?}");
    }
    eprintln!("total x30 dumped = {hits}");
}

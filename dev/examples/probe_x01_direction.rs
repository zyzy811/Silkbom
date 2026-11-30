//! One-shot forensic probe: dump every x01 arc object's raw bytes together
//! with decoded endpoints/centre/radius, to locate the byte that encodes the
//! CLOCKWISE / COUNTERCLOCKWISE direction extracta reports.
//!
//!   cargo run --example probe_x01_direction -- <board.brd> > x01_dump.txt

use silkbom::brd_version::FieldOffsets;
use silkbom::byte_reader::i32_at;
use silkbom::scanner::ObjectTable;
use std::path::Path;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: probe_x01_direction <board.brd>");
    let table = ObjectTable::build(Path::new(&path), &|| false).expect("object table");
    let offs = FieldOffsets::for_layout(table.profile.fields);
    let buf = std::fs::read(&path).expect("read board");

    let mut keys: Vec<u32> = table
        .objects
        .iter()
        .filter_map(|(&k, &(t, _))| (t == 0x01).then_some(k))
        .collect();
    keys.sort_unstable();

    for k in keys {
        let Some(&(_, o)) = table.objects.get(&k) else {
            continue;
        };
        if o + 84 > buf.len() {
            continue;
        }
        let sx = i32_at(&buf, o + offs.t01_coords);
        let sy = i32_at(&buf, o + offs.t01_coords + 4);
        let ex = i32_at(&buf, o + offs.t01_coords + 8);
        let ey = i32_at(&buf, o + offs.t01_coords + 12);
        let cx = i32_at(&buf, o + offs.t01_x);
        let cy = i32_at(&buf, o + offs.t01_y);
        let r = i32_at(&buf, o + offs.t01_r);
        let bytes: String = buf[o..o + 84].iter().map(|b| format!("{b:02X}")).collect();
        println!("key={k} sx={sx} sy={sy} ex={ex} ey={ey} cx={cx} cy={cy} r={r} bytes={bytes}");
    }
}

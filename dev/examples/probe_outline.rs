//! Forensic probe: dump board-geometry candidates from a BRD object table.
//!
//! Reports class/subclass histograms for shape (0x28), rect (0x24) and graphic
//! path (0x14) objects, then walks segment chains of the most likely outline
//! candidates. Useful when a board displays an edge in Allegro but the parsed
//! outline is empty, without hard-coding any single board's subclass code.
//!
//!   cargo run --example probe_outline -- <board.brd> [max_shapes]

use silkbom::brd_version::FieldOffsets;
use silkbom::byte_reader::{i32_at, u32_at, u8_at};
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;
use std::collections::BTreeMap;
use std::path::Path;

type LargeShape = (f64, u32, u8, u8, [f64; 2], [f64; 2]);

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: probe_outline <board.brd> [max_shapes]");
    let max_shapes: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(24);
    let table = ObjectTable::build(Path::new(&path), &|| false).expect("object table");
    let offs = FieldOffsets::for_layout(table.profile.fields);
    let bytes = std::fs::read(&path).expect("read board");
    let scale = LengthUnit::Nm.scale(table.header.board_units, table.header.unit_divisor);
    let x = |o: usize| i32_at(&bytes, o) as f64 * scale;
    let y = |o: usize| -(i32_at(&bytes, o) as f64 * scale);
    let cd = |o: usize| {
        f64::from_bits(((u32_at(&bytes, o) as u64) << 32) | u32_at(&bytes, o + 4) as u64) * scale
    };
    let cdy = |o: usize| -cd(o);

    println!(
        "profile={:?} divisor={} raw_counts={:?}",
        table.profile.version, table.header.unit_divisor, table.counts
    );

    let mut keys: Vec<u32> = table.objects.keys().copied().collect();
    keys.sort_unstable();

    for (ty, class_off, layer_off, label) in [
        (0x28u8, offs.t28_class, offs.t28_layer, "shape"),
        (0x24u8, offs.t24_class, offs.t24_layer, "rect"),
        (0x14u8, offs.t14_subtype, offs.t14_layer, "x14 path"),
    ] {
        let mut hist: BTreeMap<(u8, u8), usize> = BTreeMap::new();
        for &k in &keys {
            let Some(&(t, o)) = table.objects.get(&k) else {
                continue;
            };
            if t == ty {
                *hist
                    .entry((u8_at(&bytes, o + class_off), u8_at(&bytes, o + layer_off)))
                    .or_default() += 1;
            }
        }
        println!("\n{label} 0x{ty:02X} class/subclass histogram:");
        for ((c, s), n) in hist {
            println!("  class=0x{c:02X} sub=0x{s:02X} count={n}");
        }
    }

    println!("\nall 0x24 rects:");
    for &k in &keys {
        let Some(&(0x24, o)) = table.objects.get(&k) else {
            continue;
        };
        println!(
            "  key={k} class=0x{:02X} sub=0x{:02X} corners=({:.4},{:.4})..({:.4},{:.4})",
            u8_at(&bytes, o + offs.t24_class),
            u8_at(&bytes, o + offs.t24_layer),
            x(o + offs.t24_coords),
            y(o + offs.t24_coords + 4),
            x(o + offs.t24_coords + 8),
            y(o + offs.t24_coords + 12),
        );
    }

    let mut large: Vec<LargeShape> = Vec::new();
    for &k in &keys {
        let Some(&(0x28, o)) = table.objects.get(&k) else {
            continue;
        };
        let a = [x(o + offs.t28_coords), y(o + offs.t28_coords + 4)];
        let b = [x(o + offs.t28_coords + 8), y(o + offs.t28_coords + 12)];
        let area = (a[0] - b[0]).abs() * (a[1] - b[1]).abs();
        if area > 1.0 {
            large.push((
                area,
                k,
                u8_at(&bytes, o + offs.t28_class),
                u8_at(&bytes, o + offs.t28_layer),
                a,
                b,
            ));
        }
    }
    large.sort_unstable_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("\nlargest 0x28 shape envelopes (area > 1 mm^2):");
    for (area, k, class, sub, a, b) in large.iter().take(20) {
        println!(
            "  key={k} class=0x{class:02X} sub=0x{sub:02X} area={area:.1} bbox={a:?}..{b:?} firstseg={}",
            u32_at(&bytes, table.objects[k].1 + offs.t28_firstseg)
        );
    }

    println!("\nx14 board-geometry paths (class=0x01 sub=0xEA|0xFD):");
    for &k in &keys {
        let Some(&(0x14, o)) = table.objects.get(&k) else {
            continue;
        };
        let class = u8_at(&bytes, o + offs.t14_subtype);
        let sub = u8_at(&bytes, o + offs.t14_layer);
        if class != 0x01 || !matches!(sub, 0xEA | 0xFD) {
            continue;
        }
        let ptr1 = u32_at(&bytes, o + offs.t14_ptr1);
        let ptr2 = u32_at(&bytes, o + offs.t14_ptr2);
        let mut seg = ptr2;
        let mut seen = std::collections::HashSet::new();
        let mut chain = Vec::new();
        while seg != 0 && seen.insert(seg) && chain.len() < 32 {
            let Some(&(st, so)) = table.objects.get(&seg) else {
                break;
            };
            let detail = match st {
                0x15..=0x17 => format!(
                    "line ({:.4},{:.4})->({:.4},{:.4}) w={:.4}",
                    x(so + offs.t15_coords),
                    y(so + offs.t15_coords + 4),
                    x(so + offs.t15_coords + 8),
                    y(so + offs.t15_coords + 12),
                    x(so + offs.t15_width)
                ),
                0x01 => format!(
                    "arc ({:.4},{:.4})->({:.4},{:.4}) c=({:.4},{:.4}) r={:.4} dir=0x{:02X} w={:.4}",
                    x(so + offs.t01_coords),
                    y(so + offs.t01_coords + 4),
                    x(so + offs.t01_coords + 8),
                    y(so + offs.t01_coords + 12),
                    cd(so + offs.t01_x),
                    cdy(so + offs.t01_y),
                    cd(so + offs.t01_r),
                    u8_at(&bytes, so + offs.t01_dir),
                    x(so + offs.t01_width)
                ),
                _ => format!("0x{st:02X}"),
            };
            chain.push(format!("k={seg} {detail}"));
            seg = match st {
                0x15..=0x17 => u32_at(&bytes, so + offs.t15_next),
                0x01 => u32_at(&bytes, so + offs.t01_next),
                _ => 0,
            };
        }
        println!(
            "  key={k} class=0x{class:02X} sub=0x{sub:02X} ptr1={ptr1}(ty={:?}) ptr2={ptr2} chain_len={}",
            table.objects.get(&ptr1).map(|v| v.0),
            chain.len()
        );
        for item in chain {
            println!("    {item}");
        }
    }

    println!("\nshape segment chains (first 0x28 objects with a non-zero firstseg):");
    let mut shown = 0usize;
    for &k in &keys {
        if shown >= max_shapes {
            break;
        }
        let Some(&(0x28, o)) = table.objects.get(&k) else {
            continue;
        };
        let first = u32_at(&bytes, o + offs.t28_firstseg);
        if first == 0 {
            continue;
        }
        let class = u8_at(&bytes, o + offs.t28_class);
        let sub = u8_at(&bytes, o + offs.t28_layer);
        let a = [x(o + offs.t28_coords), y(o + offs.t28_coords + 4)];
        let b = [x(o + offs.t28_coords + 8), y(o + offs.t28_coords + 12)];
        let mut seg = first;
        let mut seen = std::collections::HashSet::new();
        let mut types = Vec::new();
        let mut points = Vec::new();
        while seg != 0 && seen.insert(seg) && types.len() < 24 {
            let Some(&(st, so)) = table.objects.get(&seg) else {
                break;
            };
            let (sx, sy) = match st {
                0x15..=0x17 => (x(so + offs.t15_coords), y(so + offs.t15_coords + 4)),
                0x01 => (x(so + offs.t01_coords), y(so + offs.t01_coords + 4)),
                _ => {
                    types.push(format!("0x{st:02X}"));
                    break;
                }
            };
            types.push(format!("0x{st:02X}"));
            points.push([sx, sy]);
            seg = match st {
                0x15..=0x17 => u32_at(&bytes, so + offs.t15_next),
                0x01 => u32_at(&bytes, so + offs.t01_next),
                _ => 0,
            };
        }
        println!(
            "  key={k} class=0x{class:02X} sub=0x{sub:02X} bbox={a:?}..{b:?} firstseg={first} types={types:?} pts={points:?}"
        );
        shown += 1;
    }
}

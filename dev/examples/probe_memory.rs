use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Measure the peak heap the BoardIR Value tree occupies vs the serialized
/// size, to quantify what streaming would save on memory.
struct CountingAlloc;
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if !p.is_null() {
            let prev = ALLOCATED.fetch_add(layout.size(), Ordering::SeqCst);
            let cur = prev + layout.size();
            let mut peak = PEAK.load(Ordering::SeqCst);
            while cur > peak {
                match PEAK.compare_exchange(peak, cur, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break,
                    Err(v) => peak = v,
                }
            }
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        ALLOCATED.fetch_sub(layout.size(), Ordering::SeqCst);
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static A: CountingAlloc = CountingAlloc;

fn main() {
    let arg1 = std::env::args().nth(1).unwrap();
    let arg2 = std::env::args().nth(2).unwrap_or_else(|| "mm".to_owned());
    let path = std::path::Path::new(&arg1);
    let unit = match arg2.as_str() {
        "mil" => LengthUnit::Nm,
        _ => LengthUnit::Nm,
    };

    let t0 = Instant::now();
    let buf = std::fs::read(path).unwrap();
    let t1 = Instant::now();
    let table = ObjectTable::build_from_bytes(&buf, path, &|| false).unwrap();
    let t2 = Instant::now();
    let reader = FieldReader::new_from_bytes(&table, buf, unit).unwrap();
    let t3 = Instant::now();
    let ir = reader.to_board_ir(&|| false).unwrap();
    let t4 = Instant::now();
    let peak_after_build = PEAK.load(Ordering::SeqCst);
    let s = serde_json::to_string(&ir).unwrap();
    let t5 = Instant::now();
    let peak_after_serialize = PEAK.load(Ordering::SeqCst);
    let pretty = serde_json::to_string_pretty(&ir).unwrap();
    let t6 = Instant::now();
    let peak_after_pretty = PEAK.load(Ordering::SeqCst);

    drop(pretty);
    let _ = (t1, t2, t3, t5, t6);

    println!("board: {}", path.display());
    println!(
        "read={:.1}ms  scan={:.1}ms  stage2={:.1}ms  build_value={:.1}ms  serialize={:.1}ms  pretty={:.1}ms",
        (t1 - t0).as_secs_f64() * 1000.0,
        (t2 - t1).as_secs_f64() * 1000.0,
        (t3 - t2).as_secs_f64() * 1000.0,
        (t4 - t3).as_secs_f64() * 1000.0,
        (t5 - t4).as_secs_f64() * 1000.0,
        (t6 - t5).as_secs_f64() * 1000.0,
    );
    println!("json bytes (compact) = {}", s.len());
    println!(
        "peak heap after build_value  = {:.1} MB",
        peak_after_build as f64 / 1_048_576.0
    );
    println!(
        "peak heap after serialize    = {:.1} MB",
        peak_after_serialize as f64 / 1_048_576.0
    );
    println!(
        "peak heap after pretty       = {:.1} MB",
        peak_after_pretty as f64 / 1_048_576.0
    );
    println!(
        "Value-tree overhead (peak - json) = {:.1} MB",
        (peak_after_build as f64 - s.len() as f64) / 1_048_576.0
    );
}

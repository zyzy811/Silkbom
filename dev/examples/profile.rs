//! Profiling probe: measures where time goes in the BRD -> BoardIR pipeline.
//!
//! Run with `cargo run --release --manifest-path rust/Cargo.toml \
//!   --example profile -- <board.brd> [iterations]`.
//!
//! Follows the product path after the shared-read change: one `fs::read` is
//! borrowed by stage 1 (`ObjectTable::build_from_bytes`) and moved into stage 2
//! (`FieldReader::new_from_bytes`). The read is still measured separately so
//! optimisation targets measured hot spots, not guesses.

use std::time::Instant;

use silkbom::field_reader::FieldReader;
use silkbom::format::LengthUnit;
use silkbom::scanner::ObjectTable;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(args.get(1).expect("usage: profile <board.brd> [iters]"));
    let iters: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);

    let size_mb = std::fs::metadata(path)
        .map(|m| m.len() as f64 / 1_048_576.0)
        .unwrap_or(0.0);
    println!(
        "board: {} ({size_mb:.1} MB), iters: {iters}",
        path.display()
    );
    println!(
        "{:>6} {:>12} {:>12} {:>12} {:>12} {:>12}",
        "iter", "read", "stage1_scan", "stage2_setup", "build_value", "serialize"
    );

    let mut sums = [0.0f64; 5];
    for i in 0..iters {
        let t0 = Instant::now();
        let buf = std::fs::read(path).unwrap_or_else(|e| panic!("read: {e}"));
        let t1 = Instant::now();
        let table = ObjectTable::build_from_bytes(&buf, path, &|| false)
            .unwrap_or_else(|e| panic!("stage1: {e}"));
        let t2 = Instant::now();
        let reader = FieldReader::new_from_bytes(&table, buf, LengthUnit::Nm)
            .unwrap_or_else(|e| panic!("stage2 new: {e}"));
        let t3 = Instant::now();
        let ir = reader.to_board_ir(&|| false).unwrap();
        let t4 = Instant::now();
        // Serialization is a separate, measured cost from building the Value
        // tree: `to_board_ir` constructs millions of JSON Value nodes, then
        // `write_pretty` walks them again. Splitting the two shows whether an
        // optimisation should target build or serialize.
        let _ = serde_json::to_string(&ir).unwrap();
        let t5 = Instant::now();

        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
        let stages = [
            ms(t0, t1), // one shared file read
            ms(t1, t2), // stage1 scan (no I/O)
            ms(t2, t3), // stage2 setup (no I/O)
            ms(t3, t4), // IR build (Value tree)
            ms(t4, t5), // IR serialize (to_string)
        ];
        for (s, v) in sums.iter_mut().zip(stages) {
            *s += v;
        }
        println!(
            "{:>6} {:>11.1}ms {:>11.1}ms {:>11.1}ms {:>11.1}ms {:>11.1}ms",
            i + 1,
            stages[0],
            stages[1],
            stages[2],
            stages[3],
            stages[4]
        );
        drop(ir);
    }

    println!(
        "{:>6} {:>11.1}ms {:>11.1}ms {:>11.1}ms {:>11.1}ms {:>11.1}ms",
        "avg",
        sums[0] / iters as f64,
        sums[1] / iters as f64,
        sums[2] / iters as f64,
        sums[3] / iters as f64,
        sums[4] / iters as f64
    );
    let total: f64 = sums.iter().sum::<f64>() / iters as f64;
    println!(
        "total avg: {total:.1}ms  (read = {:.0}%, build = {:.0}%, serialize = {:.0}% of total)",
        100.0 * sums[0] / iters as f64 / total,
        100.0 * sums[3] / iters as f64 / total,
        100.0 * sums[4] / iters as f64 / total
    );
}

//! Regression tests for malformed/truncated BRD inputs and Latin-1 names.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use silkbom::scanner::ObjectTable;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempBrd(PathBuf);

impl TempBrd {
    fn new(bytes: Vec<u8>) -> Self {
        let dir = std::env::temp_dir().join("silkbom-work");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!(
            "silkbom-malformed-{}-{}.brd",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, bytes).unwrap();
        Self(path)
    }
}

impl Drop for TempBrd {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn base(len: usize, strings_count: u32) -> Vec<u8> {
    let mut b = vec![0u8; len];
    b[0..4].copy_from_slice(&0x0014_0400u32.to_le_bytes());
    b[384] = 0x01; // BOARD_UNITS = mil, 0x180
    b[404..408].copy_from_slice(&strings_count.to_le_bytes());
    b[620..624].copy_from_slice(&100u32.to_le_bytes());
    b
}

#[test]
fn string_table_start_beyond_eof_is_an_error() {
    let f = TempBrd::new(base(2000, 1));
    let err = match ObjectTable::build(&f.0, &|| false) {
        Ok(_) => panic!("expected string table error"),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("string table starts"),
        "unexpected error: {err}"
    );
}

#[test]
fn unterminated_string_entry_is_an_error() {
    let mut b = base(5000, 1);
    b[4608..4612].copy_from_slice(&7u32.to_le_bytes());
    for x in &mut b[4612..] {
        *x = b'A';
    }
    let f = TempBrd::new(b);
    let err = match ObjectTable::build(&f.0, &|| false) {
        Ok(_) => panic!("expected unterminated string error"),
        Err(e) => e,
    };
    assert!(
        err.to_string().contains("no NUL terminator"),
        "unexpected error: {err}"
    );
}

#[test]
fn truncated_prefixes_never_panic() {
    let mut b = base(5000, 1);
    b[4608..4612].copy_from_slice(&7u32.to_le_bytes());
    b[4612] = 0;
    for n in [0, 4, 404, 408, 620, 0x1200, 0x1204, 0x1208, b.len() - 1] {
        let f = TempBrd::new(b[..n].to_vec());
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ObjectTable::build(&f.0, &|| false)
        }));
        assert!(
            outcome.is_ok(),
            "ObjectTable::build panicked at prefix len {n}"
        );
        assert!(
            outcome.expect("no panic").is_err(),
            "truncated prefix at len {n} must fail loudly, not return an empty table"
        );
    }
}

#[test]
fn truncated_object_header_is_an_error_not_a_panic() {
    // A 4-byte x03 object at EOF: the old scanner validated only cursor+4
    // then read o+16/o+18 through unchecked primitives.
    let mut b = base(6000, 1);
    b[4608..4612].copy_from_slice(&7u32.to_le_bytes());
    b[4612] = 0;
    let object_start = 0x1400;
    b[object_start] = 0x03;
    b[object_start + 1..object_start + 4].copy_from_slice(&[0u8; 3]);
    let f = TempBrd::new(b[..object_start + 4].to_vec());
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ObjectTable::build(&f.0, &|| false)
    }));
    assert!(outcome.is_ok(), "truncated x03 header must not panic");
    assert!(
        outcome.expect("no panic").is_err(),
        "truncated x03 header must return an error"
    );
}

#[test]
fn x21_zero_size_is_an_error_not_an_infinite_loop() {
    let mut b = base(6000, 1);
    b[4608..4612].copy_from_slice(&7u32.to_le_bytes());
    b[4612] = 0;
    let object_start = 0x1400;
    b[object_start] = 0x21;
    b[object_start + 2..object_start + 4].copy_from_slice(&1304u16.to_le_bytes());
    // size at +4 stays zero: the old scanner advanced by 0 forever.
    let f = TempBrd::new(b);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ObjectTable::build(&f.0, &|| false)
    }));
    assert!(outcome.is_ok(), "x21 zero size must not panic");
    assert!(
        outcome.expect("no panic").is_err(),
        "x21 zero size must fail loudly instead of spinning"
    );
}

#[test]
fn latin1_string_table_names_are_preserved() {
    let mut b = base(5000, 1);
    b[4608..4612].copy_from_slice(&7u32.to_le_bytes());
    b[4612..4617].copy_from_slice(b"NET_\xB5");
    b[4617] = 0;
    // Layer count is no longer guessed (E-LAYER-NO-X2A): give the minimal BRD
    // a real x2A reference entry. Entry 4 of the layer map lives at 1072+4*8.
    b[1108..1112].copy_from_slice(&0x77u32.to_le_bytes());
    b[4620] = 0x2A; // object type, scan resumes after 8-byte string slot
    b[4622..4624].copy_from_slice(&1u16.to_le_bytes()); // x2A.size = 1 reference
    b[4636..4640].copy_from_slice(&0x77u32.to_le_bytes()); // trailing key
    let f = TempBrd::new(b);
    let table = ObjectTable::build(&f.0, &|| false).expect("valid minimal BRD");
    assert_eq!(table.string(7), Some("NET_µ"));
    assert_eq!(table.layer_count, 1);
}

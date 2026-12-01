use std::path::{Path, PathBuf};

use silkbom_gui::core::ConvertOptions;

const DIGEST: [u8; 32] = [0x12; 32];

fn assert_named(path: &Path, stem: &str) {
    let name = path.file_name().unwrap().to_string_lossy();
    let rest = name
        .strip_prefix(&format!("{stem}_"))
        .unwrap_or_else(|| panic!("unexpected name: {name}"));
    let (digits, extension) = rest.split_once('.').unwrap();
    assert_eq!(digits.len(), 8);
    assert!(digits.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(extension, "html");
}

#[test]
fn none_output_dir_stays_in_the_same_directory() {
    let input = Path::new("boards/Nixie.brd");
    let output = ConvertOptions::output_path_for(input, None, &DIGEST);
    assert_eq!(output.parent(), Some(Path::new("boards")));
    assert_named(&output, "Nixie");
}

#[test]
fn explicit_output_dir_uses_the_input_stem() {
    let input = Path::new("boards/Nixie.brd");
    let output = ConvertOptions::output_path_for(input, Some(Path::new("out")), &DIGEST);
    assert_eq!(output.parent(), Some(Path::new("out")));
    assert_named(&output, "Nixie");
    assert_eq!(
        output,
        ConvertOptions::output_path_for(input, Some(Path::new("out")), &DIGEST)
    );
}

#[test]
fn uppercase_brd_extension_keeps_the_stem_case() {
    let input = Path::new("boards/NIXIE.BRD");
    assert_named(
        &ConvertOptions::output_path_for(input, None, &DIGEST),
        "NIXIE",
    );
    assert_named(
        &ConvertOptions::output_path_for(input, Some(Path::new("out")), &DIGEST),
        "NIXIE",
    );
}

#[test]
fn only_a_matching_generated_suffix_is_stripped() {
    // 自己生成的后缀会被剥掉再按同一摘要重拼，命名幂等。
    let generated = Path::new("boards/Nixie_12121212.brd");
    assert_eq!(
        ConvertOptions::output_path_for(generated, None, &DIGEST),
        PathBuf::from("boards/Nixie_12121212.html")
    );
    // 伪后缀不信任，原样保留后再追加真实摘要。
    let fake = Path::new("boards/Nixie_9f3a2c17.brd");
    assert_eq!(
        ConvertOptions::output_path_for(fake, None, &DIGEST),
        PathBuf::from("boards/Nixie_9f3a2c17_12121212.html")
    );
    // 日期名不能被当作后缀剥掉。
    let dated = Path::new("boards/Nixie_20261201.brd");
    assert_eq!(
        ConvertOptions::output_path_for(dated, None, &DIGEST),
        PathBuf::from("boards/Nixie_20261201_12121212.html")
    );
}

#[test]
fn different_digest_produces_different_output() {
    let input = Path::new("boards/Nixie.brd");
    assert_ne!(
        ConvertOptions::output_path_for(input, None, &[0x12; 32]),
        ConvertOptions::output_path_for(input, None, &[0x34; 32])
    );
}

#[test]
fn same_digest_same_stem_is_path_independent() {
    // 文件名只看 stem + 摘要，不看目录：同一 BRD 拷贝改名后重名即同源。
    let a = ConvertOptions::output_path_for(Path::new("C:/boards/Nixie.brd"), None, &[0x12; 32]);
    let b = ConvertOptions::output_path_for(
        Path::new("D:/archive/Nixie.brd"),
        Some(Path::new("out")),
        &[0x12; 32],
    );
    assert_eq!(a.file_name(), b.file_name());
}

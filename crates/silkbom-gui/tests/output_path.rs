use std::path::{Path, PathBuf};

use silkbom_gui::core::ConvertOptions;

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
    let output = ConvertOptions::output_path_for(input, None);
    assert_eq!(output.parent(), Some(Path::new("boards")));
    assert_named(&output, "Nixie");
}

#[test]
fn explicit_output_dir_uses_the_input_stem() {
    let input = Path::new("boards/Nixie.brd");
    let output = ConvertOptions::output_path_for(input, Some(Path::new("out")));
    assert_eq!(output.parent(), Some(Path::new("out")));
    assert_named(&output, "Nixie");
    assert_eq!(
        output,
        ConvertOptions::output_path_for(input, Some(Path::new("out")))
    );
}

#[test]
fn uppercase_brd_extension_keeps_the_stem_case() {
    let input = Path::new("boards/NIXIE.BRD");
    assert_named(&ConvertOptions::output_path_for(input, None), "NIXIE");
    assert_named(
        &ConvertOptions::output_path_for(input, Some(Path::new("out"))),
        "NIXIE",
    );
}

#[test]
fn existing_suffix_is_not_stacked() {
    let input = Path::new("boards/Nixie_9f3a2c17.brd");
    assert_eq!(
        ConvertOptions::output_path_for(input, None),
        PathBuf::from("boards/Nixie_9f3a2c17.html")
    );
}

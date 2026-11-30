//! 产物命名边界：CLI 与 GUI 共用的稳定文件名规则。
//!
//! 默认产物名 = 输入 stem + `_` + 8 位十六进制后缀 + 扩展名。后缀由输入路径
//! 的 FNV-1a 摘要低 32 位生成：同一输入永远得到同一名字，因此 GUI 的覆盖
//! 预检与实际写入使用同一路径；不同输入的碰撞概率可忽略。
//!
//! 输入 stem 已经带 `_<8 位 hex>` 时视为已有后缀，原样沿用，不重复叠加。

use std::path::{Path, PathBuf};

const SUFFIX_LEN: usize = 8;

/// 统一哈希模块提供 FNV-1a；这里只负责路径归一化与取低 32 位。
fn stable_hash(path: &Path) -> u32 {
    let normalized = path.to_string_lossy().replace('\\', "/");
    crate::hash::fnv1a_64(normalized.as_bytes()) as u32
}

fn has_suffix(stem: &str) -> bool {
    let Some((_, digits)) = stem.rsplit_once('_') else {
        return false;
    };
    digits.len() == SUFFIX_LEN && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 输入文件对应的产物 stem（保留原始大小写）。
pub fn artifact_stem(input: &Path) -> String {
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "output".to_owned());
    if has_suffix(&stem) {
        return stem;
    }
    format!("{stem}_{:08x}", stable_hash(input))
}

/// 默认产物路径：同目录（或指定输出目录）、稳定后缀名、目标扩展名。
pub fn output_path(input: &Path, extension: &str, output_dir: Option<&Path>) -> PathBuf {
    let file_name = format!("{}.{}", artifact_stem(input), extension);
    match output_dir {
        Some(dir) => dir.join(file_name),
        None => input.with_file_name(file_name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_is_stable_and_distinguishes_inputs() {
        let first = Path::new("C:/boards/beaglebone_ai.brd");
        assert_eq!(artifact_stem(first), artifact_stem(first));
        assert_eq!(
            artifact_stem(Path::new("C:\\boards\\beaglebone_ai.brd")),
            artifact_stem(first)
        );
        assert_ne!(
            artifact_stem(first),
            artifact_stem(Path::new("C:/boards/Nixie.brd"))
        );
        assert_eq!(
            artifact_stem(first).len(),
            "beaglebone_ai".len() + 1 + SUFFIX_LEN
        );
    }

    #[test]
    fn existing_suffix_is_not_stacked() {
        for stem in ["board_9f3a2c17", "NIXIE_ABCD1234", "x_00000000"] {
            let input = Path::new(stem).with_extension("brd");
            assert_eq!(artifact_stem(&input), stem);
        }
        // 非 8 位或非 hex 的尾部不算后缀，仍会追加。
        let input = Path::new("board_9f3a2c1.brd");
        assert!(artifact_stem(input).starts_with("board_9f3a2c1_"));
        let input = Path::new("board_nothex00.brd");
        assert!(artifact_stem(input).starts_with("board_nothex00_"));
    }

    #[test]
    fn output_path_honours_directory_and_case() {
        let input = Path::new("C:/boards/NIXIE.BRD");
        let default = output_path(input, "html", None);
        assert_eq!(default.parent(), Some(Path::new("C:/boards")));
        assert_eq!(
            default.file_name().unwrap().to_string_lossy(),
            format!("NIXIE_{:08x}.html", stable_hash(input))
        );
        let explicit = output_path(input, "ir.json", Some(Path::new("out")));
        assert_eq!(explicit.parent(), Some(Path::new("out")));
        assert!(explicit
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("NIXIE_"));
        assert!(explicit.to_string_lossy().ends_with(".ir.json"));
    }
}

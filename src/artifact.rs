//! 产物命名边界：CLI 与 GUI 共用的稳定文件名规则。
//!
//! 默认产物名 = 输入 stem + `_` + 8 位十六进制后缀 + 扩展名。后缀由**源文件
//! 字节**的 SHA-256 前 8 个 hex 字符生成：同一内容在不同路径得到同一名字，
//! 重名即同源（32 位截位的碰撞概率可忽略）。摘要由调用方只计算一次，再分层
//! 截位供文件名（8 位）与 `source_sha16`（16 位）使用，因此预检与实际写入
//! 永远指向同一路径。
//!
//! 输入 stem 已经带 `_<8 位 hex>` 时先剥掉旧后缀再拼真实摘要，不信任输入
//! 文件名里的伪后缀；改名会被接受（新内容 → 新文件名）。

use std::path::{Path, PathBuf};

use crate::hash::hex_prefix;

const SUFFIX_LEN: usize = 8;

/// 去掉输入 stem 末尾**由本工具生成**的 8 位 hex 后缀。
///
/// 只有尾部 hex 与本次真实摘要前 8 位一致时才剥，保证幂等命名；`board_20261201`
/// 这类日期名（恰好也是 8 位 hex）不会被误伤。伪后缀同样原样保留，由真实摘要
/// 重新拼接，绝不信任文件名里的身份。
fn strip_suffix<'a>(stem: &'a str, digest: &[u8; 32]) -> &'a str {
    let Some((base, digits)) = stem.rsplit_once('_') else {
        return stem;
    };
    if digits.len() == SUFFIX_LEN
        && digits.bytes().all(|b| b.is_ascii_hexdigit())
        && digits.eq_ignore_ascii_case(&hex_prefix(digest, SUFFIX_LEN))
    {
        base
    } else {
        stem
    }
}

/// 输入文件对应的产物 stem（保留原始大小写），后缀取源文件摘要前 8 位 hex。
pub fn artifact_stem(input: &Path, digest: &[u8; 32]) -> String {
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "output".to_owned());
    format!(
        "{}_{}",
        strip_suffix(&stem, digest),
        hex_prefix(digest, SUFFIX_LEN)
    )
}

/// 默认产物路径：同目录（或指定输出目录）、稳定后缀名、目标扩展名。
pub fn output_path(
    input: &Path,
    extension: &str,
    output_dir: Option<&Path>,
    digest: &[u8; 32],
) -> PathBuf {
    let file_name = format!("{}.{}", artifact_stem(input, digest), extension);
    match output_dir {
        Some(dir) => dir.join(file_name),
        None => input.with_file_name(file_name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(byte: u8) -> [u8; 32] {
        [byte; 32]
    }

    #[test]
    fn suffix_is_stable_and_distinguishes_inputs() {
        let first = Path::new("C:/boards/beaglebone_ai.brd");
        let d = digest(0xab);
        assert_eq!(artifact_stem(first, &d), artifact_stem(first, &d));
        assert_ne!(
            artifact_stem(first, &d),
            artifact_stem(first, &digest(0xcd))
        );
        // 同样内容、不同路径：stem 相同则产物名相同。
        assert_eq!(
            artifact_stem(first, &d),
            artifact_stem(Path::new("D:/copies/beaglebone_ai.brd"), &d)
        );
        assert_eq!(
            artifact_stem(first, &d).len(),
            "beaglebone_ai".len() + 1 + SUFFIX_LEN
        );
    }

    #[test]
    fn only_matching_generated_suffix_is_stripped() {
        let d = digest(0x12); // 真实摘要前 8 位 = "12121212"
                              // 只有与真实摘要一致的后缀才剥掉，产物名幂等。
        assert_eq!(
            artifact_stem(Path::new("board_12121212.brd"), &d),
            "board_12121212"
        );
        assert_eq!(
            artifact_stem(Path::new("NIXIE_12121212.brd"), &d),
            "NIXIE_12121212"
        );
        // 日期名同样可能被判为 8 位 hex，必须保留。
        assert_eq!(
            artifact_stem(Path::new("board_20261201.brd"), &d),
            "board_20261201_12121212"
        );
        // 伪后缀、非 8 位、非 hex 一律原样保留后再追加真实摘要。
        assert_eq!(
            artifact_stem(Path::new("board_9f3a2c17.brd"), &d),
            "board_9f3a2c17_12121212"
        );
        assert_eq!(
            artifact_stem(Path::new("board_9f3a2c1.brd"), &d),
            "board_9f3a2c1_12121212"
        );
        assert_eq!(
            artifact_stem(Path::new("board_nothex00.brd"), &d),
            "board_nothex00_12121212"
        );
    }

    #[test]
    fn filename_suffix_and_board_id_share_one_digest() {
        use crate::hash::{hex_prefix, sha256_file};

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let input = root.join("data/samples/Allegro/17.2/nixie/nixie.brd");
        let digest = sha256_file(&input).expect("hash sample");
        let name = artifact_stem(&input, &digest);
        let suffix = name.rsplit_once('_').expect("suffix").1;
        let sha16 = hex_prefix(&digest, 16);
        assert_eq!(suffix, &sha16[..8], "文件名后缀必须等于 board id 前 8 位");
        assert_eq!(sha16.len(), 16);
    }

    #[test]
    fn output_path_honours_directory_and_case() {
        let d = digest(0x34);
        let input = Path::new("C:/boards/NIXIE.BRD");
        let default = output_path(input, "html", None, &d);
        assert_eq!(default.parent(), Some(Path::new("C:/boards")));
        assert_eq!(
            default.file_name().unwrap().to_string_lossy(),
            "NIXIE_34343434.html"
        );
        let explicit = output_path(input, "ir.json", Some(Path::new("out")), &d);
        assert_eq!(explicit.parent(), Some(Path::new("out")));
        assert_eq!(
            explicit.file_name().unwrap().to_string_lossy(),
            "NIXIE_34343434.ir.json"
        );
    }
}

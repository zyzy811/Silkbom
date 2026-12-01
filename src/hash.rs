//! 哈希工具：明确区分「内容摘要」「稳定短码」与「内存索引 / 测试伪随机」三类用途。
//!
//! 产品代码里真正常驻的哈希分三种，不要互相替换：
//! - [`sha256_file`]：源文件字节的 SHA-256，产物文件名与 board id 的**唯一**
//!   真值。一份摘要分层截位：文件名 8 hex、board id 16 hex。流式 1 MiB 读取，
//!   峰值内存与文件大小无关。
//! - [`fnv1a_64`]：无随机种子、跨进程跨平台稳定，供 IR/调试等既有短码使用。
//! - 容器哈希：`ahash` 的 `AHashMap/AHashSet`（解析热路径，进程内随机种子）
//!   与 `std::HashMap/HashSet`（普通内存索引）。它们只在进程内做查找，
//!   值不写进 IR / 产物，因此**不应**改用 FNV——那会丢掉 ahash 的整数键
//!   性能，也不会带来跨进程稳定性收益。`BTreeMap` 是有序容器，不属于哈希。

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

/// 流式摘要的块大小：1 MiB 堆缓冲，不随文件大小增长。
const SHA_CHUNK: usize = 1024 * 1024;

/// 对已在内存中的字节算 SHA-256。转换主链路用 [`crate::pipeline::LoadedBoard`]
/// 单次 read 后调用本函数，摘要与解析从此共享同一份字节快照。
pub fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

/// 流式计算文件字节的 SHA-256。与路径无关：同一内容在不同路径得到同一摘要。
///
/// 用 `File::read` 循环而非 `BufReader`/`read_to_end`，峰值额外内存恒为 1 MiB；
/// 大 BRD / exportJson 也不会为了算摘要整份载入内存。仅用于“只要命名、不解析”
/// 的调用点与测试；转换主链路必须复用已读入的字节，见 [`crate::pipeline::LoadedBoard`]。
pub fn sha256_file(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; SHA_CHUNK];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}

/// 摘要的小写十六进制前缀，长度按 hex 字符计（1..=64）。
/// 分层截位从同一摘要取前缀，保证文件名后缀与 board id 永远一致。
pub fn hex_prefix(digest: &[u8; 32], hex_len: usize) -> String {
    let mut out = String::with_capacity(hex_len.min(64));
    for byte in digest {
        for nibble in [byte >> 4, byte & 0x0f] {
            if out.len() >= hex_len {
                return out;
            }
            out.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
        }
    }
    out
}

/// FNV-1a 64 位摘要。固定种子、无依赖，跨进程与跨平台稳定。
pub fn fnv1a_64(bytes: impl AsRef<[u8]>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes.as_ref() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
pub(crate) mod test_support {
    /// 测试内可复现的伪随机源（PCG 风格 LCG，与历史 4 处内联实现同式）。
    /// 只用于生成测试输入，不参与任何产品决策或产物字节。
    pub struct Lcg(pub u64);

    impl Lcg {
        pub fn next_raw(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0
        }

        /// `[0, 1)` 均匀浮点，与旧实现同为 `(raw >> 11) / 2^53`。
        pub fn next_unit(&mut self) -> f64 {
            ((self.next_raw() >> 11) as f64) / ((1u64 << 53) as f64)
        }

        pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + self.next_unit() * (hi - lo)
        }

        /// 取低位 u16 对，供 span/字段组合的穷举断言使用。
        pub fn next_u16_pair(&mut self) -> (usize, usize) {
            let raw = self.next_raw();
            ((raw >> 32) as u16 as usize, raw as u16 as usize)
        }

        /// 旧 `field_reader` 内联闭包使用的移位口径。
        pub fn next_index33(&mut self) -> usize {
            (self.next_raw() >> 33) as usize
        }

        /// 取高 32 位，历史上分别当 u32 与 i32 使用。
        pub fn next_high32(&mut self) -> u32 {
            (self.next_raw() >> 32) as u32
        }
    }

    #[test]
    fn sha256_bytes_matches_streaming_result() {
        use super::{hex_prefix, sha256_bytes, sha256_file};
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("silkbom-sha-bytes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("bytes.brd");
        let mut f = std::fs::File::create(&path).expect("create");
        f.write_all(&vec![0x5a; 1024 * 1024 + 7]).expect("write");
        drop(f);
        let bytes = std::fs::read(&path).expect("read");
        let streamed = sha256_file(&path).expect("stream");
        assert_eq!(sha256_bytes(&bytes), streamed);
        assert_eq!(hex_prefix(&sha256_bytes(b"abc"), 8), "ba7816bf");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_file_matches_known_vectors_and_is_path_independent() {
        use super::{hex_prefix, sha256_file};
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("silkbom-sha256-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let a = dir.join("a.brd");
        let b = dir.join("b.brd");
        // "abc" 的 SHA-256 是标准向量：ba7816bf8f01cfea…
        std::fs::write(&a, b"abc").expect("write a");
        std::fs::copy(&a, &b).expect("copy b");
        let da = sha256_file(&a).expect("hash a");
        assert_eq!(
            sha256_file(&b).expect("hash b"),
            da,
            "content hash must not depend on path"
        );
        assert_eq!(hex_prefix(&da, 8), "ba7816bf");
        assert_eq!(hex_prefix(&da, 16), "ba7816bf8f01cfea");
        assert_eq!(hex_prefix(&da, 64).len(), 64);

        // 跨 1 MiB 块边界：内容不同则摘要不同。
        let big = dir.join("big.brd");
        let mut f = std::fs::File::create(&big).expect("create big");
        f.write_all(&vec![0x5a; 1024 * 1024 + 7])
            .expect("write big");
        drop(f);
        assert_ne!(sha256_file(&big).expect("hash big"), da);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fnv1a_is_stable_and_ordered() {
        use super::fnv1a_64;
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a_64(b"a.brd"), fnv1a_64(b"b.brd"));
        // 同一输入重复调用结果一致（产物命名的核心契约）。
        assert_eq!(fnv1a_64(b"board.brd"), fnv1a_64(b"board.brd"));
    }
}

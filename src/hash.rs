//! 哈希工具：明确区分「稳定短码」与「内存索引 / 测试伪随机」三类用途。
//!
//! 产品代码里真正常驻的哈希分两种，不要互相替换：
//! - [`fnv1a_64`]：无随机种子、跨进程跨平台稳定，用于产物文件名等需要
//!   长期一致性的短码。当前唯一消费者是 [`crate::artifact`]（取低 32 位）。
//! - 容器哈希：`ahash` 的 `AHashMap/AHashSet`（解析热路径，进程内随机种子）
//!   与 `std::HashMap/HashSet`（普通内存索引）。它们只在进程内做查找，
//!   值不写进 IR / 产物，因此**不应**改用 FNV——那会丢掉 ahash 的整数键
//!   性能，也不会带来跨进程稳定性收益。`BTreeMap` 是有序容器，不属于哈希。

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
    fn fnv1a_is_stable_and_ordered() {
        use super::fnv1a_64;
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a_64(b"a.brd"), fnv1a_64(b"b.brd"));
        // 同一输入重复调用结果一致（产物命名的核心契约）。
        assert_eq!(fnv1a_64(b"board.brd"), fnv1a_64(b"board.brd"));
    }
}

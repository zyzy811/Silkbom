//! 产品版本单一真值：CLI/GUI、exe VERSIONINFO 与 GUI About 都从这里取值。
//!
//! Cargo 在编译期注入 workspace 版本；无需运行时读取 exe 资源，也不依赖平台 API。

/// Silkbom 产品版本（`MAJOR.MINOR.PATCH`）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_matches_cargo_metadata() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}

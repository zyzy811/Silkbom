//! Language-neutral log-level abbreviations shared by every port.
//!
//! The core owns the diagnostic vocabulary (`log::Level`) but no locale
//! state. Ports render that vocabulary for humans; the compact tags here are
//! fixed technical symbols (like [`crate::pipeline::Stage::as_str`]), not
//! translated strings. Keeping one mapping means the GUI panel and CLI text
//! mode show the same tags, while the JSONL log protocol keeps the full
//! `level.as_str()` values unchanged.

use std::time::{SystemTime, UNIX_EPOCH};

use log::Level;

/// Three-letter, fixed-width tag for a log level (`DEB` / `INF` / `WRN` /
/// `ERR`). Trace and Off map to `TRC` and `OFF` so every variant is covered.
pub const fn abbrev(level: Level) -> &'static str {
    match level {
        Level::Error => "ERR",
        Level::Warn => "WRN",
        Level::Info => "INF",
        Level::Debug => "DEB",
        Level::Trace => "TRC",
    }
}

/// 本地时区的 `HH:MM:SS.mmm`。millis 由 `SystemTime` 取模，时分秒走 libc
/// `localtime_s`（Windows）/ `localtime_r`（Unix），避免引入时间库。
/// GUI 与 CLI 文本日志共用同一时间戳口径。
pub fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let millis = now.subsec_millis();
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        #[cfg(windows)]
        libc::localtime_s(&mut tm, &secs);
        #[cfg(not(windows))]
        libc::localtime_r(&secs, &mut tm);
    }
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        tm.tm_hour, tm.tm_min, tm.tm_sec, millis
    )
}

/// 人类可读日志的统一前缀：`[时间] [级别] [来源] : 正文`。
/// JSONL 协议不使用此函数，仍保留完整级别名与结构化字段。
pub fn human_line(level: Level, source: &str, message: &str) -> String {
    format!(
        "[{}] [{}] [{}] : {}",
        timestamp(),
        abbrev(level),
        source,
        message
    )
}

#[cfg(test)]
mod tests {
    use super::{abbrev, human_line, timestamp};
    use log::Level;

    #[test]
    fn timestamp_is_local_hms_with_milliseconds() {
        let stamp = timestamp();
        let bytes = stamp.as_bytes();
        assert_eq!(bytes.len(), 12);
        assert_eq!(bytes[2], b':');
        assert_eq!(bytes[5], b':');
        assert_eq!(bytes[8], b'.');
        assert!(bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 2 | 5 | 8) || b.is_ascii_digit()));
    }

    #[test]
    fn human_line_orders_time_level_source_message() {
        let line = human_line(Level::Info, "silkbom_cli", "[parse] start");
        let rest = line.strip_prefix('[').expect("time field");
        let (_, rest) = rest.split_once("] [INF] [silkbom_cli] : ").expect("prefix");
        assert_eq!(rest, "[parse] start");
    }

    #[test]
    fn every_level_has_a_fixed_width_tag() {
        for (level, expected) in [
            (Level::Error, "ERR"),
            (Level::Warn, "WRN"),
            (Level::Info, "INF"),
            (Level::Debug, "DEB"),
            (Level::Trace, "TRC"),
        ] {
            assert_eq!(abbrev(level), expected);
            assert_eq!(abbrev(level).len(), 3);
        }
    }
}

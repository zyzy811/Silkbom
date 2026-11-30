//! GUI 全局异常捕捉。
//!
//! Windows 子系统构建没有控制台，panic 默认只写 stderr，用户看不到任何提示。
//! 这里安装一个全局 hook 把 panic 文本留在进程内；主窗口每帧取一次，
//! 通过弹窗显示具体异常与位置。`catch` 用于包住 eframe 的 App 回调，
//! 避免一次 UI panic 直接让整个窗口消失。

use std::any::Any;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};

static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);
static HOOK: Once = Once::new();
static PANIC_SEQ: AtomicU64 = AtomicU64::new(0);

/// 安装一次全局 hook；重复调用不会覆盖后续日志 hook。
pub fn install() {
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let detail = format_panic(info);
            if let Ok(mut slot) = LAST_PANIC.lock() {
                *slot = Some(detail);
            }
            PANIC_SEQ.fetch_add(1, Ordering::Relaxed);
            previous(info);
        }));
    });
}

/// 取走尚未展示的 panic；同一条异常只弹一次。
pub fn take() -> Option<String> {
    LAST_PANIC.lock().ok()?.take()
}

/// 自上次检查以来是否发生过 panic（供测试与去重使用）。
pub fn count() -> u64 {
    PANIC_SEQ.load(Ordering::Relaxed)
}

/// 捕获一次 unwind；调用方负责在 `None` 时展示 panic 弹窗。
pub fn catch<T>(f: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(f)).ok()
}

fn format_panic(info: &PanicHookInfo<'_>) -> String {
    let message = payload_text(info.payload());
    let location = info
        .location()
        .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
        .unwrap_or_else(|| "unknown location".to_owned());
    let mut detail = format!("{message}\n{location}");
    if std::env::var_os("RUST_BACKTRACE").is_some() {
        detail.push('\n');
        detail.push_str(&std::backtrace::Backtrace::force_capture().to_string());
    }
    detail
}

fn payload_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic payload".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_returns_value_without_panic() {
        assert_eq!(catch(|| 2 + 2), Some(4));
    }

    #[test]
    fn payload_text_accepts_str_and_string() {
        assert_eq!(payload_text(&"boom"), "boom");
        assert_eq!(&payload_text(&"owned".to_owned()), "owned");
        assert_eq!(payload_text(&42u32), "unknown panic payload");
    }
}

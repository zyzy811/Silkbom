//! 任务取消令牌：不进队列，走 `Arc<AtomicBool>` 共享标志。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// 可克隆的取消标志。`cancel()` 后所有克隆立即观察到取消。
#[derive(Debug, Clone)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new(initial: bool) -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(initial)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// 生成可传给 `Pipeline::new` 的 `'static` 闭包，捕获 Arc 克隆。
    pub fn as_closure(&self) -> impl Fn() -> bool + 'static {
        let flag = Arc::clone(&self.flag);
        move || flag.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_is_visible_through_all_clones_and_closure() {
        let token = CancelToken::new(false);
        let clone = token.clone();
        let cancel = token.as_closure();
        assert!(!token.is_cancelled());
        assert!(!cancel());
        clone.cancel();
        assert!(token.is_cancelled());
        assert!(cancel());
    }

    #[test]
    fn preset_cancel_stays_cancelled() {
        let token = CancelToken::new(true);
        assert!(token.is_cancelled());
        assert!(token.as_closure()());
    }
}

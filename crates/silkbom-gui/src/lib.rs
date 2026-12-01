//! GUI 端口的框架无关层。
//!
//! `main.rs` 之后改为消费本库；集成测试通过 `silkbom_gui::core` 导入任务层，
//! 因此任务层放在 lib target 而不是 bin target。

pub mod app;
pub mod color_picker;
pub mod core;
pub mod i18n;
pub mod log_i18n;
pub mod panic;
pub mod settings;
pub mod theme;
pub mod updater;
pub mod widgets;

// 编译期嵌入 `locales/{zh-CN,en}.yml`；缺键回退英文，核心不参与查找。
rust_i18n::i18n!("locales", fallback = "en");

/// Window/taskbar icon decoded from the same ICO embedded into the Windows exe.
pub fn app_icon() -> egui::IconData {
    const ICO: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/ibom/ibom.ico"
    ));
    let image = image::load_from_memory_with_format(ICO, image::ImageFormat::Ico)
        .expect("decode embedded GUI icon")
        .to_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_icon_is_square_rgba() {
        let icon = super::app_icon();
        assert_eq!(icon.width, icon.height);
        assert_eq!(
            icon.rgba.len(),
            (icon.width as usize) * (icon.height as usize) * 4
        );
    }
}

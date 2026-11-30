//! GUI 文案翻译入口。
//!
//! 核心只传结构化参数，翻译只发生在本端口；日志正文固定英文，不查本表。
//! 枚举的 `key()` 返回稳定 key，`label()` 调 [`tr`] 取当前语言文案。

/// 简体中文 locale 标识，与 `locales/zh-CN.yml` 同名。
pub const ZH_CN: &str = "zh-CN";
/// 英文 locale 标识，也是字典缺键时的 fallback。
pub const EN: &str = "en";

/// 切换全局语言；由 `SilkbomApp::new` 按持久化设置调用一次，之后随设置页切换。
pub fn set_locale(locale: &str) {
    rust_i18n::set_locale(locale);
}

/// 取当前语言的文案。`key` 必须是字典中的稳定 key，不传原文。
pub fn tr(key: &str) -> String {
    rust_i18n::t!(key).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_locales_translate_the_same_key_set() {
        let keys = [
            "common.unknown",
            "common.apply",
            "app.convert_all",
            "page.select_brd",
            "nav.settings",
            "settings.field.locale",
            "settings.locale.en",
            "accent.custom",
        ];
        for key in keys {
            for locale in [ZH_CN, EN] {
                let text = rust_i18n::t!(key, locale = locale).to_string();
                assert!(!text.is_empty() && text != key, "{locale}/{key} missing");
            }
        }
    }

    #[test]
    fn dynamic_key_respects_explicit_locale() {
        let key = "common.unknown";
        assert_eq!(rust_i18n::t!(key, locale = ZH_CN).to_string(), "未知");
        assert_eq!(rust_i18n::t!(key, locale = EN).to_string(), "Unknown");
    }

    #[test]
    fn variables_are_interpolated_in_both_locales() {
        for locale in [ZH_CN, EN] {
            let text =
                rust_i18n::t!("app.done_elapsed", locale = locale, elapsed = "26ms").to_string();
            assert!(text.contains("26ms"), "{locale}: {text}");
            assert!(!text.contains("%{"), "{locale}: {text}");

            let text = rust_i18n::t!(
                "common.logs_truncated",
                locale = locale,
                shown = 50,
                total = 100
            )
            .to_string();
            assert!(
                text.contains("50") && text.contains("100"),
                "{locale}: {text}"
            );
            assert!(!text.contains("%{"), "{locale}: {text}");
        }
    }

    #[test]
    fn every_enum_label_key_exists_in_both_locales() {
        use crate::settings::{
            BomView, BomViewMode, CanvasDir, GuiField, HtmlLanguage, HtmlSection, HtmlTheme,
            LayerView, LocaleChoice, Pin1Highlight, SettingsGroup, ThemeChoice,
        };
        use crate::theme::AccentChoice;

        let mut keys: Vec<&str> = Vec::new();
        keys.extend(LocaleChoice::ALL.map(LocaleChoice::label_key));
        keys.extend(ThemeChoice::ALL.map(ThemeChoice::label_key));
        keys.extend(Pin1Highlight::ALL.map(Pin1Highlight::label_key));
        keys.extend(BomView::ALL.map(BomView::label_key));
        keys.extend(BomViewMode::ALL.map(BomViewMode::label_key));
        keys.extend(CanvasDir::ALL.map(CanvasDir::label_key));
        keys.extend(LayerView::ALL.map(LayerView::label_key));
        keys.extend(SettingsGroup::ALL.map(SettingsGroup::label_key));
        keys.extend(HtmlSection::ALL.map(HtmlSection::label_key));
        keys.extend(HtmlTheme::ALL.map(HtmlTheme::label_key));
        keys.extend(HtmlLanguage::ALL.map(HtmlLanguage::label_key));
        keys.extend(GuiField::ALL.map(GuiField::label_key));
        keys.extend([
            "settings.tree.basic",
            "settings.tree.fabrication",
            "settings.tree.silkscreen",
        ]);
        keys.extend(AccentChoice::ALL.map(AccentChoice::label_key));
        // Custom 携带颜色值，不能放进 ALL；单独锁住它的字典 key。
        keys.push("accent.custom");

        for key in keys {
            for locale in [ZH_CN, EN] {
                let text = rust_i18n::t!(key, locale = locale).to_string();
                assert!(!text.is_empty() && text != key, "{locale}/{key} missing");
            }
        }
    }
}

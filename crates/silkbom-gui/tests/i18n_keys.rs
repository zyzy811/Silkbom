//! 字典门禁：源码里所有 `t!`/`tr!` 字面 key 与枚举 `label_key()` 必须在两份
//! locale 里都有非空译文。动态 key 无法被 `cargo i18n` 提取，这里补上防线。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use silkbom_gui::settings::{
    BomMode, BomView, BomViewMode, CanvasDir, GuiField, HtmlLanguage, HtmlSection, HtmlTheme,
    LayerView, LocaleChoice, Pin1Highlight, SettingsGroup, ThemeChoice,
};
use silkbom_gui::theme::AccentChoice;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// 提取 `t!("key"` / `tr("key"` 中的字面 key，不解析任意表达式。
fn literal_keys(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for marker in ["t!(\"", "tr(\""] {
        let mut rest = text;
        while let Some(index) = rest.find(marker) {
            // `format!("` 也包含 `t!("`，不能把普通格式串当字典 key。
            let boundary_ok = index == 0
                || !rest[..index]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '!');
            let after = &rest[index + marker.len()..];
            if let Some(end) = after.find('"') {
                if boundary_ok {
                    keys.insert(after[..end].to_owned());
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
    }
    keys
}

fn locale_keys(path: &Path) -> BTreeSet<String> {
    fs::read_to_string(path)
        .expect("read locale file")
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, _)| key.trim() != "_version")
        .map(|(key, value)| {
            assert!(
                value.trim().starts_with('"') && value.trim().ends_with('"'),
                "{}: {key} must use a quoted value",
                path.display()
            );
            key.trim().to_owned()
        })
        .collect()
}

#[test]
fn every_used_key_has_translations_in_both_locales() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    let mut used = BTreeSet::new();
    for path in files {
        used.extend(literal_keys(
            &fs::read_to_string(&path).expect("read source"),
        ));
    }

    let enum_keys: [&[&str]; 15] = [
        &LocaleChoice::ALL.map(LocaleChoice::label_key),
        &ThemeChoice::ALL.map(ThemeChoice::label_key),
        &HtmlTheme::ALL.map(HtmlTheme::label_key),
        &HtmlLanguage::ALL.map(HtmlLanguage::label_key),
        &Pin1Highlight::ALL.map(Pin1Highlight::label_key),
        &BomView::ALL.map(BomView::label_key),
        &BomViewMode::ALL.map(BomViewMode::label_key),
        &CanvasDir::ALL.map(CanvasDir::label_key),
        &BomMode::ALL.map(BomMode::label_key),
        &LayerView::ALL.map(LayerView::label_key),
        &SettingsGroup::ALL.map(SettingsGroup::label_key),
        &HtmlSection::ALL.map(HtmlSection::label_key),
        &GuiField::ALL.map(GuiField::label_key),
        &AccentChoice::ALL.map(AccentChoice::label_key),
        &["accent.custom", "nav.home", "nav.html", "nav.settings"],
    ];
    for keys in enum_keys {
        used.extend(keys.iter().map(|key| (*key).to_owned()));
    }

    let zh = locale_keys(&root.join("locales/zh-CN.yml"));
    let en = locale_keys(&root.join("locales/en.yml"));
    assert_eq!(zh, en, "locale files must define the same key set");

    let missing: BTreeSet<String> = used.difference(&zh).cloned().collect();
    assert!(
        missing.is_empty(),
        "keys missing from dictionaries: {missing:?}"
    );
    assert!(
        !used.is_empty(),
        "extractor found no keys; check the markers"
    );
}

#[test]
fn locale_placeholders_use_interpolation_syntax() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["zh-CN.yml", "en.yml"] {
        let path = root.join("locales").join(name);
        let text = fs::read_to_string(&path).expect("read locale");
        for (line_no, line) in text.lines().enumerate() {
            let mut rest = line;
            while let Some(index) = rest.find('{') {
                assert!(
                    index > 0 && rest.as_bytes()[index - 1] == b'%',
                    "{}:{} bare placeholder (rust-i18n needs '%{{name}}'): {line}",
                    path.display(),
                    line_no + 1
                );
                rest = &rest[index + 1..];
            }
        }
    }
}

#[test]
fn path_default_labels_stay_short() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let zh = fs::read_to_string(root.join("locales/zh-CN.yml")).expect("zh locale");
    let en = fs::read_to_string(root.join("locales/en.yml")).expect("en locale");
    for (text, builtin, auto) in [(&zh, "内置模板", "自动"), (&en, "Built-in", "Auto")] {
        assert!(
            text.contains(&format!("common.builtin_template: \"{builtin}\"")),
            "built-in template label drifted"
        );
        assert!(
            text.contains(&format!("common.auto_output_dir: \"{auto}\"")),
            "auto output label drifted"
        );
    }
}

#[test]
fn output_unit_auto_label_stays_short() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let zh = fs::read_to_string(root.join("locales/zh-CN.yml")).expect("zh locale");
    let en = fs::read_to_string(root.join("locales/en.yml")).expect("en locale");
    for (text, auto) in [(&zh, "自动"), (&en, "Auto")] {
        assert!(
            text.contains(&format!("app.unit_auto: \"{auto}\"")),
            "output unit auto label drifted"
        );
    }
}

#[test]
fn appearance_field_labels_stay_short() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let zh = fs::read_to_string(root.join("locales/zh-CN.yml")).expect("zh locale");
    let en = fs::read_to_string(root.join("locales/en.yml")).expect("en locale");
    for (text, accent, locale) in [(&zh, "主题色", "语言"), (&en, "Theme color", "Language")] {
        assert!(
            text.contains(&format!("settings.field.accent: \"{accent}\"")),
            "accent field label drifted"
        );
        assert!(
            text.contains(&format!("settings.field.locale: \"{locale}\"")),
            "locale field label drifted"
        );
    }
}

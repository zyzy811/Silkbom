//! 静态门禁：视觉常量只能出现在 theme/tokens.rs。
//!
//! 页面代码写 `Color32::from_rgb(...)` / `corner_radius(8.0)` / `.size(14.0)`
//! 会让「圆角字号统一规划」逐步失效；本测试在 CI 里直接证伪这类回归。

use std::fs;
use std::path::{Path, PathBuf};

use silkbom_gui::settings::{GuiField, HtmlSection};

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

fn numeric_size_call(text: &str) -> bool {
    let needle = ".size(";
    let mut rest = text;
    while let Some(index) = rest.find(needle) {
        let after = &rest[index + needle.len()..];
        if after
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
        {
            return true;
        }
        rest = after;
    }
    false
}

#[test]
fn visual_literals_only_live_in_token_module() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);

    let mut violations = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&src).expect("path under src");
        // color_picker.rs 是专用绘制模块：Color32 在这里是输入/输出类型，
        // 不是硬编码视觉常量；所有尺寸与圆角仍取本模块常量或 theme 令牌。
        if rel.starts_with("theme") || rel == Path::new("color_picker.rs") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read source");
        for pattern in [
            "Color32::",
            "corner_radius(",
            "from_hex(",
            "AccentChoice::Blue",
        ] {
            if text.contains(pattern) {
                violations.push(format!("{} contains {pattern}", rel.display()));
            }
        }
        if numeric_size_call(&text) {
            violations.push(format!("{} contains numeric .size(N)", rel.display()));
        }
    }
    assert!(
        violations.is_empty(),
        "visual literals outside theme/:\n{}",
        violations.join("\n")
    );
}

#[test]
fn all_pages_share_one_card_and_button_style() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    for path in files {
        let text = fs::read_to_string(&path).expect("read source");
        // egui 原生按钮绕过 elegance 的 Small/Large 字号与圆角令牌：三页统一用 Button。
        for banned in ["small_button(", "ui.button("] {
            assert!(
                !text.contains(banned),
                "{} uses raw egui button {banned}",
                path.display()
            );
        }
    }
    // 页面文件里每张卡片都必须有标题；字段行统一由 app::render_fields 的带标题卡片承载。
    let pages = fs::read_to_string(root.join("src/ui/pages.rs")).expect("page source");
    let cards = pages.matches("Card::new()").count();
    let headings = pages.matches(".heading(").count();
    assert!(
        cards == headings,
        "pages.rs: {cards} cards but {headings} headings; untitled card breaks the shared rule"
    );
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    assert!(
        app.contains("elegance::Card::new()\n            .heading(heading.to_owned())"),
        "shared field rows must use the titled card renderer"
    );
}

#[test]
fn token_module_defines_the_agreed_scale() {
    let tokens =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/theme/tokens.rs"))
            .expect("read tokens.rs");
    for name in [
        "RADIUS_MD",
        "RADIUS_LG",
        "FONT_BODY",
        "FONT_SMALL",
        "SPACE_4",
        "pub fn install",
        "pub fn contrast",
        "pub mod icon",
    ] {
        assert!(tokens.contains(name), "tokens.rs missing {name}");
    }
}

#[test]
fn primary_button_stays_unique_on_home() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pages = fs::read_to_string(root.join("src/ui/pages.rs")).expect("page source");
    // 首页只有一个实心主按钮（开始转换）；次级动作走 outline，不显式 accent。
    assert_eq!(
        pages.matches(".accent(Accent::Blue)").count(),
        1,
        "home must keep exactly one solid primary button"
    );
    // 添加按钮必须描边，避免首页出现多个实心蓝焦点。
    {
        let call = "Button::icon(icon::PICK_FILES, tr(\"page.select_brd\"))";
        let start = pages.find(call).expect("button call exists");
        let window = &pages[start..start + 280];
        assert!(window.contains(".outline()"), "{call} must be outlined");
    }
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    for call in [
        "tr(\"common.select_dir\")",
        "tr(\"common.apply\")",
        "tr(\"common.open_html\")",
        "tr(\"common.open_dir\")",
    ] {
        let start = app.find(call).expect("button call exists");
        let window = &app[start..start + 280];
        assert!(
            window.contains(".outline()"),
            "{call} button must be outlined"
        );
    }
}

#[test]
fn every_outline_button_has_pressed_feedback_and_no_copy_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // elegance outline 的 pressed/hover 差仅 alpha 20→30（约 4%），用户感知不到点击；
    // 每个描边按钮都必须在 add 之后补一次按下淡底反馈，不能只改队列那几个。
    for rel in ["src/app.rs", "src/ui/pages.rs"] {
        let text = fs::read_to_string(root.join(rel)).expect("source");
        let outlines = text.matches(".outline()").count();
        let feedbacks = text.matches("outline_press_feedback(").count();
        assert_eq!(
            outlines, feedbacks,
            "{rel}: {outlines} outline buttons but {feedbacks} pressed feedback calls"
        );
    }
    // 「打开目录」已覆盖定位输出的场景，复制路径是冗余动作，不应回到队列。
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    assert!(
        !app.contains("tr(\"common.copy_path\")"),
        "copy-path button must stay removed"
    );
    for locale in ["zh-CN.yml", "en.yml"] {
        let text = fs::read_to_string(root.join("locales").join(locale)).expect("locale");
        assert!(
            !text.contains("common.copy_path:"),
            "{locale} still defines copy_path"
        );
    }
}

#[test]
fn conversion_action_uses_one_centered_slot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pages = fs::read_to_string(root.join("src/ui/pages.rs")).expect("page source");
    assert!(
        pages.contains("CONVERT_ACTION_SLOT_WIDTH"),
        "conversion action must use the shared centered slot width"
    );
    assert!(
        pages.contains("tr(\"page.stop\")"),
        "running state needs an explicit stop label"
    );
    assert!(
        !pages.contains("Button::icon(icon::CANCEL, tr(\"common.cancel\"))"),
        "the mutually exclusive disabled cancel button must stay removed"
    );
    let start = pages
        .find("Button::icon(icon::START")
        .expect("start button exists");
    assert!(
        pages[start..start + 320].contains(".min_width(slot)"),
        "start and stop must share the same fixed width"
    );
}

#[test]
fn rotation_slider_uses_centered_row_slot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    assert!(
        app.contains("SLIDER_ROW_HEIGHT"),
        "rotation slider must use the shared 15px row token"
    );
    assert!(
        app.contains("Rect::from_center_size"),
        "rotation slider must be placed on the field row center line"
    );
}

#[test]
fn sliders_do_not_change_values_on_mouse_wheel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in ["src/app.rs", "src/color_picker.rs"] {
        let source = fs::read_to_string(root.join(rel)).expect(rel);
        assert!(
            !source.contains("wheel_steps("),
            "{rel} must not wire mouse wheel to slider values"
        );
    }
}

#[test]
fn every_slider_overrides_grab_with_horizontal_resize_cursor() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    // elegance Slider 悬停设 Grab/Grabbing；Windows 的 winit 把二者映射为
    // IDC_SIZEALL（四向十字箭头），与「只能水平调值」的语义不符。每个 slider
    // 必须在 add 之后覆盖为左右箭头，否则会退回十字光标。
    let sliders = app.matches("elegance::Slider::new(").count();
    let overrides = app
        .matches(".on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal)")
        .count();
    assert!(sliders > 0, "no sliders found — test has drifted");
    assert_eq!(
        sliders, overrides,
        "{sliders} sliders but {overrides} cursor overrides; every slider must show ↔"
    );
    assert!(
        !app.contains("CursorIcon::Move") && !app.contains("CursorIcon::Crosshair"),
        "four-way/crosshair cursor contradicts a horizontal slider"
    );
}

#[test]
fn text_layout_uses_the_shared_measure_helper() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // 只允许 widgets.rs 作为字体测量入口；其它模块直接用 glyph_width 估算
    // 会在字形未加载时拿到 0，触发器宽度退化成常量并让文本溢出边框。
    let src = fs::read_dir(root.join("src"))
        .expect("read src")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("rs"));
    for path in src {
        let rel = path.strip_prefix(root).expect("strip root");
        if rel == Path::new("src/widgets.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("read source");
        // 忽略文档注释，只查真正的调用行。
        let called = source.lines().any(|line| {
            let line = line.trim_start();
            !line.starts_with("//") && line.contains("glyph_width(")
        });
        assert!(
            !called,
            "{} must call widgets::measure_text instead of estimating glyph widths",
            rel.display()
        );
    }
    let widgets = fs::read_to_string(root.join("src/widgets.rs")).expect("widgets.rs");
    assert!(
        widgets.contains("pub fn measure_text"),
        "widgets.rs must export the shared text measurement helper"
    );
}

#[test]
fn layer_master_switches_live_in_parent_headers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    assert!(
        app.contains("CollapsingState::load_with_default_open"),
        "fabrication/silkscreen parents need a custom header with a master switch"
    );
    assert!(
        app.contains("fn master_layer_tree_ui(")
            && app.contains("GuiField::HtmlShowFabrication,")
            && app.contains("GuiField::HtmlShowSilkscreen,"),
        "both master switches must be wired to the parent header"
    );
    assert!(
        !app.contains("layer_switch_ui(GuiField::HtmlShowFabrication")
            && !app.contains("layer_switch_ui(GuiField::HtmlShowSilkscreen"),
        "master switches must not be repeated as child rows"
    );
}

#[test]
fn highlight_interactions_are_flat_rows_in_the_interaction_section() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = fs::read_to_string(root.join("src/app.rs")).expect("app source");
    assert!(
        !app.contains("html-layer-highlight") && !app.contains("settings.tree.highlight"),
        "the highlight layer tree must be removed"
    );
    assert!(
        app.contains("&mut self.settings.highlight_pin1")
            && app.contains("Pin1Highlight::ALL.map(|c| (c, c.label()))"),
        "pin 1 highlight is an enum and needs an inline select"
    );
    assert!(
        app.contains(
            "GuiField::HtmlHighlightRowOnClick => &mut self.settings.highlight_row_on_click"
        ),
        "click highlight is a bool switch mapped in bool_field_mut"
    );
    for field in [
        GuiField::HtmlHighlightPin1,
        GuiField::HtmlHighlightRowOnClick,
    ] {
        assert!(HtmlSection::Interaction.contains(field));
        assert!(!HtmlSection::LayersColors.contains(field));
    }
}

#[test]
fn global_panic_reports_through_a_gui_modal() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let main = fs::read_to_string(root.join("src/main.rs")).expect("main source");
    let panic_mod = fs::read_to_string(root.join("src/panic.rs")).expect("panic source");
    assert!(
        main.contains("gui_panic::install()"),
        "hook must be installed before the event loop"
    );
    assert!(
        main.contains("gui_panic::catch(|| self.inner.ui(ui, frame))")
            && main.contains("gui_panic::catch(|| self.inner.logic(ctx, frame))"),
        "eframe callbacks must be guarded against unwind"
    );
    assert!(
        main.contains("Modal::new(\"runtime-panic\"") && main.contains("app.panic_heading"),
        "panic details must be shown in a modal"
    );
    assert!(
        panic_mod.contains("panic::set_hook") && panic_mod.contains("pub fn take()"),
        "global hook must capture and hand off panic text"
    );
}

#[test]
fn elegance_is_version_pinned() {
    let manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("read Cargo.toml");
    assert!(
        manifest.contains("egui-elegance = \"=0.21.1\""),
        "egui-elegance must be pinned; 0.x has frequent breaking releases"
    );
}

#[test]
fn repository_links_are_shared_by_html_and_gui() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    const GITHUB_URL: &str = "https://github.com/zyzy811/Silkbom";
    const GITEE_URL: &str = "https://gitee.com/zy811/Silkbom";
    let html = fs::read_to_string(root.join("../../assets/ibom/ibom.html")).expect("html source");
    let widgets = fs::read_to_string(root.join("src/ui/about_widgets.rs")).expect("widgets module");
    let pages = fs::read_to_string(root.join("src/ui/pages.rs")).expect("pages source");
    assert!(
        html.contains(&format!(r#"href="{GITHUB_URL}""#))
            && html.contains("id=\"about-self-badge\""),
        "HTML Silkbom badge must link to the project repository"
    );
    assert!(
        widgets.contains(&format!(r#"REPO_URL: &str = "{GITHUB_URL}""#))
            && widgets.contains(&format!(r#"GITEE_REPO_URL: &str = "{GITEE_URL}""#)),
        "GUI must point at both repositories"
    );
    assert!(
        pages.contains("Button::image_and_text(")
            && pages.contains("about_widgets::Repo::Gitee")
            && pages.contains("about_widgets::Repo::GitHub"),
        "About card must render both repository buttons with the shared style"
    );
    assert!(
        pages.contains("inline_select(") && !pages.contains("egui::ComboBox"),
        "About card must use the shared inline select style"
    );
}

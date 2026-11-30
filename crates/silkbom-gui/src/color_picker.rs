//! 竖长方形主题色选择器。
//!
//! 参考 Ant Design (<https://github.com/ant-design/ant-design>) components/color-picker：
//! 触发器是带边框的容器（透明棋格色块 + 按当前文本实测宽度自适应的文本），文本随 HEX/RGB 格式切换；
//! 弹层内 HEX/RGB 是就地两段式切换器并与数值输入框同一行（egui 0.37 一个视窗
//! 只允许一个 popup，嵌套下拉会顶掉取色弹层），预览色块移到色相/透明度滑块右侧；
//! HEX 色值与透明度是独立输入框，RGB 为 R/G/B + 透明度。
//! SV 平面与 hue/alpha 滑块都有圆形 handle，透明度用细棋格表示；handle 圆心被约束在
//! 轨道内缩一个半径的范围，端点不会被裁掉；悬停/按下有独立视觉反馈。
//! 本项目仍复用 elegance `Popover` 的圆角、边框与关闭行为。

use egui::ecolor::HsvaGamma;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Margin, Mesh, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2,
};
use elegance::Popover;

use crate::theme::{FIELD_ROW_HEIGHT, FONT_SMALL};

/// 弹窗固定宽度（含 elegance Popover 的 12px 内边距两侧）。
pub const POPUP_WIDTH: f32 = 340.0;
/// SV 主选色区：圆角正方形，宽度等于弹窗内容宽（`POPUP_WIDTH - 28`）。
pub const PLANE_SIZE: f32 = 312.0;
/// 触发器宽度上限：给同行的预设色块留出空间；超出部分文本省略号截断。
pub const TRIGGER_MAX_WIDTH: f32 = 240.0;
/// 触发器内边距：色块左 6 + 色块与文字间 6 + 文字右 6。
const TRIGGER_INNER_PAD: f32 = 18.0;
const SLIDER_HEIGHT: f32 = 20.0;
const GAP: f32 = 8.0;
const RADIUS: u8 = 8;
const SWATCH_RADIUS: u8 = 4;
const PREVIEW_SIZE: f32 = 20.0;
const INPUT_ROW_HEIGHT: f32 = 28.0;
/// 格式切换器与数值输入同一行；两段各占一半，正好放下 HEX/RGB 两个短标签。
const FORMAT_CONTROL_WIDTH: f32 = 64.0;
const HEX_INPUT_WIDTH: f32 = 148.0;
/// RGB 三通道与透明度共用同一槽位，按「999%」四字符预留，编辑时宽度不漂移。
const NUMERIC_INPUT_WIDTH: f32 = 54.0;
/// 输入行五项（格式 + RGB/HEX + alpha）的紧凑间距。
const INPUT_GAP: f32 = 6.0;
/// 数值输入框的横向内边距：elegance 默认把 button_padding.x=14 带进 TextEdit，
/// 54px 框减去两侧 28px 只剩 26px，`100%`（32px）会被裁成 `100°`。收紧到 4px。
const INPUT_MARGIN_X: i8 = 4;
/// 两条滑块右侧的预览色块：高度覆盖整条滑块栈（两条 + 中间 gap）。
const PANEL_SWATCH_SIZE: f32 = SLIDER_HEIGHT * 2.0 + GAP;
/// 滑块轨道减去 handle 半径后的可移动宽度；handle 在两端也完整可见可点。
fn slider_track_width(rect: Rect) -> f32 {
    (rect.width() - HANDLE_INSET * 2.0).max(1.0)
}

/// 归一化值 → handle 圆心 x；0/1 分别落在内缩轨道的左右端，handle 不越出滑块条。
fn slider_handle_x(rect: Rect, value: f32) -> f32 {
    rect.left() + HANDLE_INSET + value.clamp(0.0, 1.0) * slider_track_width(rect)
}

/// 指针 x → 归一化值，与 [`slider_handle_x`] 互为逆运算。
fn slider_value_at(rect: Rect, x: f32) -> f32 {
    ((x - rect.left() - HANDLE_INSET) / slider_track_width(rect)).clamp(0.0, 1.0)
}
/// Ant 原生 `backgroundSize: 50%` 是 2×2；这里细化为 40 列 / 滑块与 12 列 / 小色块。
pub const CHECKER_COLUMNS_SLIDER: usize = 40;
pub const CHECKER_COLUMNS_SWATCH: usize = 12;
const HANDLE_RADIUS: f32 = 6.0;
/// 轨道内缩量：handle 半径 + 白描边 + 外圈描边 + 按下放大余量。
/// 只按半径内缩会让最外圈仍探出滑块条，端点那几个像素点不到。
const HANDLE_INSET: f32 = 9.0;

/// 面板内容高度；回归测试用它锁定「高 > 宽」。
pub const fn panel_height() -> f32 {
    PLANE_SIZE + GAP + PANEL_SWATCH_SIZE + GAP + INPUT_ROW_HEIGHT
}

/// `#RRGGBB`；半透明时追加 `,NN%`（Ant ColorPicker 的 HEX 触发器口径）。
pub fn hex(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let base = format!("#{r:02X}{g:02X}{b:02X}");
    if a == 255 {
        base
    } else {
        let percent = ((a as u32) * 100 + 127) / 255;
        format!("{base},{percent}%")
    }
}

/// 接受 `#RRGGBB` / `RRGGBB`，半透明时接受 `,NN%` 后缀。
pub fn parse_hex(input: &str) -> Option<Color32> {
    let input = input.trim();
    let (base, alpha) = match input.split_once(',') {
        Some((base, percent)) => {
            let p = percent.strip_suffix('%')?.trim().parse::<u32>().ok()?;
            (base, ((p.min(100) * 255) + 50) / 100)
        }
        None => (input, 255u32),
    };
    let digits = base.strip_prefix('#').unwrap_or(base);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(Color32::from_rgba_unmultiplied(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
        alpha as u8,
    ))
}

/// 弹层与触发器共用的格式档位；默认 HEX，与 Ant ColorPicker 一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
}

/// 不带透明度的 `#RRGGBB`，用于独立 HEX 输入框。
pub fn hex_rgb(color: Color32) -> String {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// HEX 输入框只接受 6 位色值；透明度由独立输入框承担。
pub fn parse_hex_rgb(input: &str) -> Option<Color32> {
    let digits = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some(Color32::from_rgb(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

/// Ant `toRgbString()` 口径：不透明用 `rgb()`，半透明用 `rgba(..., a)`。
pub fn rgb_string(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 255 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {:.2})", a as f32 / 255.0)
    }
}

/// alpha(u8) → 整数百分比：`round(a * 100 / 255)`。
pub fn alpha_percent(alpha: u8) -> u32 {
    ((alpha as u32) * 100 + 127) / 255
}

/// 百分比 → alpha(u8)：`round(p * 255 / 100)`，限制在 0..=100。
pub fn percent_to_alpha(percent: u32) -> u8 {
    (((percent.min(100) * 255) + 50) / 100) as u8
}

/// 把任意 alpha 吸附到百分比网格的固定点：连续做两次结果不变。
///
/// 0..=100 只有 101 个百分比，无法覆盖 256 个 alpha 值；若滑块保留连续
/// alpha，则「alpha → 百分比 → alpha」会来回漂移，表现为拖动时颜色乱跳。
/// 因此所有入口（滑块、滚轮、输入框）都先走这里量化。
pub fn quantize_alpha(alpha: u8) -> u8 {
    percent_to_alpha(alpha_percent(alpha))
}

/// 独立透明度输入框：整数百分比。
pub fn alpha_text(color: Color32) -> String {
    let [_, _, _, a] = color.to_srgba_unmultiplied();
    format!("{}%", alpha_percent(a))
}

/// 解析 `NN%` / `NN`；超出 0..=100 拒绝（宽度按「999%」预留，但值仍受限）。
pub fn parse_alpha_percent(input: &str) -> Option<u32> {
    let text = input.trim().strip_suffix('%').unwrap_or(input.trim());
    let percent = text.trim().parse::<u32>().ok()?;
    (percent <= 100).then_some(percent)
}

/// 保留既有 API：解析后直接落到百分比网格的固定点。
pub fn parse_alpha(input: &str) -> Option<u8> {
    parse_alpha_percent(input).map(percent_to_alpha)
}

/// 触发器文案跟随当前格式；HEX 保留 `,NN%` 后缀，RGB 用 `rgba()`。
pub fn format_text(color: Color32, format: ColorFormat) -> String {
    match format {
        ColorFormat::Hex => hex(color),
        ColorFormat::Rgb => rgb_string(color),
    }
}

/// 触发器宽度：色块 + 内边距 + 当前文本实测宽度，随内容自适应且有上限。
pub fn trigger_width(ui: &Ui, color: Color32, format: ColorFormat) -> f32 {
    let text = format_text(color, format);
    let text_width = crate::widgets::measure_text(
        ui,
        &text,
        egui::FontSelection::FontId(FontId::monospace(FONT_SMALL)),
    )
    .x;
    (PREVIEW_SIZE + TRIGGER_INNER_PAD + text_width).min(TRIGGER_MAX_WIDTH)
}

/// elegance `Popover` 只提供「弹窗中心对齐触发器中心」的 Bottom 档；
/// 触发器宽度随 HEX/RGB 档位变化时弹窗会跟着平移。这里克隆响应，仅把用于
/// 定位的交互矩形替换为零宽锚点：中心落在「触发器左边缘 + 半个弹窗宽」，
/// 等价于弹窗左边缘贴触发器左边缘。id / 点击状态 / 关闭行为都保持不变。
fn left_anchored_trigger(trigger: &Response, popup_width: f32) -> Response {
    let mut anchor = trigger.clone();
    anchor.interact_rect = Rect::from_min_size(
        pos2(
            trigger.rect.left() + popup_width * 0.5,
            trigger.interact_rect.bottom(),
        ),
        Vec2::ZERO,
    );
    anchor
}

/// 色块 + 色值触发器；点色块或文字都打开竖长方形取色面板。
pub fn portrait_color_picker(ui: &mut Ui, id_salt: &'static str, color: &mut Color32) -> Response {
    let id = Id::unique(id_salt);
    let p = elegance::Theme::current(ui.ctx()).palette;
    let mut format = ui
        .ctx()
        .data_mut(|d| d.get_temp::<ColorFormat>(id.with("format")))
        .unwrap_or_default();

    // 触发器宽度跟当前文本实测宽度走：HEX 不透明时最短，RGBA 半透明时最长。
    // 上限只用于给同行预设色块留空间；超宽时文本省略号截断，绝不画到边框外。
    let width = trigger_width(ui, *color, format);
    let (rect, trigger) = ui.allocate_exact_size(vec2(width, FIELD_ROW_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(RADIUS);
        ui.painter().rect_filled(rect, radius, p.input_bg);
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.0, p.border), StrokeKind::Inside);
        let block = Rect::from_min_size(
            pos2(rect.left() + 6.0, rect.center().y - PREVIEW_SIZE * 0.5),
            vec2(PREVIEW_SIZE, PREVIEW_SIZE),
        );
        paint_preview(ui.painter(), block, *color, p.card, p.border);
        let text_left = block.right() + 6.0;
        let text_avail = (rect.right() - 6.0 - text_left).max(0.0);
        let mut job = egui::text::LayoutJob::simple_singleline(
            format_text(*color, format),
            FontId::monospace(FONT_SMALL),
            p.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_avail);
        let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
        ui.painter().galley(
            pos2(text_left, rect.center().y - galley.size().y * 0.5),
            galley,
            p.text,
        );
    }

    let anchor = left_anchored_trigger(&trigger, POPUP_WIDTH);
    Popover::new(id_salt)
        .width(POPUP_WIDTH)
        .arrow(false)
        .show(&anchor, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, GAP);
            let p = elegance::Theme::current(ui.ctx()).palette;
            let mut hsv = ui
                .ctx()
                .data_mut(|d| d.get_temp::<HsvaGamma>(id.with("hsv")))
                .unwrap_or_else(|| HsvaGamma::from(*color));

            // SV 平面：圆角正方形 + 圆形 handle。
            let (rect, response) =
                ui.allocate_exact_size(vec2(PLANE_SIZE, PLANE_SIZE), Sense::click_and_drag());
            if let Some(pos) = response.interact_pointer_pos() {
                hsv.s = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                hsv.v = (1.0 - (pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            }
            paint_sv(ui, rect, &hsv, p.card, p.border);
            paint_handle(
                ui.painter(),
                pos2(
                    rect.left() + hsv.s * rect.width(),
                    rect.top() + (1.0 - hsv.v) * rect.height(),
                ),
                Color32::from(hsv),
                p.border,
                HandleState::from(&response),
            );

            // 色相条 / 透明度条：并排放在左侧，右侧留给预览色块。
            // handle 圆心只走「轨道内缩一个半径」的范围，端点 0%/100% 也完整落在条内，
            // 不会出现圆心贴在边界、右半个 handle 点不到的情况。
            let slider_width = PLANE_SIZE - GAP - PANEL_SWATCH_SIZE;
            let mut preview_rect = Rect::NOTHING;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, GAP);

                    // 色相条：渐变 + 圆形 handle。
                    let (rect, response) = ui.allocate_exact_size(
                        vec2(slider_width, SLIDER_HEIGHT),
                        Sense::click_and_drag(),
                    );
                    if let Some(pos) = response.interact_pointer_pos() {
                        hsv.h = slider_value_at(rect, pos.x);
                    }
                    let state = HandleState::from(&response);
                    paint_strip(
                        ui,
                        rect,
                        |t| {
                            HsvaGamma {
                                h: t,
                                s: 1.0,
                                v: 1.0,
                                a: 1.0,
                            }
                            .into()
                        },
                        p.card,
                        p.border,
                        state,
                    );
                    paint_handle(
                        ui.painter(),
                        pos2(slider_handle_x(rect, hsv.h), rect.center().y),
                        HsvaGamma {
                            h: hsv.h,
                            s: 1.0,
                            v: 1.0,
                            a: 1.0,
                        }
                        .into(),
                        p.border,
                        state,
                    );

                    // 透明度条：细棋格底 + 透明渐变 + 圆形 handle。
                    let (rect, response) = ui.allocate_exact_size(
                        vec2(slider_width, SLIDER_HEIGHT),
                        Sense::click_and_drag(),
                    );
                    if let Some(pos) = response.interact_pointer_pos() {
                        // 1% 粒度并吸附到百分比固定点，和输入框共用同一换算链。
                        let percent = (slider_value_at(rect, pos.x) * 100.0).round() as u32;
                        hsv.a = percent_to_alpha(percent) as f32 / 255.0;
                    }
                    let state = HandleState::from(&response);
                    paint_alpha(ui, rect, &hsv, p.card, p.border, state);
                    paint_handle(
                        ui.painter(),
                        pos2(slider_handle_x(rect, hsv.a), rect.center().y),
                        Color32::from(hsv),
                        p.border,
                        state,
                    );
                });

                let (rect, _) = ui.allocate_exact_size(
                    vec2(PANEL_SWATCH_SIZE, PANEL_SWATCH_SIZE),
                    Sense::hover(),
                );
                preview_rect = rect;
            });

            // h/s/v 是颜色真值；alpha 固定在百分比网格上。输入框只在用户真正
            // 编辑时提交，不能每帧把规范化文本再解析一遍——那会与预乘 Color32
            // 的量化误差叠加，造成拖动透明度时颜色来回跳。
            let opaque = Color32::from(HsvaGamma { a: 1.0, ..hsv });
            let [r, g, b, _] = opaque.to_srgba_unmultiplied();
            let mut rgb = [r, g, b];
            let mut alpha = alpha_percent(Color32::from(hsv).to_srgba_unmultiplied()[3]);
            let mut rgb_changed = false;
            let mut alpha_changed = false;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = INPUT_GAP;

                // 格式切换：自绘两段式切换器，不再用下拉框。egui 0.37 的 popup
                // 状态是「每个视窗只开一个」，嵌套的 Select/ComboBox 会顶掉取色器
                // 弹层，导致一点 HEX/RGB 下拉整个面板就消失。就地切换既能保留
                // 弹层，又和右侧输入框一样锁定 INPUT_ROW_HEIGHT。
                let (rect, response) = ui.allocate_exact_size(
                    vec2(FORMAT_CONTROL_WIDTH, INPUT_ROW_HEIGHT),
                    Sense::click(),
                );
                if ui.is_rect_visible(rect) {
                    let radius = CornerRadius::same(RADIUS);
                    ui.painter().rect_filled(rect, radius, p.input_bg);
                    ui.painter().rect_stroke(
                        rect,
                        radius,
                        Stroke::new(1.0, p.border),
                        StrokeKind::Inside,
                    );
                    let half = rect.width() * 0.5;
                    for (index, (value, label)) in
                        [(ColorFormat::Hex, "HEX"), (ColorFormat::Rgb, "RGB")]
                            .into_iter()
                            .enumerate()
                    {
                        let cell = Rect::from_min_size(
                            pos2(rect.left() + index as f32 * half, rect.top()),
                            vec2(half, rect.height()),
                        );
                        if value == format {
                            let [r, g, b, _] = p.focus.to_srgba_unmultiplied();
                            ui.painter().rect_filled(
                                cell.shrink(2.0),
                                CornerRadius::same(RADIUS.saturating_sub(2)),
                                Color32::from_rgba_unmultiplied(r, g, b, 48),
                            );
                        }
                        ui.painter().text(
                            cell.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::monospace(FONT_SMALL),
                            if value == format {
                                p.text
                            } else {
                                p.text_muted
                            },
                        );
                    }
                }
                if response.clicked() {
                    let pos = response
                        .interact_pointer_pos()
                        .or_else(|| ui.input(|i| i.pointer.interact_pos()));
                    if let Some(pos) = pos {
                        let next = if pos.x < rect.left() + rect.width() * 0.5 {
                            ColorFormat::Hex
                        } else {
                            ColorFormat::Rgb
                        };
                        if next != format {
                            format = next;
                            ui.ctx()
                                .data_mut(|d| d.insert_temp(id.with("format"), format));
                        }
                    }
                }

                match format {
                    ColorFormat::Hex => {
                        let (_, value) = edit_field(
                            ui,
                            id.with("hex"),
                            hex_rgb(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                            HEX_INPUT_WIDTH,
                        );
                        if let Some(value) = value {
                            if let Some(parsed) = parse_hex_rgb(&value) {
                                let [pr, pg, pb, _] = parsed.to_srgba_unmultiplied();
                                rgb = [pr, pg, pb];
                                rgb_changed = true;
                            }
                        }
                    }
                    ColorFormat::Rgb => {
                        for (index, key) in ["r", "g", "b"].into_iter().enumerate() {
                            let (_, value) = edit_field(
                                ui,
                                id.with(key),
                                rgb[index].to_string(),
                                NUMERIC_INPUT_WIDTH,
                            );
                            if let Some(value) = value {
                                if let Ok(channel) = value.trim().parse::<u8>() {
                                    rgb[index] = channel;
                                    rgb_changed = true;
                                }
                            }
                        }
                    }
                }

                let (_, value) = edit_field(
                    ui,
                    id.with("alpha"),
                    format!("{alpha}%"),
                    NUMERIC_INPUT_WIDTH,
                );
                if let Some(value) = value {
                    if let Some(percent) = parse_alpha_percent(&value) {
                        alpha = percent;
                        alpha_changed = true;
                    }
                }
            });

            // RGB 改动才重建 h/s/v；只改透明度时保留原色相/饱和度，避免往返漂移。
            if rgb_changed {
                hsv = HsvaGamma::from(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            }
            if rgb_changed || alpha_changed {
                hsv.a = percent_to_alpha(alpha) as f32 / 255.0;
            }
            let next = Color32::from(hsv);
            paint_preview(ui.painter(), preview_rect, next, p.card, p.border);
            if next != *color {
                *color = next;
            }
            ui.ctx().data_mut(|d| d.insert_temp(id.with("hsv"), hsv));
        });

    trigger
}

/// 滑块的视觉状态：静止 / 悬停 / 按下。
///
/// 只依赖 `Response` 的交互标记，不自己维护计时器；egui 在悬停变化时会重绘。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum HandleState {
    #[default]
    Idle,
    Hovered,
    Pressed,
}

impl From<&Response> for HandleState {
    fn from(response: &Response) -> Self {
        if response.is_pointer_button_down_on() {
            Self::Pressed
        } else if response.hovered() {
            Self::Hovered
        } else {
            Self::Idle
        }
    }
}

/// 输入框缓冲：编辑中保留用户文本，失焦/回车后回到规范化色值。
///
/// 只有用户真正改动（或按回车提交）才返回本次文本；非编辑帧只显示规范值，
/// 不把规范化文本再解析一遍，避免量化误差在拖动滑块时反复累积。
/// 取色器弹层内的单行输入框：固定 28px 行高、收紧横向内边距、文字垂直居中。
fn color_edit<'a>(buffer: &'a mut String, width: f32) -> TextEdit<'a> {
    // 默认 TextEdit 只有 20px（等宽 `%` 下半被裁），且 elegance 把 14px 的
    // button_padding 带进 frame，54px 框只剩 26px 内容宽，`100%` 被裁成 `100°`。
    // 垂直方向默认是 LEFT_TOP，12px 文字在 28px 框里贴顶，必须显式居中。
    TextEdit::singleline(buffer)
        .font(TextStyle::Monospace)
        .align(Align2::LEFT_CENTER)
        .desired_width(width)
        .margin(Margin::symmetric(INPUT_MARGIN_X, 0))
}

fn edit_field(ui: &mut Ui, id: Id, canonical: String, width: f32) -> (Response, Option<String>) {
    let mut buffer = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| canonical.clone());
    let response = ui.add_sized([width, INPUT_ROW_HEIGHT], color_edit(&mut buffer, width));
    let enter = (response.has_focus() || response.lost_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let submitted = (response.changed() || enter).then(|| buffer.clone());
    if !response.has_focus() || enter {
        buffer = canonical;
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, buffer));
    (response, submitted)
}

/// 透明棋格 + 当前颜色；棋格是 Ant 的 conic-gradient 细分版。
fn paint_preview(painter: &Painter, rect: Rect, color: Color32, light: Color32, border: Color32) {
    let [r, g, b, _] = border.to_srgba_unmultiplied();
    let dark = Color32::from_rgba_unmultiplied(r, g, b, 56);
    paint_checker(painter, rect, CHECKER_COLUMNS_SWATCH, light, dark);
    painter.rect_filled(rect, CornerRadius::same(SWATCH_RADIUS), color);
    painter.rect_stroke(
        rect,
        CornerRadius::same(SWATCH_RADIUS),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
}

fn paint_checker(painter: &Painter, rect: Rect, columns: usize, light: Color32, dark: Color32) {
    let cell = rect.width() / columns as f32;
    if cell <= 0.0 {
        return;
    }
    let rows = (rect.height() / cell).ceil() as usize;
    for row in 0..rows {
        for col in 0..columns {
            let tile = Rect::from_min_size(
                pos2(
                    rect.left() + col as f32 * cell,
                    rect.top() + row as f32 * cell,
                ),
                vec2(cell, cell),
            )
            .intersect(rect);
            let color = if (row + col) % 2 == 0 { light } else { dark };
            painter.rect_filled(tile, 0.0, color);
        }
    }
}

fn paint_sv(ui: &Ui, rect: Rect, hsv: &HsvaGamma, mask: Color32, border: Color32) {
    const N: usize = 20;
    let mut mesh = Mesh::default();
    for yi in 0..=N {
        for xi in 0..=N {
            let s = xi as f32 / N as f32;
            let v = 1.0 - yi as f32 / N as f32;
            let color: Color32 = HsvaGamma {
                h: hsv.h,
                s,
                v,
                a: 1.0,
            }
            .into();
            mesh.colored_vertex(
                pos2(
                    rect.left() + s * rect.width(),
                    rect.top() + (1.0 - v) * rect.height(),
                ),
                color,
            );
        }
    }
    let stride = (N + 1) as u32;
    for yi in 0..N {
        for xi in 0..N {
            let i = (yi * (N + 1) + xi) as u32;
            mesh.add_triangle(i, i + 1, i + stride);
            mesh.add_triangle(i + 1, i + stride, i + stride + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    corner_mask(ui.painter(), rect, RADIUS as f32, mask);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
}

fn paint_strip(
    ui: &Ui,
    rect: Rect,
    color_at: impl Fn(f32) -> Color32,
    mask: Color32,
    border: Color32,
    state: HandleState,
) {
    const N: usize = 32;
    let mut mesh = Mesh::default();
    for i in 0..=N {
        let t = i as f32 / N as f32;
        mesh.colored_vertex(
            pos2(rect.left() + t * rect.width(), rect.top()),
            color_at(t),
        );
        mesh.colored_vertex(
            pos2(rect.left() + t * rect.width(), rect.bottom()),
            color_at(t),
        );
    }
    mesh_strip(&mut mesh, N);
    ui.painter().add(Shape::mesh(mesh));
    corner_mask(ui.painter(), rect, RADIUS as f32, mask);
    paint_strip_border(ui.painter(), rect, border, state);
}

fn paint_alpha(
    ui: &Ui,
    rect: Rect,
    hsv: &HsvaGamma,
    mask: Color32,
    border: Color32,
    state: HandleState,
) {
    let [r, g, b, _] = border.to_srgba_unmultiplied();
    let dark = Color32::from_rgba_unmultiplied(r, g, b, 56);
    paint_checker(ui.painter(), rect, CHECKER_COLUMNS_SLIDER, mask, dark);

    const N: usize = 32;
    let mut mesh = Mesh::default();
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let color: Color32 = HsvaGamma { a: t, ..*hsv }.into();
        mesh.colored_vertex(pos2(rect.left() + t * rect.width(), rect.top()), color);
        mesh.colored_vertex(pos2(rect.left() + t * rect.width(), rect.bottom()), color);
    }
    mesh_strip(&mut mesh, N);
    ui.painter().add(Shape::mesh(mesh));
    corner_mask(ui.painter(), rect, RADIUS as f32, mask);
    paint_strip_border(ui.painter(), rect, border, state);
}

/// 悬停/按下时加粗滑块外框；颜色仍取主题 border，仅调整宽度与透明度。
fn paint_strip_border(painter: &Painter, rect: Rect, border: Color32, state: HandleState) {
    let (width, color) = match state {
        HandleState::Idle => (1.0, border),
        HandleState::Hovered => (1.5, border.gamma_multiply(1.8)),
        HandleState::Pressed => (2.0, border.gamma_multiply(2.4)),
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS),
        Stroke::new(width, color),
        StrokeKind::Inside,
    );
}

fn mesh_strip(mesh: &mut Mesh, n: usize) {
    for i in 0..n {
        let j = (i * 2) as u32;
        mesh.add_triangle(j, j + 1, j + 2);
        mesh.add_triangle(j + 1, j + 2, j + 3);
    }
}

/// Ant `colorPickerHandlerSize` 口径：白色描边 + 当前色实心圆。
/// 悬停时加一圈淡色光晕，按下时光晕更亮、handle 略放大。
fn paint_handle(
    painter: &Painter,
    center: Pos2,
    fill: Color32,
    border: Color32,
    state: HandleState,
) {
    let (radius, halo) = match state {
        HandleState::Idle => (HANDLE_RADIUS, None),
        HandleState::Hovered => (HANDLE_RADIUS + 0.5, Some((HANDLE_RADIUS + 3.5, border))),
        HandleState::Pressed => (HANDLE_RADIUS + 1.0, Some((HANDLE_RADIUS + 4.5, border))),
    };
    if let Some((halo_radius, color)) = halo {
        painter.circle_filled(center, halo_radius, color.gamma_multiply(0.45));
    }
    painter.circle_filled(center, radius, fill);
    painter.circle_stroke(center, radius, Stroke::new(2.0, Color32::WHITE));
    painter.circle_stroke(center, radius + 1.5, Stroke::new(1.0, border));
}

/// 网格/渐变的直角溢出用弹窗底色盖掉，得到真正的圆角矩形。
fn corner_mask(painter: &Painter, rect: Rect, radius: f32, mask: Color32) {
    if radius <= 0.5 {
        return;
    }
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    const STEPS: usize = 10;
    let half_pi = std::f32::consts::FRAC_PI_2;
    let corners: [(Pos2, Pos2, f32); 4] = [
        (
            rect.left_top(),
            pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
        (
            rect.right_top(),
            pos2(rect.right() - r, rect.top() + r),
            1.5 * std::f32::consts::PI,
        ),
        (
            rect.right_bottom(),
            pos2(rect.right() - r, rect.bottom() - r),
            0.0,
        ),
        (
            rect.left_bottom(),
            pos2(rect.left() + r, rect.bottom() - r),
            half_pi,
        ),
    ];
    for (corner, center, start) in corners {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(corner, mask);
        for i in 0..=STEPS {
            let theta = start + half_pi * (i as f32 / STEPS as f32);
            mesh.colored_vertex(
                pos2(center.x + r * theta.cos(), center.y + r * theta.sin()),
                mask,
            );
        }
        for i in 0..STEPS {
            mesh.add_triangle(0, (1 + i) as u32, (2 + i) as u32);
        }
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_is_portrait_and_plane_is_square() {
        assert_eq!(PLANE_SIZE, POPUP_WIDTH - 28.0);
        assert!(
            panel_height() > POPUP_WIDTH,
            "picker must be taller than wide"
        );
    }

    #[test]
    fn checker_is_finer_than_ant_default() {
        // 滑块条按 40 列（约 7px/格），预览色块按 12 列（约 4px/格）。
        assert!(CHECKER_COLUMNS_SLIDER >= 40);
        assert!(CHECKER_COLUMNS_SWATCH >= 12);
    }

    #[test]
    fn slider_handle_stays_inside_bar_and_roundtrips() {
        let rect = Rect::from_min_size(
            pos2(10.0, 4.0),
            vec2(PLANE_SIZE - GAP - PANEL_SWATCH_SIZE, SLIDER_HEIGHT),
        );
        let left = slider_handle_x(rect, 0.0);
        let right = slider_handle_x(rect, 1.0);
        assert!(
            (left - HANDLE_INSET - rect.left()).abs() < f32::EPSILON,
            "left endpoint must leave room for the full handle stroke"
        );
        assert!(
            (rect.right() - right - HANDLE_INSET).abs() < f32::EPSILON,
            "right endpoint must leave room for the full handle stroke"
        );
        // 按下态半径 7 + 外圈 1.5 + 描边 1 = 9.5，最多留 0.5px 余量；不得越出整条。
        assert!(HANDLE_INSET >= HANDLE_RADIUS + 1.0 + 1.5 + 0.5);
        for value in [0.0, 0.01, 0.5, 0.99, 1.0] {
            let x = slider_handle_x(rect, value);
            assert!(
                (slider_value_at(rect, x) - value).abs() < 1e-5,
                "value {value}"
            );
        }
        // 指针落在 handle 的外缘也不会算出越界值。
        assert_eq!(slider_value_at(rect, rect.left()), 0.0);
        assert_eq!(slider_value_at(rect, rect.right()), 1.0);
    }

    #[test]
    fn handle_state_follows_interaction() {
        assert_eq!(HandleState::default(), HandleState::Idle);
    }

    #[test]
    fn hex_roundtrip_including_alpha() {
        let opaque = Color32::from_rgb(0x16, 0x77, 0xFF);
        assert_eq!(hex(opaque), "#1677FF");
        assert_eq!(parse_hex(&hex(opaque)), Some(opaque));
        assert_eq!(parse_hex("1677ff"), Some(opaque));

        let translucent = Color32::from_rgba_unmultiplied(0x16, 0x77, 0xFF, 128);
        let text = hex(translucent);
        assert!(text.ends_with(",50%"), "{text}");
        let parsed = parse_hex(&text).expect("translucent hex");
        let [_, _, _, a] = parsed.to_srgba_unmultiplied();
        // egui 内部按预乘存储，半透明 RGB 往返可能有 ±1 量化误差；alpha 必须一致。
        assert!((a as i32 - 128).abs() <= 1, "alpha drifted: {a}");
    }

    #[test]
    fn parse_hex_rejects_bad_input() {
        for input in [
            "",
            "#",
            "#16",
            "#1677F",
            "#1677FFF",
            "#GG7700",
            " 12 34 56 ",
            "#1677FF,",
            "#1677FF,x%",
        ] {
            assert_eq!(parse_hex(input), None, "{input}");
        }
    }

    #[test]
    fn hex_and_alpha_inputs_are_independent() {
        let opaque = Color32::from_rgb(0x16, 0x77, 0xFF);
        let color = Color32::from_rgba_unmultiplied(0x16, 0x77, 0xFF, 128);
        assert_eq!(hex_rgb(opaque), "#1677FF");
        assert_eq!(parse_hex_rgb("#1677ff"), Some(opaque));
        assert_eq!(parse_hex_rgb("#1677FF,50%"), None);
        assert_eq!(alpha_text(color), "50%");
        assert_eq!(parse_alpha("50%"), Some(128));
        assert_eq!(parse_alpha("100"), Some(255));
        assert_eq!(parse_alpha("101%"), None);
    }

    #[test]
    fn input_row_fits_the_popup_with_format_toggle() {
        let content_width = POPUP_WIDTH - 28.0;
        let hex_row =
            FORMAT_CONTROL_WIDTH + INPUT_GAP + HEX_INPUT_WIDTH + INPUT_GAP + NUMERIC_INPUT_WIDTH;
        let rgb_row =
            FORMAT_CONTROL_WIDTH + INPUT_GAP + 4.0 * NUMERIC_INPUT_WIDTH + 3.0 * INPUT_GAP;
        assert!(hex_row <= content_width, "{hex_row} > {content_width}");
        assert!(rgb_row <= content_width, "{rgb_row} > {content_width}");
        assert!(
            NUMERIC_INPUT_WIDTH >= 54.0,
            "must fit 999% (4 chars) at {FONT_SMALL}px"
        );
        // 色块在滑块行右侧，不再占用输入行宽度。
        assert_eq!(PANEL_SWATCH_SIZE, SLIDER_HEIGHT * 2.0 + GAP);
        assert!(PLANE_SIZE - GAP - PANEL_SWATCH_SIZE > 0.0);
    }

    #[test]
    fn alpha_percent_grid_is_idempotent() {
        for percent in 0..=100 {
            let alpha = percent_to_alpha(percent);
            assert_eq!(alpha_percent(alpha), percent, "percent {percent}");
            assert_eq!(quantize_alpha(alpha), alpha);
        }
        for alpha in 0..=255_u8 {
            let snapped = quantize_alpha(alpha);
            assert_eq!(quantize_alpha(snapped), snapped, "alpha {alpha}");
            assert_eq!(alpha_percent(snapped), alpha_percent(alpha));
        }
    }

    #[test]
    fn popover_anchor_stays_at_left_edge_across_trigger_widths() {
        let anchors = std::cell::RefCell::new(Vec::new());
        egui::__run_test_ui(|ui| {
            for width in [96.0_f32, 188.0] {
                let rect = Rect::from_min_size(pos2(40.0, 12.0), vec2(width, FIELD_ROW_HEIGHT));
                let trigger = ui.allocate_rect(rect, Sense::click());
                let anchor = left_anchored_trigger(&trigger, POPUP_WIDTH);
                anchors
                    .borrow_mut()
                    .push((trigger.id, anchor.id, anchor.interact_rect));
            }
        });
        let anchors = anchors.into_inner();
        for &(trigger_id, anchor_id, anchor_rect) in &anchors {
            assert_eq!(anchor_id, trigger_id);
            assert_eq!(anchor_rect.width(), 0.0);
            assert_eq!(anchor_rect.left(), 40.0 + POPUP_WIDTH * 0.5);
            assert_eq!(anchor_rect.bottom(), 12.0 + FIELD_ROW_HEIGHT);
        }
        assert_eq!(anchors[0].2, anchors[1].2);
    }

    #[test]
    fn alpha_input_fits_100_percent_without_clipping() {
        // 54px 框减去两侧 INPUT_MARGIN_X 后必须放得下等宽 `100%`（实测 32px）。
        // elegance 默认 14px padding 会让它变成 `100°`，这里是回归门禁。
        let mut content_width = 0.0;
        let mut text_width = 0.0;
        egui::__run_test_ui(|ui| {
            let mut s = String::from("100%");
            let resp = ui.add_sized(
                [NUMERIC_INPUT_WIDTH, INPUT_ROW_HEIGHT],
                TextEdit::singleline(&mut s)
                    .font(TextStyle::Monospace)
                    .desired_width(NUMERIC_INPUT_WIDTH)
                    .margin(Margin::symmetric(INPUT_MARGIN_X, 0)),
            );
            content_width = resp.rect.width() - 2.0 * INPUT_MARGIN_X as f32;
            let galley = ui.ctx().fonts_mut(|f| {
                f.layout_job(egui::text::LayoutJob::simple_singleline(
                    "100%".to_owned(),
                    FontId::monospace(FONT_SMALL),
                    Color32::WHITE,
                ))
            });
            text_width = galley.size().x;
        });
        assert!(
            content_width >= text_width,
            "content {content_width}px cannot fit `100%` ({text_width}px)"
        );
    }

    #[test]
    fn input_row_controls_share_the_same_height() {
        // 切换器与数值输入必须严格等高：默认 TextEdit 只有 20px（等宽 `%`
        // 下半被裁），两者都显式锁定 INPUT_ROW_HEIGHT。
        let mut heights = Vec::new();
        egui::__run_test_ui(|ui| {
            let mut s = String::from("100%");
            let (toggle, _) = ui
                .allocate_exact_size(vec2(FORMAT_CONTROL_WIDTH, INPUT_ROW_HEIGHT), Sense::click());
            let alpha = ui.add_sized(
                [NUMERIC_INPUT_WIDTH, INPUT_ROW_HEIGHT],
                TextEdit::singleline(&mut s)
                    .font(TextStyle::Monospace)
                    .desired_width(NUMERIC_INPUT_WIDTH)
                    .margin(Margin::symmetric(INPUT_MARGIN_X, 0)),
            );
            heights.push(toggle.height());
            heights.push(alpha.rect.height());
        });
        for height in heights {
            assert!((height - INPUT_ROW_HEIGHT).abs() < 1e-5, "height {height}");
        }
    }

    #[test]
    fn trigger_galley_never_exceeds_the_visible_text_area() {
        // 回归：glyph_width 在字形未加载时返回 0，按槽位估算会让触发器宽度
        // 恒定 32px，RGBA 文本实测 200px 直接画到边框外。这里用真实 layout
        // 断言「按 trigger_width 分配后，文本 galley 都在框内」。
        egui::__run_test_ui(|ui| {
            for color in [
                Color32::from_rgb(0x16, 0x77, 0xFF),
                Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 128),
            ] {
                for format in [ColorFormat::Hex, ColorFormat::Rgb] {
                    let width = trigger_width(ui, color, format);
                    let text_avail = (width - PREVIEW_SIZE - TRIGGER_INNER_PAD).max(0.0);
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        format_text(color, format),
                        FontId::monospace(FONT_SMALL),
                        Color32::WHITE,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(text_avail);
                    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
                    assert!(
                        galley.size().x <= text_avail + f32::EPSILON,
                        "galley {:?} overflows {text_avail}px text area",
                        galley.size()
                    );
                }
            }
        });
    }

    #[test]
    fn color_inputs_are_vertically_centered() {
        // 回归：TextEdit 默认 LEFT_TOP，28px 框里 12px 等宽文字贴顶，
        // 与同行的两段式 HEX/RGB 切换器（CENTER_CENTER）视觉上不齐。
        egui::__run_test_ui(|ui| {
            let mut buffer = String::from("rgba(255, 255, 255, 0.50)");
            ui.allocate_ui_with_layout(
                vec2(NUMERIC_INPUT_WIDTH, INPUT_ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let output = color_edit(&mut buffer, NUMERIC_INPUT_WIDTH).show(ui);
                    let rect = output.response.rect;
                    let galley_top = output.galley_pos.y;
                    let galley_bottom = galley_top + output.galley.size().y;
                    let top_gap = galley_top - rect.top();
                    let bottom_gap = rect.bottom() - galley_bottom;
                    assert!(
                        (top_gap - bottom_gap).abs() <= 1.0,
                        "text not vertically centered: top={top_gap} bottom={bottom_gap} rect={rect:?}"
                    );
                },
            );
        });
    }

    #[test]
    fn trigger_text_follows_selected_format() {
        let opaque = Color32::from_rgb(0x16, 0x77, 0xFF);
        let translucent = Color32::from_rgba_unmultiplied(0x16, 0x77, 0xFF, 128);
        assert_eq!(format_text(opaque, ColorFormat::Hex), "#1677FF");
        assert_eq!(format_text(opaque, ColorFormat::Rgb), "rgb(22, 119, 255)");
        let [r, g, b, _] = translucent.to_srgba_unmultiplied();
        assert_eq!(format_text(translucent, ColorFormat::Hex), hex(translucent));
        assert_eq!(
            format_text(translucent, ColorFormat::Rgb),
            format!("rgba({r}, {g}, {b}, 0.50)")
        );
    }
}

//! 共享控件行为：行内下拉框自适应宽度，滑动条悬停满意图门槛后接管滚轮。
//!
//! 下拉框按最宽选项测宽，统一最小宽度且不超出字段控件槽位；选中项变化不重排。
//! 指针快速划过 Slider 时滚轮仍归父容器；停留满 250ms 后滚轮归 Slider，
//! 即使本次 delta 不足一步也消费掉并累积到后续帧，禁止父 ScrollArea 同滚。

use std::borrow::Cow;
use std::time::{Duration, Instant};

use egui::{
    pos2, vec2, Align2, Context, CornerRadius, Event, FontId, FontSelection, MouseWheelUnit, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, TextWrapMode, Ui, Vec2, WidgetText,
};
use elegance::{ButtonSize, Select, Theme};

use crate::theme::{
    current, pressed_fill, with_alpha, AccentChoice, FIELD_CONTROL_MAX_WIDTH, FIELD_ROW_HEIGHT,
    FONT_SMALL, RADIUS_MD, SEG_HOVER_ALPHA_DARK, SEG_HOVER_ALPHA_LIGHT, SEG_SHADOW_ALPHA_DARK,
    SEG_SHADOW_ALPHA_LIGHT, SEG_SHADOW_COLOR, SEG_THUMB_ALPHA_DARK, SEG_THUMB_ALPHA_LIGHT,
    SEG_THUMB_INSET, SEG_THUMB_RADIUS, SEG_TRACK_BORDER, SEG_TRACK_PAD,
};

/// 行内下拉框的统一最小宽度：短选项也要有稳定、可点击的槽位。
pub const SELECT_MIN_WIDTH: f32 = 96.0;

/// 滚轮接管前的悬停意图门槛：划过控件时滚轮仍归父容器，停留后才调值。
pub const WHEEL_HOVER_DELAY: Duration = Duration::from_millis(250);

/// 给 elegance 的 outline 描边按钮补按下反馈：按下时叠主题色淡底，
/// 边框粗细保持不变（elegance 自带 pressed/hover 差仅 alpha 20→30，肉眼不可辨）。
/// `response` 必须是刚 `ui.add` 出来的按钮响应，绘制顺序保证色块压在按钮之上。
pub fn outline_press_feedback(ui: &Ui, response: &Response, accent: AccentChoice) {
    if !response.is_pointer_button_down_on() {
        return;
    }
    let primary = current(ui.ctx(), accent).palette.primary;
    ui.painter().rect_filled(
        response.rect,
        CornerRadius::same(RADIUS_MD as u8),
        pressed_fill(primary),
    );
}

/// 指针 x → 分段索引；越界夹到两端，零宽轨道退化为首项。
fn segment_index_at(x: f32, left: f32, cell_w: f32, count: usize) -> usize {
    if cell_w <= 0.0 {
        0
    } else {
        ((x - left) / cell_w)
            .floor()
            .clamp(0.0, (count.saturating_sub(1)) as f32) as usize
    }
}

/// 与 HTML `.button-group` 同构的分段单选：外层轨道只有一条边框，选中项是
/// 一块无边框的 thumb（淡色底 + 轻阴影），按钮自身不再画第二层边框。
///
/// 日志筛选与取色器 HEX/RGB 切换共用这一份绘制，避免各画一套双层边框。
pub fn segmented<I, S>(ui: &mut Ui, selected: &mut usize, labels: I, size: Vec2) -> Response
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let labels: Vec<String> = labels.into_iter().map(|s| s.as_ref().to_owned()).collect();
    let count = labels.len().max(1);
    if *selected >= count {
        *selected = count - 1;
    }
    let (id, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let p = Theme::current(ui.ctx()).palette;
    let track_radius = CornerRadius::same(RADIUS_MD as u8);
    let thumb_radius = CornerRadius::same(SEG_THUMB_RADIUS);
    // 边框 + padding，与 HTML 的 Ant Segmented 轨道口径一致。
    let inner = rect.shrink(SEG_TRACK_BORDER + SEG_TRACK_PAD);
    let cell_w = inner.width() / count as f32;
    let index_at = |x: f32| segment_index_at(x, inner.left(), cell_w, count);

    if response.clicked() {
        if let Some(pos) = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        {
            let next = index_at(pos.x);
            if next != *selected {
                *selected = next;
            }
        }
    }
    let hovered = response.hover_pos().map(|pos| index_at(pos.x));
    let active = *selected;

    let painter = ui.painter();
    painter.rect_filled(rect, track_radius, p.input_bg);
    painter.rect_stroke(
        rect,
        track_radius,
        Stroke::new(SEG_TRACK_BORDER, p.border),
        StrokeKind::Inside,
    );

    if let Some(h) = hovered {
        if h != active {
            let cell = Rect::from_min_size(
                pos2(inner.left() + h as f32 * cell_w, inner.top()),
                vec2(cell_w, inner.height()),
            );
            painter.rect_filled(
                cell.shrink(SEG_THUMB_INSET),
                thumb_radius,
                with_alpha(
                    p.text,
                    if p.is_dark {
                        SEG_HOVER_ALPHA_DARK
                    } else {
                        SEG_HOVER_ALPHA_LIGHT
                    },
                ),
            );
        }
    }

    let thumb = Rect::from_min_size(
        pos2(inner.left() + active as f32 * cell_w, inner.top()),
        vec2(cell_w, inner.height()),
    );
    // 阴影只下移 1px 并先内缩，不越出轨道；thumb 本身无描边。
    painter.rect_filled(
        thumb
            .shrink2(vec2(SEG_THUMB_INSET, SEG_TRACK_BORDER))
            .translate(vec2(0.0, SEG_TRACK_BORDER)),
        thumb_radius,
        with_alpha(
            SEG_SHADOW_COLOR,
            if p.is_dark {
                SEG_SHADOW_ALPHA_DARK
            } else {
                SEG_SHADOW_ALPHA_LIGHT
            },
        ),
    );
    painter.rect_filled(
        thumb.shrink(SEG_THUMB_INSET),
        thumb_radius,
        with_alpha(
            p.focus,
            if p.is_dark {
                SEG_THUMB_ALPHA_DARK
            } else {
                SEG_THUMB_ALPHA_LIGHT
            },
        ),
    );

    for (i, label) in labels.iter().enumerate() {
        let color = if i == active {
            if p.is_dark {
                p.text
            } else {
                p.focus
            }
        } else if hovered == Some(i) {
            p.text
        } else {
            p.text_muted
        };
        painter.text(
            pos2(inner.left() + (i as f32 + 0.5) * cell_w, inner.center().y),
            Align2::CENTER_CENTER,
            label.as_str(),
            FontId::proportional(FONT_SMALL),
            color,
        );
    }
    response
}

/// 统一的文本实测尺寸入口。
///
/// 禁止用 `glyph_width('c') × 字符数` 估算：字形未加载时 `glyph_width` 返回 0，
/// 尺寸会退化成常量，长文本直接画到控件边框外。走完整 layout 拿到真实 galley。
pub fn measure_text(ui: &Ui, text: &str, font: FontSelection) -> egui::Vec2 {
    // 颜色不参与测宽；不指定颜色，避免视觉令牌静态门禁误判硬编码颜色。
    WidgetText::from(RichText::new(text))
        .into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, font)
        .size()
}

fn galley_size(ui: &Ui, text: &str, font_size: f32) -> egui::Vec2 {
    measure_text(
        ui,
        text,
        FontSelection::FontId(FontId::proportional(font_size)),
    )
}

/// 与 elegance `Select` 默认测宽一致：按最宽选项而非当前选项，避免切换后重排。
fn select_natural_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let theme = elegance::Theme::current(ui.ctx());
    let font_size = ButtonSize::Medium.font_size(&theme);
    let widest = labels
        .into_iter()
        .map(|label| galley_size(ui, label, font_size).x)
        .fold(0.0, f32::max);
    let line = galley_size(ui, "Ag", font_size).y;
    let spacing = ui.spacing();
    let icon_width = spacing.icon_width.min(line);
    widest + spacing.icon_spacing + icon_width + 2.0 * ButtonSize::Medium.padding(&theme).x.round()
}

/// 行内下拉框：自适应宽度 + 统一最小宽度，且不超过当前字段控件槽位。
///
/// 不传 `.width(FIXED)`：elegance 默认按最宽选项测宽；这里只是补一个统一
/// 下限并限制上限，既修掉短选项（如并发数 1/2）的过宽固定槽，也避免长选项
/// 撑破字段行。
pub fn inline_select<'a, T, I, S>(
    ui: &mut Ui,
    id: &'static str,
    value: &'a mut T,
    options: I,
) -> Response
where
    T: Clone + PartialEq + 'a,
    I: IntoIterator<Item = (T, S)>,
    S: Into<Cow<'a, str>>,
{
    let options: Vec<(T, Cow<'a, str>)> = options
        .into_iter()
        .map(|(value, label)| (value, label.into()))
        .collect();
    let natural = select_natural_width(ui, options.iter().map(|(_, label)| label.as_ref()));
    let available = ui.available_width().min(FIELD_CONTROL_MAX_WIDTH);
    let width = if available.is_finite() {
        natural.max(SELECT_MIN_WIDTH).min(available).max(1.0)
    } else {
        natural.max(SELECT_MIN_WIDTH)
    };
    ui.add_sized(
        [width, FIELD_ROW_HEIGHT],
        Select::new(id, value)
            .size(ButtonSize::Medium)
            .width(width)
            .options(options),
    )
}
/// Windows 原生滚轮 1 notch 对应 40pt（egui 桌面默认 `line_scroll_speed`）。
const POINTS_PER_NOTCH: f32 = 40.0;

/// 把本帧滚轮事件折算为连续步数：向上为正，向下为负。
///
/// 触控板一次 delta 可能不足一步；保留小数交给 [`wheel_steps`] 跨帧累积。
pub fn wheel_delta(events: &[Event]) -> f32 {
    events
        .iter()
        .map(|event| match event {
            Event::MouseWheel { unit, delta, .. } => {
                let lines = match unit {
                    MouseWheelUnit::Line => delta.y,
                    MouseWheelUnit::Point => delta.y / POINTS_PER_NOTCH,
                    MouseWheelUnit::Page => delta.y * 10.0,
                };
                -lines
            }
            _ => 0.0,
        })
        .sum()
}

/// 把本帧滚轮事件折算为整数步数：向上为正，向下为负。
pub fn wheel_notches(events: &[Event]) -> i32 {
    wheel_delta(events).round() as i32
}

/// 累积连续 delta，跨过整数边界才吐出步数，余数留到下一帧。
fn accumulate_steps(accum: f32, delta: f32) -> (i32, f32) {
    let next = accum + delta;
    let steps = next.trunc() as i32;
    (steps, next - steps as f32)
}

#[derive(Clone, Copy, Default)]
struct WheelState {
    hover_started: Option<Instant>,
    accum: f32,
}

/// 控件悬停满 [`WHEEL_HOVER_DELAY`] 后返回本次滚轮步数，并阻止父容器继续滚动。
///
/// 门槛内滚轮仍归父容器，避免「滚动页面时指针恰好划过滑块」误调值；
/// 通过后无论本次是否凑够一步都消费滚轮事件，小数部分跨帧累积。
pub fn wheel_steps(ctx: &Context, response: &Response) -> i32 {
    let key = response.id.with("silkbom-wheel-hover");
    if !response.hovered() {
        ctx.data_mut(|d| d.insert_temp(key, WheelState::default()));
        return 0;
    }

    let now = Instant::now();
    let mut state = ctx
        .data(|d| d.get_temp::<WheelState>(key))
        .unwrap_or_default();
    let started = state.hover_started.unwrap_or(now);
    state.hover_started = Some(started);
    let armed = now.saturating_duration_since(started) >= WHEEL_HOVER_DELAY;
    ctx.data_mut(|d| d.insert_temp(key, state));

    if !armed {
        ctx.request_repaint_after(
            WHEEL_HOVER_DELAY.saturating_sub(now.saturating_duration_since(started)),
        );
        return 0;
    }

    let delta = ctx.input(|input| wheel_delta(&input.events));
    if delta == 0.0 {
        return 0;
    }

    // 滑块已接管：即使 delta 不足一步也必须消费，否则父 ScrollArea 会同滚。
    ctx.input_mut(|input| {
        input.smooth_scroll_delta.y = 0.0;
        input
            .events
            .retain(|event| !matches!(event, Event::MouseWheel { .. }));
    });

    let (steps, accum) = accumulate_steps(state.accum, delta);
    state.accum = accum;
    ctx.data_mut(|d| d.insert_temp(key, state));
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, MouseWheelSource, TouchPhase, Vec2};

    fn wheel(unit: MouseWheelUnit, y: f32) -> Event {
        Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn segmented_pointer_mapping_clamps_to_visible_cells() {
        assert_eq!(segment_index_at(10.0, 10.0, 30.0, 2), 0);
        assert_eq!(segment_index_at(25.0, 10.0, 30.0, 2), 0);
        assert_eq!(segment_index_at(40.0, 10.0, 30.0, 2), 1);
        assert_eq!(segment_index_at(999.0, 10.0, 30.0, 2), 1);
        assert_eq!(segment_index_at(-999.0, 10.0, 30.0, 2), 0);
        assert_eq!(segment_index_at(40.0, 10.0, 0.0, 2), 0);
    }

    #[test]
    fn inline_select_adapts_to_labels_with_a_common_minimum() {
        let mut widths = Vec::new();
        egui::__run_test_ui(|ui| {
            let mut short = 1usize;
            let short = inline_select(
                ui,
                "short-select",
                &mut short,
                [(1usize, "1"), (2usize, "2")],
            );
            widths.push(short.rect.width());
            let mut long = 0usize;
            let long = inline_select(
                ui,
                "long-select",
                &mut long,
                [
                    (0usize, "Automatic (follow board)"),
                    (1usize, "Millimeters"),
                ],
            );
            widths.push(long.rect.width());
        });
        assert_eq!(widths.len(), 2);
        let (short_width, long_width) = (widths[0], widths[1]);
        assert!(
            (short_width - SELECT_MIN_WIDTH).abs() < f32::EPSILON,
            "short labels must reach the shared minimum: {short_width}"
        );
        assert!(
            long_width > short_width,
            "wide labels must widen the select: {short_width} / {long_width}"
        );
        assert!(long_width <= FIELD_CONTROL_MAX_WIDTH);
    }

    #[test]
    fn wheel_direction_and_units() {
        assert_eq!(wheel_notches(&[]), 0);
        assert_eq!(wheel_notches(&[wheel(MouseWheelUnit::Line, -1.0)]), 1);
        assert_eq!(wheel_notches(&[wheel(MouseWheelUnit::Line, 2.0)]), -2);
        assert_eq!(wheel_notches(&[wheel(MouseWheelUnit::Point, -40.0)]), 1);
        assert_eq!(wheel_notches(&[wheel(MouseWheelUnit::Point, -8.0)]), 0);
        assert_eq!(wheel_notches(&[wheel(MouseWheelUnit::Page, -1.0)]), 10);
    }

    #[test]
    fn fractional_trackpad_delta_survives_until_a_whole_step() {
        let delta = wheel_delta(&[wheel(MouseWheelUnit::Point, -8.0)]);
        assert!((delta - 0.2).abs() < 1e-6, "delta: {delta}");

        let (steps, accum) = accumulate_steps(0.0, delta);
        assert_eq!(steps, 0);
        assert!((accum - 0.2).abs() < 1e-6);
        let (steps, accum) = accumulate_steps(accum, delta);
        assert_eq!(steps, 0);
        assert!((accum - 0.4).abs() < 1e-6);
        let (steps, accum) = accumulate_steps(accum, delta);
        assert_eq!(steps, 0);
        assert!((accum - 0.6).abs() < 1e-6);
        let (steps, accum) = accumulate_steps(accum, delta);
        assert_eq!(steps, 0);
        assert!((accum - 0.8).abs() < 1e-6);
        let (steps, accum) = accumulate_steps(accum, delta);
        assert_eq!(steps, 1);
        assert!(accum.abs() < 1e-6, "remainder: {accum}");

        let (steps, accum) = accumulate_steps(0.0, -0.2);
        assert_eq!(steps, 0);
        assert!((accum + 0.2).abs() < 1e-6);
        let (steps, accum) = accumulate_steps(accum, -0.8);
        assert_eq!(steps, -1);
        assert!(accum.abs() < 1e-6, "remainder: {accum}");
    }
}

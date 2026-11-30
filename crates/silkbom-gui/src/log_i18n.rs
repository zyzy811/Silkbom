//! 日志面板的显示层翻译。
//!
//! `LogRecord.message` 始终是英文原文（CLI、`--log-file` JSONL 与测试共用），
//! 这里只把面板/「复制全部日志」看到的文本按当前界面语言改写。
//! 识别规则锁在测试中；无法识别的消息原样返回，避免误译。

use rust_i18n::t;

use crate::i18n::ZH_CN;

/// 按当前界面语言渲染日志正文。
pub fn display_message(message: &str) -> String {
    display_in(message, &*rust_i18n::locale())
}

/// 显式语言版本，供测试与语言切换后的即时重绘使用。
pub fn display_in(message: &str, locale: &str) -> String {
    if locale != ZH_CN {
        return message.to_owned();
    }

    if let Some(rest) = message.strip_prefix("bbox: ") {
        return bbox(rest, locale);
    }
    if let Some(rest) = message.strip_prefix("[W-CONSTRAINT-UNMODELED] ") {
        return constraint_unmodeled(rest, locale);
    }
    if message == "board unit unknown; --unit auto -> mm" {
        return t!("log.unit_unknown", locale = locale).to_string();
    }
    if let Some((stage, elapsed)) = message.split_once(" done ") {
        if !stage.is_empty() && !elapsed.is_empty() {
            return t!(
                "log.stage_done",
                locale = locale,
                stage = stage,
                elapsed = elapsed
            )
            .to_string();
        }
    }
    if let Some(rest) = message.strip_prefix("board: Allegro ") {
        if let Some((version, tail)) = rest.split_once(' ') {
            if let Some((units, divisor)) = tail.split_once('/') {
                return t!(
                    "log.board_info",
                    locale = locale,
                    version = version,
                    units = units,
                    divisor = divisor
                )
                .to_string();
            }
        }
    }
    if let Some(rest) = message.strip_prefix("IBOM unit: auto=") {
        if let Some(unit) = rest.strip_suffix(" (board header)") {
            return t!("log.unit_auto", locale = locale, unit = unit).to_string();
        }
    }
    for (prefix, key) in [
        ("io: ", "log.error_io"),
        ("parse: ", "log.error_parse"),
        ("template: ", "log.error_template"),
    ] {
        if let Some(detail) = message.strip_prefix(prefix) {
            // `t!` 需要字面 key；下面按 key 分派，避免动态 key 的字典门禁缺口。
            return match key {
                "log.error_io" => t!("log.error_io", locale = locale, detail = detail).to_string(),
                "log.error_parse" => {
                    t!("log.error_parse", locale = locale, detail = detail).to_string()
                }
                "log.error_template" => {
                    t!("log.error_template", locale = locale, detail = detail).to_string()
                }
                _ => unreachable!(),
            };
        }
    }
    if let Some(stage) = message.strip_prefix("cancelled at ") {
        return t!("log.error_cancelled", locale = locale, stage = stage).to_string();
    }

    message.to_owned()
}

/// 取标记后紧邻的十进制数字。
fn count_after(text: &str, marker: &str) -> Option<usize> {
    let index = text.find(marker)? + marker.len();
    text[index..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

fn bbox(text: &str, locale: &str) -> String {
    if text == "no footprint geometry" {
        return t!("log.bbox_none", locale = locale).to_string();
    }
    let Some(count) = count_after(text, "PLACE_BOUND ") else {
        return format!("bbox: {text}");
    };
    let mut out = t!("log.bbox_base", locale = locale, count = count).to_string();

    if let Some(count) = count_after(text, "pad envelope ") {
        out.push_str(&t!("log.bbox_envelope", locale = locale, count = count).to_string());
    }
    if let Some(count) = count_after(text, "symbol bounds ") {
        out.push_str(&t!("log.bbox_symbol", locale = locale, count = count).to_string());
    }
    if let Some(count) = count_after(text, "custom pads degraded ") {
        let refs = text
            .find("custom pads degraded ")
            .and_then(|idx| {
                let rest = &text[idx..];
                let open = rest.find('[')? + 1;
                rest[open..].split_once(']').map(|(refs, _)| refs)
            })
            .unwrap_or("");
        out.push_str(
            &t!(
                "log.bbox_degraded",
                locale = locale,
                count = count,
                refs = refs
            )
            .to_string(),
        );
    }
    out
}

fn constraint_unmodeled(text: &str, locale: &str) -> String {
    match (count_after(text, "x1D "), count_after(text, "x2C ")) {
        (Some(x1d), Some(x2c)) => format!(
            "[W-CONSTRAINT-UNMODELED] {}",
            t!(
                "log.constraint_unmodeled",
                locale = locale,
                x1d = x1d,
                x2c = x2c
            )
        ),
        _ => format!("[W-CONSTRAINT-UNMODELED] {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::EN;

    const BBOX: &str = "bbox: PLACE_BOUND 48, pad envelope 6 (click/highlight only)";
    const CONSTRAINT: &str =
        "BRD design rules absent from IBOM: x1D 1, x2C 7 (BoardIR.constraints only)";

    #[test]
    fn english_keeps_canonical_log_text() {
        for message in [
            BBOX,
            CONSTRAINT,
            "parse done 26ms",
            "board: Allegro 17.2 mil/1000",
        ] {
            assert_eq!(display_in(message, EN), message);
        }
    }

    #[test]
    fn chinese_renders_screenshot_warnings() {
        let bbox = display_in(BBOX, ZH_CN);
        assert_eq!(bbox, "bbox：PLACE_BOUND 48，焊盘包络 6（仅影响点击/高亮）");
        assert!(!bbox.contains("%{"), "{bbox}");

        let constraint = display_in(&format!("[W-CONSTRAINT-UNMODELED] {CONSTRAINT}"), ZH_CN);
        assert_eq!(
            constraint,
            "[W-CONSTRAINT-UNMODELED] BRD 设计规则未进入 IBOM：x1D 1，x2C 7（仅存于 BoardIR.constraints）"
        );
        assert!(!constraint.contains("%{"), "{constraint}");
    }

    #[test]
    fn chinese_renders_optional_bbox_clauses() {
        let raw = "bbox: PLACE_BOUND 2, symbol bounds 1 (padless fallback); custom pads degraded 4 [J1(4),+2 more]";
        assert_eq!(
            display_in(raw, ZH_CN),
            "bbox：PLACE_BOUND 2，symbol bounds 1（无焊盘回退）；自定义焊盘降级 4 [J1(4),+2 more]"
        );
        assert_eq!(
            display_in("bbox: no footprint geometry", ZH_CN),
            "bbox：无封装几何"
        );
    }

    #[test]
    fn chinese_renders_runner_debug_lines() {
        for (raw, expected) in [
            ("parse done 26ms", "parse 完成 26ms"),
            ("board: Allegro 17.2 mil/1000", "板：Allegro 17.2 mil/1000"),
            (
                "IBOM unit: auto=mm (board header)",
                "IBOM 单位：auto=mm（板头）",
            ),
            (
                "board unit unknown; --unit auto -> mm",
                "板单位未知；--unit auto -> mm",
            ),
            ("io: missing board.brd", "I/O：missing board.brd"),
            ("parse: bad magic", "解析：bad magic"),
            ("template: missing key", "模板：missing key"),
            ("cancelled at render", "已取消于 render"),
        ] {
            assert_eq!(display_in(raw, ZH_CN), expected, "raw={raw}");
        }
    }

    #[test]
    fn unknown_messages_are_never_rewritten() {
        let raw = "[WRN] [zhangyu.brd] silkbom_gui::runner: unrelated English text";
        assert_eq!(display_in(raw, ZH_CN), raw);
    }
}

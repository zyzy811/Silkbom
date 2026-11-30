//! 编译期模板注释剥离。只由 `build.rs` 与一致性自检单测调用，不进产品二进制。
//!
//! 设计纪律：只删注释，不重写代码。字符串/模板/正则原样保留；许可证头
//! `/*!` 保留；注释内含的 `\r`/`\n` 原样保留以维持行号与 ASI 语义。

/// 剥离 CSS 注释。字符串字面量内的 `/*` 不处理。
pub fn strip_css_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut seg = 0; // 待输出字面片段起点
    let mut quote: Option<u8> = None;

    while i < b.len() {
        match quote {
            Some(q) => {
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 2;
                    continue;
                }
                if b[i] == q {
                    quote = None;
                }
                i += 1;
            }
            None => match b[i] {
                q @ (b'\'' | b'"') => {
                    quote = Some(q);
                    i += 1;
                }
                b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                    if seg < i {
                        out.push_str(&src[seg..i]);
                    }
                    let end = find_block_end(b, i + 2).unwrap_or(b.len());
                    if i + 2 < b.len() && b[i + 2] == b'!' {
                        out.push_str(&src[i..end]); // 许可证头
                    } else {
                        keep_line_breaks(&b[i..end], &mut out);
                    }
                    i = end;
                    seg = i;
                }
                _ => i += 1,
            },
        }
    }
    if seg < b.len() {
        out.push_str(&src[seg..]);
    }
    out
}

/// 剥离 JS 注释。字符串/模板/正则原样保留；许可证头 `/*!` 保留；
/// 行注释保留行尾、块注释保留内部换行，避免改变 ASI 与行号。
pub fn strip_js_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut seg = 0; // 待输出字面片段起点
    let mut prev = Prev::None;

    while i < b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            if seg < i {
                out.push_str(&src[seg..i]);
            }
            let mut j = i + 2;
            while j < b.len() && b[j] != b'\n' {
                j += 1;
            }
            if j > i && b[j - 1] == b'\r' {
                out.push('\r');
            }
            if j < b.len() {
                out.push('\n');
                j += 1;
            }
            i = j;
            seg = i;
            continue;
        }
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            if seg < i {
                out.push_str(&src[seg..i]);
            }
            let end = find_block_end(b, i + 2).unwrap_or(b.len());
            if i + 2 < b.len() && b[i + 2] == b'!' {
                out.push_str(&src[i..end]);
            } else {
                keep_line_breaks(&b[i..end], &mut out);
            }
            i = end;
            seg = i;
            continue;
        }
        match b[i] {
            q @ (b'\'' | b'"') => {
                i = skip_string(b, i, q);
                prev = Prev::Literal;
            }
            b'`' => {
                i = skip_template(b, i);
                prev = Prev::Literal;
            }
            b'/' if prev.regex_allowed() => {
                i = skip_regex(b, i);
                prev = Prev::Literal;
            }
            _ => {
                if is_word_byte(b[i]) {
                    let start = i;
                    while i < b.len() && is_word_byte(b[i]) {
                        i += 1;
                    }
                    prev = Prev::Word(src[start..i].to_string());
                } else {
                    if !b[i].is_ascii_whitespace() {
                        prev = Prev::Punct(b[i]);
                    }
                    i += 1;
                }
            }
        }
    }
    if seg < b.len() {
        out.push_str(&src[seg..]);
    }
    out
}

/// 前一个 token 能否接正则字面量；否则 `/` 是除号。
enum Prev {
    None,
    Word(String),
    Punct(u8),
    Literal,
}

impl Prev {
    fn regex_allowed(&self) -> bool {
        match self {
            Prev::None => true,
            Prev::Literal => false,
            Prev::Word(w) => matches!(
                w.as_str(),
                "return"
                    | "throw"
                    | "case"
                    | "delete"
                    | "void"
                    | "typeof"
                    | "instanceof"
                    | "in"
                    | "of"
                    | "new"
                    | "yield"
                    | "await"
            ),
            Prev::Punct(c) => matches!(
                c,
                b'(' | b','
                    | b'='
                    | b':'
                    | b';'
                    | b'!'
                    | b'?'
                    | b'['
                    | b'{'
                    | b'|'
                    | b'&'
                    | b'+'
                    | b'-'
                    | b'*'
                    | b'%'
                    | b'<'
                    | b'>'
                    | b'^'
                    | b'~'
                    | b'/'
            ),
        }
    }
}

fn is_word_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn skip_string(b: &[u8], mut i: usize, q: u8) -> usize {
    i += 1;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            i += 2;
            continue;
        }
        if b[i] == q {
            return i + 1;
        }
        i += 1;
    }
    i
}

/// 模板字面量整段跳过，不解析 `${}`。本项目 32 个模板片段均无注释，
/// 保守少剥不会破坏代码；将来如需覆盖 `${}` 内注释再扩展。
fn skip_template(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            i += 2;
            continue;
        }
        if b[i] == b'`' {
            return i + 1;
        }
        i += 1;
    }
    i
}

fn skip_regex(b: &[u8], mut i: usize) -> usize {
    i += 1; // 起始 /
    let mut in_class = false;
    while i < b.len() {
        match b[i] {
            b'\\' if i + 1 < b.len() => {
                i += 2;
            }
            b'[' => {
                in_class = true;
                i += 1;
            }
            b']' => {
                in_class = false;
                i += 1;
            }
            b'/' if !in_class => {
                i += 1;
                while i < b.len() && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
                return i;
            }
            b'\n' => return i, // 未闭合则保守停下
            _ => i += 1,
        }
    }
    i
}

/// 返回 `*/` 之后的位置。
fn find_block_end(b: &[u8], start: usize) -> Option<usize> {
    let mut j = start;
    while j + 1 < b.len() {
        if b[j] == b'*' && b[j + 1] == b'/' {
            return Some(j + 2);
        }
        j += 1;
    }
    None
}

fn keep_line_breaks(bytes: &[u8], out: &mut String) {
    for &c in bytes {
        if c == b'\r' || c == b'\n' {
            out.push(c as char);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_css_comments_but_keeps_strings_utf8_and_license() {
        let src = "/* 中文注释 */\r\n:root{--u:'http://a/*b';}\r\n/*! license */\r\na{content:\"/*x*/\";}\r\n";
        let out = strip_css_comments(src);
        assert!(!out.contains("中文注释"), "comment not stripped: {out}");
        assert!(out.contains("--u:'http://a/*b'"), "string corrupted: {out}");
        assert!(
            out.contains("/*! license */"),
            "license header removed: {out}"
        );
        assert!(
            out.contains("content:\"/*x*/\""),
            "string comment corrupted: {out}"
        );
        assert_eq!(
            out.matches("\r\n").count(),
            4,
            "line breaks changed: {out:?}"
        );
    }

    #[test]
    fn strips_js_comments_but_keeps_strings_regex_license_and_asi() {
        let src = concat!(
            "/*! keep license */\n",
            "// 中文注释\n",
            "var re = /^https?:\\/\\//i;\n",
            "var svg = document.createElementNS(\"http://www.w3.org/2000/svg\", \"svg\");\n",
            "var t = `http://a//b`;\n",
            "var a = 1 // trailing\r\n++a;\r\n",
            "/* 多行\r\n   注释 */\n",
            "var u = '中文';\r\n",
        );
        let out = strip_js_comments(src);
        assert!(
            !out.contains("中文注释"),
            "line comment not stripped: {out}"
        );
        assert!(!out.contains("多行"), "block comment not stripped: {out}");
        assert!(out.starts_with("/*! keep license */"), "license removed");
        assert!(out.contains("/^https?:\\/\\//i"), "regex corrupted: {out}");
        assert!(
            out.contains("\"http://www.w3.org/2000/svg\""),
            "URL string corrupted: {out}"
        );
        assert!(out.contains("`http://a//b`"), "template corrupted: {out}");
        assert!(
            out.contains("var a = 1 \r\n++a;"),
            "ASI line break lost: {out:?}"
        );
        assert!(out.contains("var u = '中文';"), "utf8 corrupted: {out}");
    }
}

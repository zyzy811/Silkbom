#!/usr/bin/env python3
"""校验 ibom.js 分片按 template.json / ibom.html 的注入顺序拼接后与基线逐字节一致。

阶段 0/1 的强门禁：切分、占位符顺序或分隔符变化导致的字节漂移都会失败。
阶段 2 有合法行为变化时，确认后运行 --refresh 更新基线哈希。
"""
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
IBOM_DIR = ROOT / "assets" / "ibom"
MANIFEST = IBOM_DIR / "template.json"
HTML = IBOM_DIR / "ibom.html"

# 分片顺序即注入顺序；必须与 HTML 中占位符出现顺序一致。
PARTS = ("ibom-state.js", "ibom-core.js", "ibom-ui.js", "ibom-entry.js")
# 每个分片文件都保留完整的行尾 CRLF（标准文本格式），因此 HTML 中四个
# 占位符必须紧邻、零分隔符；拼接后才能逐字节还原切分前的 ibom.js。
SEPARATOR = b""
# 阶段 2 基线：6 个不可变常量改 const + 12 个虚拟滚动 var 收敛到 ibomState.virtual。
BASELINE_SHA256 = "bd873cb03c9deb173bf2d95a6a821eaf46af67ed782edcc5afed208a8111360e"


def fail(msg: str) -> "NoReturn":
    print(f"FAIL check_ibom_split: {msg}", file=sys.stderr)
    sys.exit(1)


def load() -> tuple[dict[str, str], bytes]:
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    files = manifest.get("files", {})
    html = HTML.read_bytes()
    return files, html


def placeholder_order(files: dict[str, str], html: bytes) -> list[str]:
    """按 HTML 中实际出现顺序返回所有占位符。"""
    return [m.group(0) for m in re.finditer(rb"///[A-Z_]+///", html)]


def check_structure(files: dict[str, str], html: bytes) -> None:
    ph_of = {name: files.get(name) for name in PARTS}
    missing = [name for name, ph in ph_of.items() if not ph]
    if missing:
        fail(f"template.json files 缺少分片映射: {missing}")
    if len(set(ph_of.values())) != len(PARTS):
        fail("分片占位符重复")

    order = placeholder_order(files, html)
    expected = [ph_of[name].encode() for name in PARTS]
    part_phs = [ph for ph in order if ph in expected]
    if part_phs != expected:
        fail(f"HTML 中分片占位符顺序错误: 期望 {expected}, 实际 {part_phs}")

    # 相邻分片占位符之间必须零字节（分片文件自带行尾 CRLF）。
    for i in range(len(expected) - 1):
        left = html.find(expected[i]) + len(expected[i])
        right = html.find(expected[i + 1], left)
        gap = html[left:right]
        if gap != SEPARATOR:
            fail(f"{PARTS[i]} 与 {PARTS[i + 1]} 之间有多余分隔符: {gap!r}")


def joined_parts() -> bytes:
    chunks = []
    for name in PARTS:
        path = IBOM_DIR / name
        if not path.is_file():
            fail(f"缺少分片文件 {path}")
        chunks.append(path.read_bytes())
    return SEPARATOR.join(chunks)


def first_diff(a: bytes, b: bytes) -> str:
    n = min(len(a), len(b))
    for i in range(n):
        if a[i] != b[i]:
            return f"首个差异在字节 {i}: 期望 {a[i]:#x}, 实际 {b[i]:#x}"
    return f"长度不同: 期望 {len(a)}, 实际 {len(b)}"


def main() -> None:
    args = sys.argv[1:]
    files, html = load()

    if "--refresh" in args:
        check_structure(files, html)
        digest = hashlib.sha256(joined_parts()).hexdigest()
        path = Path(__file__)
        text = path.read_text(encoding="utf-8")
        text2 = re.sub(
            r'BASELINE_SHA256 = "[0-9a-f]{64}"',
            f'BASELINE_SHA256 = "{digest}"',
            text,
            count=1,
        )
        if text2 == text:
            fail("未找到 BASELINE_SHA256 常量")
        path.write_text(text2, encoding="utf-8")
        print(f"OK baseline refreshed: {digest}")
        return

    if "--baseline" in args:
        idx = args.index("--baseline")
        if idx + 1 >= len(args):
            fail("--baseline 需要路径参数")
        baseline = Path(args[idx + 1]).read_bytes()
        actual = joined_parts()
        if actual != baseline:
            fail("拼接结果与 --baseline 不一致: " + first_diff(baseline, actual))
        print(f"OK split matches baseline ({len(actual)} bytes)")
        return

    check_structure(files, html)
    actual = joined_parts()
    digest = hashlib.sha256(actual).hexdigest()
    if digest != BASELINE_SHA256:
        fail(f"分片拼接哈希漂移: 期望 {BASELINE_SHA256}, 实际 {digest}")
    print(f"OK ibom split: {len(actual)} bytes, sha256 {digest[:12]}…")


if __name__ == "__main__":
    main()

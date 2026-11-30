#!/usr/bin/env bash
# 统一验证 HTML 生成入口（所有交互式 HTML 验证产物只落在这里）。
#
# 文件名即数据链路契约（权威定义见 docs/ARCHITECTURE.md）：
#   {board}__{desc}__{renderer}__{source}__{tpl}.html
#
#   board    : 板名（如 beaglebone_ai / nixie）
#   desc     : 变体描述；无特殊变体固定写 default（可区分 3dec / v172 等实验）
#   renderer : preview = Rust 内存直通       silkbom preview <brd> ...
#              render  = Rust JSON→HTML 转换  silkbom render <json> ...
#   source   : brd      = 仅 BRD 二进制解析，无官方证据层（降级）
#              official = 官方 exportJson raw mil 直吃
#   tpl      : silkbom  = assets/ibom/  Silkbom 自带模板（唯一模板）
#
# 例：beaglebone_ai__default__preview__brd__silkbom.html
#     = beaglebone_ai / 默认变体 / Rust 直通 / 仅 BRD / Silkbom 模板
#
# tpl 维度保留在契约里：当前只有 silkbom 一套模板；文件名仍带 tpl，
# 便于未来若新增模板时区分模板差异，而不误算成数据差异。
#
# === 基准判定 ===
#   几何真值 = official（Cadence exportJson）；Rust 交付链需与之 parity。
#   brd       仅作降级对照，不作基准。
#
# 用法：
#   bash dev/scripts/gen_verify_html.sh
# 输出：dist/verify/ （gitignore，可随时重建）
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$(pwd)"
VERIFY="$ROOT/dist/verify"
EVIDENCE="$ROOT/tests/golden/official"

# ---- silkbom binary (also the single sample-manifest query implementation) ----
# Prefer the build.sh-resolved binary (SILKBOM_BIN) to keep a single source of
# truth. Standalone invocation falls back to the same target-dir resolution
# build.sh uses (CARGO_TARGET_DIR > cargo metadata > target).
if [[ -n "${SILKBOM_BIN:-}" && -x "$SILKBOM_BIN" ]]; then
  SILKBOM="$SILKBOM_BIN"
else
  if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    TARGET_DIR="$CARGO_TARGET_DIR"
  else
    TARGET_DIR="$(cargo metadata --manifest-path "$ROOT/Cargo.toml" --no-deps --format-version 1 2>/dev/null \
      | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
    [[ -n "$TARGET_DIR" ]] || TARGET_DIR="$ROOT/target"
  fi
  if [ -x "$TARGET_DIR/release/silkbom_cli.exe" ]; then
    SILKBOM="$TARGET_DIR/release/silkbom_cli.exe"
  elif [ -x "$TARGET_DIR/release/silkbom_cli" ]; then
    SILKBOM="$TARGET_DIR/release/silkbom_cli"
  else
    echo "MISSING: silkbom binary (run build.sh --compile first)" >&2
    exit 1
  fi
fi
MANIFEST="$ROOT/tests/samples_manifest.json"
samples_query() { "$SILKBOM" samples --manifest "$MANIFEST" --root "$ROOT" "$@"; }

BOARD="${BOARD:-$(samples_query --role primary --field name)}"
DESC="${DESC:-default}"
BRD="${BRD:-$(samples_query --selector "$BOARD" --field path --absolute)}"
if [[ -n "${OFFICIAL_JSON:-}" ]]; then
  : # 显式指定优先
elif [[ -f "$EVIDENCE/${BOARD}.raw.json" ]]; then
  OFFICIAL_JSON="$EVIDENCE/${BOARD}.raw.json"      # 新口径：Cadence raw mil 直吃
else
  echo "MISSING: OFFICIAL_JSON (set it for BOARD=$BOARD)" >&2
  exit 1
fi
PREFIX="${BOARD}__${DESC}"

mkdir -p "$VERIFY"

need() { [ -f "$1" ] || { echo "MISSING: $1" >&2; exit 1; }; }
need "$BRD"; need "$OFFICIAL_JSON"

echo "[1/2] ${PREFIX}__preview__brd__silkbom.html       — Rust 直通 / 仅 BRD（降级基线）"
"$SILKBOM" preview "$BRD" "$VERIFY/${PREFIX}__preview__brd__silkbom.html" --template-dir "$ROOT/assets/ibom" >/dev/null

echo "[2/2] ${PREFIX}__render__official__silkbom.html — Rust JSON→HTML / 官方 JSON 直吃"
"$SILKBOM" render "$OFFICIAL_JSON" "$VERIFY/${PREFIX}__render__official__silkbom.html" --template-dir "$ROOT/assets/ibom" >/dev/null

echo "DONE: $VERIFY"
ls -1 "$VERIFY"/*.html

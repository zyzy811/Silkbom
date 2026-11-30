---
name: silkbom-ops
description: "Silkbom 仓库（BRD → BoardIR → IBOM → 交互式 HTML）操作手册。用于 Cadence exportJson/extracta 证据导出、CLI/GUI 生成与验证、Playwright 可视化回归，以及定位丝印/热区/铜皮/角度/引脚号/网络名/搜索高亮差异属于哪一层。只做本仓库操作与定位，不改样本或 golden。"
version: 2.2.0
agent_created: true
---

# Silkbom 操作手册

操作入口，不是第二套技术文档。事实以当前代码和 `docs/INDEX.md` 为准；重复踩坑见 `@references/pitfalls.md`。不修改 BRD 样本、`tests/golden/` 证据或 golden 产物，除非用户明确要求。

## 三问先行

1. 数据链是什么？`brd` 还是 `official`？`preview`/`render`？模板 `silkbom`？
2. 只变了哪个变量？一次只变 source / renderer / 工具链之一。
3. 证据层齐全吗？缺官方 JSON/extracta/IR 时不把推断写成结论。

口诀：**先证明数据相同，再解释渲染差异**。按职责分类即可，不必固定 spawn：主理人（跨层裁决）、Rust 解析、交互模板、证据 QA。

## 数据链与命令

```text
.brd ──parse──> BoardIR ──project──> IBOM ──render──> HTML
.brd ─────────────────preview──────────────────────> HTML
official.json ─────────────────────render──────────> HTML
.brd 拖放/无子命令 ──> 同目录同名 .html（走 preview）
```

```bash
bash build.sh --compile   # release CLI → dist/silkbom_cli.exe
bash build.sh --build     # 编译 + parse/project/preview 导出
bash build.sh --quick     # fmt + clippy + cargo test
bash dev/scripts/setup_test_env.sh  # 一次性准备数据 venv + npm 依赖
bash build.sh --verify    # 全部可用门禁，缺环境跳过+警告；源码变更先 --compile
bash build.sh --env       # 环境能力表；--verify <group> 只跑一组；--strict 缺失即失败
bash build.sh --build-gui / --test-gui  # GUI 单独入口（GUI 测试也在默认 --verify 内）
bash dev/scripts/gen_verify_html.sh
silkbom_cli preview <board.brd> <out.html>
silkbom_cli render <ibom.json> <out.html> [--template-dir <dir>]
python .workbuddy/skills/silkbom-ops/scripts/check_environment.py --capability <name>
```

`parse`/`preview` 按扩展名识别外部格式；`project`/`render` 格式中立。raw mil official JSON 直接 `render`。`silkbom.exe`=GUI，`silkbom_cli.exe`=CLI；交付走 `build.sh`，裸 `cargo build --release` 不更新 `dist/`。`PY_DATA`（jsonschema）与 `PY_UI`（playwright）不可互换。产物名 `{board}__{desc}__{renderer}__{source}__{tpl}.html`，无时间戳；当前只生成 `preview/brd` 与 `render/official` 两条 silkbom HTML。完整链路见 `docs/VERIFY.md`。

## 必守口径

| 主题 | 当前口径 |
|---|---|
| 真值 | official exportJson/extracta 是几何真值；C++/Python/upstream 只作证据或 parity |
| 样本 | primary=`beaglebone_ai`；am3352 已移除；桌面样本只读、不入库 |
| 角度 | IR 存原生 `+θ/+φ`；`absolute_pad_angle=norm(dev+local)`；`dev` 与 `bbox.angle` 同号；旧 `−θ` 作废 |
| PLACE_BOUND | class 9 / `251|250` 的 x28；唯一 `Footprint.bbox` + `bbox_source`，mapper 不分支 |
| 形状 | 轴对齐 AABB 四角；斜置整圆不旋转；斜置纯多边形逐端点逆旋转；斜置有弧回退 AABB |
| 弧 | graphics 整圆走 Circle；zone 整圆拆两段 180°；sweep 由 BRD 方向位决定；mismatch 只诊断 |
| 单位 | IR 固定整数 nm；mapper 是唯一输出单位边界；raw mil 直接 render |
| 旁路 | `Pad.number` 走 `padnumbersGz`/`padmounts`；official 链注入 null |
| 字型 | `font_data` 只含板上实际用字 ∪ 空格；表外字符写 `?` |
| 模板 | 改 `assets/ibom/*` 后必须重建 release；内置模板所有 profile 统一剥离 CSS/JS 注释（保留 `/*!`），外置模板保留原注释 |
| 丝印 | `char_width` 控宽；单一油墨色；`svgpath` 进 edge 白名单 |
| 高亮 | 焊盘只有一类；三态分组键＝有效网络 / 无网络铜 / NPTH |
| 日志 | `--log-file` 首次失败可见；`AtomicBool` 抑制重复；退出码与 JSONL 协议不变 |
| GUI | 默认桌面入口，复用核心 pipeline；GUI 测试在默认 `--verify` 的 `gui` 组，`--build-gui`/`--test-gui` 仍是独立入口 |

细节：`docs/FORMAT.md`、`docs/PLACE_BOUND_ROTATION_IBOM.md`、`docs/HTML_TEMPLATE.md`、`docs/GUI.md`。

## 专题路由与停止条件

- `@references/cadence-export.md` — Cadence 无 UI 导出、17.2 基线。
- `@references/python-and-visual.md` — 双 Python、前端回归与敷铜截图。
- `@references/pitfalls.md` — 最终口径与防复发判据。
- `@references/setup-guide.md` — 能力检查与降级矩阵。
- `docs/INDEX.md` — 当前事实入口；本仓库不收录历史过程稿。
- 环境检查能力名：`cadence_export`、`rust_generate`、`visual_verify`。`ready` 执行，`partial` 标注降级，`needs_setup` 只列缺失项。
- 停止并说明：需改样本/golden；官方证据缺失且结论依赖它；差异不能单一变量解释；`os error 5`（按火绒处理）；结论未实测（只给命令并标注未验证）。

交付前自查：声明数据链/真值/单位/唯一变量；产物命名完整；截图 `device_scale_factor=1`、等待 ≥1200ms、截合成视图；无占位符残留与 JS 错误；未改样本/证据，未实测结论已标注。

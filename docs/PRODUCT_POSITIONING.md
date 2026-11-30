# 产品定位（L0 总纲）

> 核心是 Rust 解析层：把 Cadence Allegro 17.2 `.brd` 忠实解析为 BoardIR 1.0.0（固定整数 nm），再投影为单文件交互 BOM HTML。CLI `silkbom_cli.exe` 是脚本/批处理后置端口；GUI `silkbom.exe` 是默认桌面入口，两者只复用库能力。

## 链路与职责

`BRD → format/version gate → Scanner.ObjectTable → FieldReader → BoardIR 1.0.0 → mapper → IbomDoc → HTML`

| 主责 | 代码落点 |
|---|---|
| BRD 版本/格式/对象表/字段读取 | `src/{brd_version,format,scanner}.rs`、`src/field_reader/` |
| BoardIR 1.0.0 忠实核心 | `src/{ir,model,geometry,schema_version}.rs`、`schemas/board_ir.schema.json` |
| IR→IBOM 投影与降级 | `src/mapper/`、`src/ibom.rs`、`src/html/` |
| 编排、事件、取消 | `src/pipeline.rs` |
| CLI / GUI 端口 | `src/bin/silkbom.rs`、`crates/silkbom-gui/` |
| 模板与交付 | `assets/ibom/`、`build.sh` |

`preview` 是交付 HTML 的最短路径（`.brd` 内存直通，带 `padnumbersGz`）；`parse`/`project` 分段产出 IR/IBOM；`render` 吃 IBOM 或官方 JSON；`info` 只读头部；`convert --stages` 必须是前缀。

## 硬边界

1. **IR 忠实 / IBOM 投影**：BRD 事实先入 IR，IR 固定整数 nm，provenance 只诊断不分支；IBOM 只选择、归一化、降级。无 refdes 但有焊盘的安装孔/测试点用 `MH_<x2d key>` 合成 refdes 保留。
2. **真值分层**：official `exportJson`/`extracta` 是几何真值；Rust 链是唯一产品实现；C++/Python/upstream 只作历史证据或 parity，不反向污染核心。raw mil official JSON 直接 `render`。
3. **门禁不是设计权威**：门禁只能证明读错，不能证明应新增能力；合法行为变化先提案、重生成 golden、跑全门禁，不为保字节放弃必要重构。
4. **源码边界**：只改本仓自研实现（`assets/ibom/` + Rust 产品代码）；外部 upstream 不改；GUI 是默认入口但不复制解析或渲染逻辑。
5. **冲突优先级**：真实数据与核心链 > 当前裁决 > 实现契约 > 辅助证据 > 体验偏好。本仓库只保留当前口径，历史材料不随仓库发布。

## 当前有效裁决

| 主题 | 口径 |
|---|---|
| 主样本 | `beaglebone_ai`；am3352 样本/golden/mm 夹具/专属 oracle 已移除，官方 oracle 只保留 3 项 |
| 版本 | 支持 17.2/17.4/17.5 已校准版本；未知版本显性拒绝；仅 17.2 是官方 oracle 基线 |
| 产物名 | `silkbom.exe`=GUI，`silkbom_cli.exe`=CLI；CLI 后置，核心零 locale 状态 |
| IR 版本 | 仅 1.0.0 可加载；旧版本一律拒绝，不静默升级 |
| 单位 | BRD 头 0x180/0x26C 一次性量化为 nm；mapper 是 nm→输出单位唯一边界（`--unit auto|mm|mil`）；auto 跟随 `source.board_units`，无 provenance 回退 mm 并警告 |
| 角度 | IR 存原生 `+θ/+φ`；`absolute_pad_angle=norm(dev+local)`；`dev` 与 `bbox.angle` 同号；旧 `−θ` 作废 |
| PLACE_BOUND | class 9 / `251|250` 的 x28 写唯一 `Footprint.bbox`；`bbox_source` 只诊断，mapper 不分支；无该图形时 `pad_envelope` 是已知精度口径 |
| 形状分类 | 轴对齐用 AABB 四角；斜置整圆不旋转；斜置纯多边形逐端点逆旋转；斜置有弧回退 AABB |
| zone 弧 | 整圆 SVG `A` 拆两段 180°；对径点由同一舍入半径与起点反推；sweep 由 BRD 方向位决定，`W-X01-ARC-BBOX-MISMATCH` 是数据质量哨兵 |
| TH pad | IR 单面忠实 BRD；IBOM 按官方扩为 `th[元件面]+smd[对侧面]`，镜像层由 `map_pad_expanded` 取反 |
| 诊断 | `SymbolBounds` 回退在全部可用 17.2 样本 0 触发，保持诊断可见，不为假想风险改代码 |
| 日志 | 级别缩写走核心 `log_level::abbrev`；`--log-file` 首次失败可见、`AtomicBool` 抑制重复，退出码与 JSONL 协议不变 |

历史 ADR 不进入本仓库；当前裁决以上表为准。

## 来源与仓库边界

- 自研代码 GPL-3.0（`LICENSE`）；第三方保留各自许可证、不修改。上游第三方仓库不入库；门禁所需两份夹具在 `tests/fixtures/third_party/`。
- `tests/samples_manifest.json` 是样本唯一注册表，样本本体在 gitignore 的 `data/samples/`；用户样本只读、不入库。
- 外部仓库只吸收事实与接口形态，不复制源码：BoardRipper/KiCad 用于 BRD 语义核对，InteractiveHtmlBom 用于模板契约，Gerber 类仓库只作制造校验形态参考；AGPL/GPL 只取事实，无 LICENSE 不复用。
- 权威实现 `src/` + `crates/` + `dev/` + `assets/ibom/` + `schemas/` + `tests/`；产物 `dist/`，用户数据 `data/`。默认构建只需 Rust，验证另需 Python + Playwright。

入口：[INDEX.md](INDEX.md)。专题：[ARCHITECTURE.md](ARCHITECTURE.md)、[FORMAT.md](FORMAT.md)、[BRD_REFERENCE.md](BRD_REFERENCE.md)、[GUI.md](GUI.md)。

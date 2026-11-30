# 当前架构

## 权威链路

`BRD → Scanner/ObjectTable → FieldReader → BoardIR 1.0.0（整数 nm）→ mapper（auto/mm/mil）→ IbomDoc（genericjson v1）→ HTML`。CLI 后置，GUI 默认；现状见 [GUI.md](GUI.md)。主样本 `beaglebone_ai`；默认构建与前端回归只依赖 Rust + fork 模板。

## 代码落点

| 环节 | 路径 | 职责 |
|---|---|---|
| BRD 扫描 | `src/{scanner,brd_version,format,byte_reader}.rs` | 版本闸门、`ObjectTable`（含条件 `DenseKeyIndex`）、header/对象步进 |
| 字段读取 | `src/field_reader/` | components / tracks / graphics / zones / constraints / pin_map |
| IR | `src/{ir,model,geometry,schema_version}.rs` | 强类型 1.0.0、整数 nm、几何原语、版本闸门 |
| 投影 | `src/mapper/`、`src/ibom.rs` | BoardIR→IbomDoc，降级集中于此 |
| HTML | `src/html/`、`assets/ibom/` | 占位符注入、编译期模板快照、前端交互 |
| 编排 | `src/pipeline.rs` | 分段、事件、协作式取消 |
| 元信息 | `src/probe.rs`、`src/{hash,artifact}.rs` | 只读头部探测；FNV-1a 产物短码 |
| 端口 | `src/bin/silkbom.rs`、`crates/silkbom-gui/` | CLI/GUI 只做参数、I/O、退出码与界面 |

## 不变量

- **IR 忠实**：层栈、padstack、板框、走线、过孔、铜皮、丝印、诊断；最低 schema 4；长度统一整数 nm。IBOM 仅 F/B 面，`footprint.value` 由 BOM 行回填。
- **元信息**：`probe::probe{,_bytes}` 严格查版本/单位，`probe::inspect{,_bytes}` 宽松展示；共用魔数表，只读 1 KiB，不扫对象表；未知值显示未知，不伪造。
- **双路径**：`render` 读外部 JSON 保留宽松 `Value`（兼容 official 超集）；`preview` 走强类型；共享 `round_half_even`、`generate_bom`、`Template::render_with`。
- **几何**：原生角 `+θ/+φ`，`dev` 与 `bbox.angle` 同号；PLACE_BOUND → pad envelope → x2B 回退，`bbox_source` 只诊断；zone 整圆拆两段 180°，sweep 由方向位决定。
- **数值**：IR path 由 `geometry::fmt_nm_into` 写整数 nm；mapper 用 `fmt_num_into`；IBOM JSON 唯一浮点舍入口是 `html/serialize.rs::round_half_even`（6 位、规范零）；字型用 `fmt_font_coord_into`。
- **共享原语**：`geometry::ArcEnvelope`、`norm_angle` 单一实现；`layer_semantics` 与 `mapper::ibom_rules::projection_layer` 是两个映射域，不合并。不引入多边形布尔库、`zerocopy`/`bytemuck`/`memmap2`、async runtime、workspace 拆分。
- **事件与取消**：`Event::Started/Finished/Warning` 是值，CLI 文本/JSONL 与 GUI 阶段进度共用；协作式取消在 stage / parse 子阶段 / 每 1024 对象检查，返回 `Error::Cancelled(stage)`，不产半成品。
- **日志/i18n**：人类可读行统一「时间→级别→来源→正文」；JSONL 的 `level` 完整、退出码不变，正文原文固定英文。核心零 locale；`rust-i18n` 字典只在 GUI 渲染层，`tests/i18n_keys.rs` 锁双字典。
- **模板**：`Template::render_with` 是单一注入口；所有 profile 由 `build.rs` 统一剥离 CSS/JS 注释（保留 `/*!`）；改 `assets/ibom/*` 必须重建 release。

## 产物命名与对比

验证 HTML 落在 `dist/verify/`，文件名 `{board}__{desc}__{renderer}__{source}__{tpl}.html`：`renderer=preview|render`、source=`brd|official`、tpl=`silkbom`。不加时间戳，定义见 `dev/scripts/gen_verify_html.sh`。

一次只变一个变量：固定 source/tpl 换 renderer 定位生成器差异；固定 renderer/tpl 换 source 定位解析/证据差异。**先证明数据相同，再解释渲染差异**。当前不生成 upstream 对照 HTML。

## 运行时依赖

核心：`serde`、`serde_json`、`clap`、`log`、`ahash`、`flate2`。GUI 另加 `rust-i18n`、`sys-locale`、`egui-elegance`。不引入低价值依赖；纪律见 [DEVELOPMENT.md](DEVELOPMENT.md)。

# 数据契约

## BoardIR 1.0.0

权威 schema `schemas/board_ir.schema.json`，Rust 类型 `src/ir.rs`，唯一版本 1.0.0（`src/schema_version.rs`）；旧版本一律拒绝，不静默升级。

- `schema_version: "1.0.0"`；`layers.units: "nm"`，所有坐标/长度/SVG path 数字都是整数 nm。`source.format_magic` / `source.allegro_version` 标识来源，`source.board_units` 供 Auto 输出单位解析。
- `layers.copper_count` 从 x2A 推导，禁止写死 4；`components[].refdes` 唯一；`footprints[].component_ref` 必须解析到 component；`pads[].padstack` 必须引用 `padstacks[].id`。
- `graphics.tracks`/`zones`/`silkscreen`/`fabrication` 按层名分桶；可选宽度省略而非写 `null`；`board.thickness_nm` 为整数 nm 或省略。
- 角度存 EDA 原生 `+θ/+φ`；`dev` 与 `bbox.angle` 同号；`absolute_pad_angle=norm(dev+local)`（`src/mapper/mod.rs`）。
- `bbox` 单字段，由 PLACE_BOUND → pad envelope → 无焊盘 x2B 填入，`bbox_source` 只记来源。
- `constraints`/`pin_map` 是可选证据层：`constraints` 仅检出 x1D/x2C 时输出，`pin_map` 仅含 x12 时由 x10/x12→x11→x32/x0D 解码；IBOM 不消费，不伪造 `constraint_set`。
- zone 整圆 SVG `A` 拆两段 180°（`src/field_reader/zones.rs`），对径点由同一舍入半径与起点反推，序列化后端点距 == 2r；sweep 由 BRD 方向位决定，`W-X01-ARC-BBOX-MISMATCH` 是数据质量哨兵。
- `font_data` 只含板上实际用字 ∪ 空格；上游 stroke font 11232 项、`cp-0x20` 索引、`FONT_OFFSET=-10`/`SCALE=1/21`；表外字符写 `?`。`render` 注入前重收集，`preview` 信任 mapper 输出，两路径须相等。
- IR SVG path 用 `geometry::fmt_nm_into` 写整数 nm；mapper 读入后按目标单位缩放，再用 IBOM 的 6 位舍入口序列化。

## BRD 头单位字段

| 字段 | 口径 |
|---|---|
| 0x180 `m_BoardUnits` | 1 mil / 2 inch / 3 mm / 4 cm / 5 µm，决定单位制；`src/format.rs::BoardUnits` |
| 0x26C `m_UnitsDivisor` | 每声明单位的 DBU 数，只是精度分母，不决定单位制 |
| 0x194 `m_StringCount` | 字符串表条目数，必须解析并标注，几何与单位判定不使用 |

换算：`nm = round_ties_even(raw * board_units.mm_per_unit() * 1_000_000 / unit_divisor)`，在解析边界一次性量化；非有限值归零。

## IBOM genericjson v1

schema `tests/fixtures/third_party/InteractiveHtmlBom/InteractiveHtmlBom/ecad/schema/genericjsonpcbdata_v1.schema`；投影 `src/mapper/`，产物 `IbomDoc`（`src/ibom.rs`）。

- `--unit auto|mm|mil`（CLI/GUI 同名）只控制投影：默认 auto 按 `source.board_units`，英制→mil、公制→mm；显式选择强制覆盖；无 provenance 的 IR 回退 mm 并警告。
- 几何除以 `TargetUnit::nm_per_unit`（mm=1e6，mil=25400）；以 mm 表达的投影默认值乘 `default_scale`（mil=1/0.0254）。IBOM 无单位字段，前端自适应缩放。
- `pcbdata.edges_bbox` 是绘制边界；`footprints[].pads[].pos` 为板坐标；`footprint.value` 不在 schema 白名单，`#[serde(skip)]` 不写出，前端从 BOM 行回填。
- `Pad.number` 走 `padnumbersGz` 旁路；official render 注入 `var padnumbers = null;`。`render` 吃外部 JSON 保留宽松 Value，`preview` 走强类型。
- JSON 浮点唯一舍入口是 `src/html/serialize.rs::round_half_even`（6 位、canonical zero）。特殊值：`src/html/value.rs` 逐字符保留 `Ω/ω/μ/µ`，单位归一只在比较时发生，不改写数据。

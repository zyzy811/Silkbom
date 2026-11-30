# 几何与 IBOM 边界专题

> 专题证据/边界裁决。产品链与冲突优先级以 [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) 为准。

## 最终口径

| 项 | 口径 |
|---|---|
| IR 角 | 器件/焊盘 `rotation_deg` 存 BRD 原生 `+θ`/`+φ`，与官方 `SYM_ROTATE` 同向；不存 `−θ`，无取负兼容层 |
| 绝对角 | `absolute_pad_angle = norm(dev + local)`（`src/mapper/mod.rs`），投影层不双重取负 |
| 局部框 | `local_bound`/`pad_envelope_from_centers` 的局部旋转与输出 `bbox.angle` 同号；前端用 `R(-angle)·relpos + pos` 还原世界热区 |
| 归一 | `rem_euclid(360°)` → `[0,360)`；JSON `-0.0` 由 `round_half_even` 归一 |
| 官方对齐 | beaglebone_ai `bbox.angle` 716/716、zhangyu 斜置 size 30/30；世界热区/焊盘绝对角零变化 |

旧口径「IR 存 `−θ`」曾同时造成 `bbox.angle` 取负、斜置 size 轴序交换、45° 热区放大，已全拆。

## 一手依据（只列结论）

| 来源 | 结论 |
|---|---|
| upstream IBOM `ecad/kicad.py` + `DATAFORMAT.md` | 副本零角取局部框；`angle=f.GetOrientation()` 原生角；只有一套 `pos`/`relpos`/angle 参数化 |
| Cadence `exportJson.il` `getBboxSize()` | 负 y 轴逆转 PLACE_BOUND 每点取 min/max；`angle=symbol->rotation` 不取反 |
| KiCad `GetBoundingBox` / `EDA_ORIENTATION` | 零角局部框才取 `relpos`；角度归一 `[0,360)`，orientation/delta/arc extent 不可混用 |
| W3C SVG 1.1 F.6.2 | 起终点相同的 `A` 等同省略；整圆必须拆两段 180° |

## PLACE_BOUND 形状分类

`x28` 的 `t28_coords` 只有全局 AABB；真实段/弧端点在 `t28_firstseg` 链（`seg_to_j` 解码）。`src/field_reader/mod.rs` 按放置角度与 `BoundElem` 分流：

| 场景 | 数据来源 | 处理 |
|---|---|---|
| 轴对齐（0/90/180/270） | `x28.coords` 全局 AABB | 四角全逆旋转；只旋两角会在 90° 退化成线 |
| 斜置纯多边形 | `t28_firstseg` 原始端点 | 逐点逆旋转 |
| 斜置整圆 | `CircleAabb` | 只减 placement center，不旋转 |
| 斜置有弧/弧帽/退化链 | AABB | 回退四角逆旋转；端点会漏弧凸起 |

`local_bound` 依 `axis_aligned`/`has_aabb`/`has_circle`/`has_arc`/`has_point` 跳过对应元素。`Footprint.bbox_source` 明示 `PlaceBound`/`PadEnvelope`/`SymbolBounds`，mapper 不分支；无 PLACE_BOUND 时的 `pad_envelope` 是已知精度口径，不是分类遗漏。

## 弧、整圆与 mismatch

- zone 整圆：`push_zone_arc_or_circle` 检测 `s≈e`，经水平对径点 `(cx−r, cy)` 拆两段 180°（`large=0`，sweep 保持）；同源 exportJson 与修复后 zone 弧逐 key 全匹配。
- sweep 由 BRD `x01 + 3` 方向位决定（`tests/arc_direction.rs` 全铜层校验），bbox 消歧只诊断。
- `W-X01-ARC-BBOX-MISMATCH` 是数据质量哨兵，非输出 bug：整圆单段包络假阳性、bbox 全 0、描边外扩三类成因。

## 边界与踩坑

- AABB 再旋转会引入不存在面积（U1 斜置菱形 22×22→约 44×44）；按上表分流，不推广成「一律用段链」（C9/C557 capsule、R134 短链、BH1207 整圆都曾被误伤）。
- 退化守卫在 `applyRotation` 之后；`edges_bbox` 可能 `maxy < miny`，不按常识坐标方向判空板。
- `SymbolBounds` 回退在全部可用 17.2 样本 0 触发，保持诊断可见，不为假想风险改代码。
- 新语义用明确命名（`orientation_deg`/`delta_deg`/`arc_extent_deg`），不做全量 newtype 重构。
- 仅 17.2 为官方 oracle；17.4+ 报 `SPMHOD-29` 不作 oracle，16.4 拒绝；扩展需 magic/offsets 校准 + 目标版本实测 + oracle 分目录 + 全门禁。

## IBOM 边界

- `BoardIR` 是一等公民；IBOM JSON/HTML 是 fork-owned 投影兼容层，不是产品上限。
- 自有 `project→render` 不为上游白名单牺牲功能，新字段进自有投影，不新增旁路；官方 parity 仍校验上游 schema。
- `padnumbers`/`padmounts` 是 `IbomDoc.pad_payload` 一等内存字段（`#[serde(skip)]` 保 golden 字节）；方案 C（去 IBOM 节点）暂缓，`render` 仍需 JSON→HTML 边界。

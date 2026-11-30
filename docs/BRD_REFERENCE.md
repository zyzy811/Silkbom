# BRD 解析与 Cadence 证据

当前口径与代码落点。角度/bbox/弧的专题证据见 [PLACE_BOUND_ROTATION_IBOM.md](PLACE_BOUND_ROTATION_IBOM.md)；本仓库不收录逐字段过程稿。

## 版本与入口

- 魔数高 16 位 = Cadence 版本 + 3，掩码 `0xFFFFFF00`；版本分派 `src/brd_version.rs`，格式入口 `src/format.rs`，`probe` 只读前 1 KiB 供转换前展示。
- 支持 17.2（`0x140400`）/17.4/17.5 已校准版本；16.x/18.x/19.x 可识别但因布局未校准拒绝，pre-v16 给重存提示；`0x00150200` 记作 18.1，不用 BoardRipper 的「18.0.2」旧标签。
- 17.2 字段偏移与条件字段与 BoardRipper 一致；其经验 size 表 6 处冲突，保留本地冻结值 `x05=68/x0A=72/x0C=64/x11=24/x23=84/x33=80`。`0x29`/`0x3E` 已按 55/44 字节 stride 识别，不进 IR。

## Header 与记录覆盖

以 KiCad 10.0.8 `allegro/` 与 BoardRipper 交叉核对，偏移均为 pre-V18。状态：消费＝进 IR/几何；仅解析＝入 `Header.extras`；未识别＝不读。

| 偏移 | 字段 | 当前用途 |
|---|---|---|
| 0x000 | `m_Magic` | 版本分派 + `source.format_magic` |
| 0x064 / 0x084 / 0x08C | net / footprint / fields 链头 | 消费 |
| 0x180 / 0x194 / 0x26C | `BoardUnits` / `StringCount` / `UnitsDivisor` | 单位制 / 必解析但不用 / 精度分母 |
| 0x18C | `m_0x27_End_preV18` | x27 跳转终点 |
| 0x428 / 0x430 | layer map | KiCad 0x428、我方 0x430；索引不可混用 |
| 0x1200 | 字符串表 | `(u32 key, NUL 文本)` |

- KiCad 标注的全部 header 字段（含 `m_Unknown*`、13 对未消费链表、110 u32 skip）已在 `HeaderLayout` 有偏移与注释并读入 `Header.extras`；真正驱动几何的只有 magic / units / divisor / x27_end / 三条链头 / `layer_map[4].1` / 字符串表。
- 进入 IR 的主要记录：0x01 弧、0x03 字段、0x04 网络指派、0x05 走线、0x06/0x2D 元件、0x0D/0x32 焊盘、0x0C PIN_DEF、0x14/0x30/0x31 图形文本、0x1B 网络名、0x1C padstack、0x24 RECT、0x28 SHAPE、0x2A 层数、0x2B footprint、0x2C 表、0x33 过孔、0x34 KEEPOUT、0x36 字体、0x37 成员表；0x11/0x12/0x1D 仅作 IR 证据层。
- `0x29` 55 字节 / `0x3E` 44 字节只补 stride：55 个可解析样本 2,067,751 个顶层对象零出现，官方无对应实体，KiCad 也只取 key；size 表错一步即全扫描失步，不补造语义、不改 IR/golden。`fulladd_ddc97250.brd` 的 0x18C=0 是坏板，保持显性报错。
- subclass 依 class 而定：`253/252` 在 PACKAGE_GEOMETRY/REF_DES 下是装配，在 BOARD_GEOMETRY 下是真实外形；`0x34 KEEPOUT` 是铜皮孔来源；`0x24 RECT` 可能是矩形板框；`0x0E` 不投影；`0x12` 是 IR-only `pin_map`。x01 弧只有挂在 x05 铜走线链上才进 `tracks`。

## 异形焊盘与字节覆盖

- 标准形状/尺寸在 x1C padstack；figure 22/23/30 的真实轮廓在 BRD：PAD 槽 `@+36` → x28 shape 段链给出相对焊盘中心的完整顶点。`src/field_reader/components.rs::custom_pad_svgpath` 校验 bbox 与 w/h（容差 1 raw、允许轴序交换），复用 `walk_zone_segments` 直出 `svgpath`，链失败降级 rect；`tests/custom_pad_brd.rs` 锁定与官方逐点等价。早期归档只查 `@+28/@+32` 曾误判几何在外部库。
- beaglebone_ai / V172 visited-byte 审计：header 4,608 B + 字符串表 60,704 B + 对象区 8,781,384 B + x27 跳跃区 2,406,392 B；计入 x27 覆盖 100%，49 种 block count 与 `ObjectTable.counts` 一致。x27 是 Constraint Manager 导航索引，按 `x27_end_offset - jump_back` 跳过；识别 49 种不等于消费 29 种。结论只对该板 V172 成立。

## Cadence 证据导出

基线仅 17.2；17.4+ 在 17.2 环境报 `SPMHOD-29` 且 exportJson 0 字节，不作 oracle；16.4 按 ADR-003 拒绝。所有路径用环境变量或仓库相对路径，不写死用户目录；Git Bash 调 exe 用绝对路径，仅改 PATH 会 RC=127。

**exportJson（几何真值）**：必须用带 `nograph` 补丁的 Skill；外部重建的 `exportJson.il`（源 <https://github.com/juulsA/exportJson>）是未补丁副本，不能直接用。`export.scr`：

```skill
set noconfirm
skill errset( load( "<patched-skill-root>/jsonDecode.il" ) t )
skill errset( load( "<patched-skill-root>/exportJson.il" ) t )
skill exportJson()
exit
```

```powershell
& "$env:CDSROOT/tools/bin/allegro.exe" -s $scr -nograph $brd
```

无参 `exportJson()`，不传 `?config`；通常不需 `-product`，仅 `No licenses available` 且 exit 2 时补 `-product Allegro_performance`（`Allegro_PCB` 非法）。用绝对路径 + `-p <工作目录>`，`Popen + communicate(timeout=120)` 管进程；不要在 bat 里拼复杂引号。配置键用复数 `textsAsSvgPaths`/`exportInnerLayers`；`lineWidth="design"` 用设计原值。中文路径返回 GBK 八进制转义，读入先八进制还原再 GBK 解码。输出 raw mil 直接 `silkbom_cli render`，不跑 mil→mm 适配。

**extracta（明文 ASCII）**：无 GUI/Skill，适合 PLACE_BOUND bbox、COMP_VALUE、图层化丝印/装配。`extracta <brd> <cmdfile> <out1> ... <outN>`；输出文件数必须等于视图数，否则 `ERROR(SPMHDX-21)`；表头 `0.001!mils!` 表示 mil，数据行 `S!...` 与首行同序；用 `extracta -version` 实测版本。

证据缺失时停止，不用模型记忆补造；样本或证据 JSON 需修改时先问用户。

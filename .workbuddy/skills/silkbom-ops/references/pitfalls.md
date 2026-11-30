# 踩坑最终口径

本页只留防复发判据，历史过程稿不进入本仓库。动手前三问：**数据链是什么？只变了哪个变量？证据层是否齐全？** 答不清就不改代码。

## 重复犯的模式

| 模式 | 防复发判据 |
|---|---|
| 真值混用 | 对比前声明唯一真值、单位、层级；raw mil 直接 render |
| 单点样本推广 | 单点只生成假设；通用规则需多样本 + 官方证据 + 结构化 diff |
| class/subclass 误判 | subclass 依赖 class；footprint 子对象先查 `ptr1→x2B`；zone 只认 ETCH |
| 角度/坐标/包络混用 | 原生 `+θ/+φ`，`dev` 与 `bbox.angle` 同号；按角度和几何分流 |
| golden/夹具滞后 | 先结构化 diff 再重生成；不为过门禁回退实现；长链跑到末条 |
| 魔法常量 | 0.1 线宽、1.2 字高、4/6px 阈值按真实尺度核对；兜底常是新 bug |
| 浏览器/SVG 误判 | 先查合成视图、截图等待、DPR、reduce-motion、SVG 重合弧 |
| DOM/事件错位 | 循环用 `let`；重建后恢复状态；IME composition 保护；改尺寸后 `resizeAll()` |
| 枚举/白名单失同步 | 改字段值核对生产端、前端白名单、映射表、存储键与测试 |
| 对象类别混淆 | 焊盘只有一类；网络是可选属性；NPTH 是无铜机械孔；高亮键不是对象类别 |
| 构建环境混淆 | 走 `build.sh`；双 Python 不互换；裸 cargo 不更新 `dist`；`os error 5` 先怀疑火绒 |
| 诊断静默 | warning 按 IR 真实统计；失败首次可见；哨兵只诊断；恒真断言不算验证 |

## 真值与证据层

- `brd`＝Rust 纯解析（preview 不写/读 IR/IBOM）；`official`＝Cadence exportJson 全量。`render` 吃格式中立 IBOM。
- 优先级：official `exportJson`/`extracta` > Rust IR > 前端投影。C++/Python mapper 与 upstream 已归档，只作历史证据。
- warning 按真实统计，不写死「有器件降级」；bbox 只用于高亮和命中扫描，不参与焊盘/丝印绘制。
- `SymbolBounds` 回退在全部可用 17.2 样本 0 触发，保持 `bbox_source` 可见即可。
- `W-X01-ARC-BBOX-MISMATCH` 是数据质量哨兵：整圆假阳性、bbox 全 0、描边外扩三类成因；sweep 由方向位决定。

## BRD、bbox 与弧

- `graphic_group(subtype, layer)` 取代只看 layer：251 在 REF_DES 是丝印、在 PACKAGE_GEOMETRY 是 PLACE_BOUND；247 只在 PACKAGE_GEOMETRY 是丝印；253/252 装配跨 class 通用。
- footprint 子对象先看 `ptr1→x2B`（库模板跳过）；placed 的 `ptr1=x2D` 或 `0` 保留。
- x28 zone 不套 x30 class 表；zone 遍历 `class != 0x06 → continue`，cutout 只在 ETCH owner/member 间收集。板内 cutout 含 `subclass=0xE9`；外轮廓先 x28/0x24，零边才走 x14 fallback，禁止无条件合并。
- 丝印 BRD 直通＝x30 文字 + x14 线段/弧 + x28 多边形三段齐备。
- graphics 整圆用 `GraphicItem::Circle`；zone 必须经 `(cx−r, cy)` 拆两段 180° 弧，不能靠 bbox 猜 sweep。
- PLACE_BOUND 在 class 9 / `251|250` 的 x28，解析后写唯一 `Footprint.bbox`；`BboxSource` 仅诊断，禁止兼容分支。
- 退化守卫在 `applyRotation` 之后；`edges_bbox` 可能 `maxy < miny`，不按常识判空板。

## 前端与字段

- 截图看合成视图，等 1200ms、DPR=1、用 `page.screenshot(clip=...)`；reduce-motion 下无波纹是特性。
- 改容器尺寸必须 `IBOM.render.resizeAll()`；重建 DOM 的 input handler 做 composition 保护；滚轮挂 document + 250ms（本 fork）悬停意图，只命中武装元素才 `preventDefault()`。
- Esc 监听挂 `window` 捕获；弹层挂 `#topmostdiv` + `position:fixed`；表头重建后在 rAF 恢复 `open`。
- 网络名是顶栏常驻 chip `#net-badge`，不是 toast；`Net:` 不进 i18n。搜索高亮差异先查 `renderRefsCell()` 是否在 grouped 判断之外，注意 120ms 防抖。
- zone 必须 `fillrule:"evenodd"`；pad `shape="oval"`、孔 `drillshape="oblong"`；`Drawing::Text.width = char_width > 0 ? char_width : h`；`svgpath` 进 edge 白名单；`width=0` 透传，前端已有 1px 下限。
- `Ω/ω/μ/µ` 逐字符保留；Ω/R 合并只用于 BOM 分组/排序键。焊盘三分类：有效网络 / 无网络铜 / NPTH→`null`；机械孔不选中、不描边、无 badge，右键标题不出现「焊盘」。
- i18n `field(name)` 按语言查表，`col_name` 永远传英文 canonical；画布层序 `bg < fab < silk < highlight`；BOM 中心标签按 board 单位 fit、从不隐藏、无 `BOM_LABEL_MIN_PX`。

## golden、门禁与工具链

- 夹具滞后先结构化 diff，确认只来自有意行为变更再重生成；CRLF 文件保留行尾；修完前置 gate 跑到末条。
- `build.sh` 是唯一交付入口；`sync_binary()` 在 `--compile`/`--build` 共用，`--sync-bin` 补同步。
- `PY_DATA`（jsonschema）跑数据门禁，`PY_UI`（playwright）跑前端回归，不可互换。
- `--perf` 已删；性能剖析手动 `cargo run --example profile` / `probe_memory`，样本走 manifest，不写板名与阈值。
- Cadence 基线 17.2，17.4+ 在 17.2 下 exportJson 0 字节；导出参数以 `@references/cadence-export.md` 为准。
- cargo `os error 5`＝火绒锁文件，target 在 `%TEMP%/silkbom-work/target`；先区分真实 `error[E...]`。
- `--log-file` 首次写入/flush 失败按 ProgressMode 输出 warning/Event JSONL，`AtomicBool` 抑制后续，不写回失败 sink。

## 速查

- [ ] 声明真值源、单位、层级；确认主样本与 oracle 范围。
- [ ] 异常先问：数据事实？解析漏字段？显示/命中链路？
- [ ] 涉及图形查 class/subclass 与 `ptr1→x2B`；涉及 bbox 查原生角与守卫顺序。
- [ ] 涉及弧：graphics 用 Circle，zone 拆两段半弧；涉及夹具先 diff 再重生成。
- [ ] 涉及构建确认 `PY_DATA`/`PY_UI` 与交付 exe；涉及无网络/NPTH 只改 `assets/ibom/`。

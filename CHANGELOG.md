# Changelog

遵循 [语义化版本 2.0.0](https://semver.org/lang/zh-CN/)；版本倒序，`0.y.z` 阶段每次发布递增次版本号。本仓库只保留当前变更记录。

## Unreleased

- 修复 `dev/scripts/gen_verify_html.sh` 的仓库根定位：脚本移到 `dev/scripts/` 后仍按旧层级解析 manifest，导致 `--verify` 的前端生成阶段失败。
- `--verify` 增加陈旧 CLI 检测：源码/模板/Cargo 输入比 release 二进制新时直接提示先 `--compile`，避免旧二进制产生误导性的 schema/oracle 失败。
- 新增 `dev/scripts/setup_test_env.sh`、`requirements-test.txt`、`requirements-ui.txt`：换机可重建数据 venv 与 npm 依赖；`PY_DATA` 支持显式 env 与仓内 venv 自动探测。
- 清理当前文档与技能中对不存在 `archive/` 目录、`fork-b1` 命名和 PIL 依赖的过期引用；前端回归标签统一为 silkbom。
- BoardIR 契约版本改为语义化字符串 `1.0.0`（原整数主版本 4）：`schema_version` 由整数改为字符串并移除 `schema_minor`；版本闸门只接受 1.0.0，旧版本一律拒绝并提示重新导出；schema、golden 与文档同步。
- 首页转换动作改为居中固定宽度槽：空闲只有「开始转换」，运行改为「停止转换」，直接移除非当前态的禁用按钮，互斥切换不再跳动。
- 板旋转滑块在 32px 字段行内改为 15px 中线条形槽，轨道、数值与手柄按行中线垂直居中，不再贴顶。
- 滑块滚轮保留 250ms 悬停意图门槛：快速划过滑块时滚轮仍归页面，停留后才由滑块接管；接管后无论本次 delta 是否达到一步都消费滚轮事件，小数跨帧累积，触控板滚动不再带动父页面。
- 修复取色器数值框 `100%` 被裁成 `100°`：elegance 把 14px 的 `button_padding` 带进 TextEdit，54px 框只剩 26px 内容宽（文字实测 32px）；显式设置 4px 横向 margin 后完整显示。
- 左侧导航选中态改为「浅色主题底 + 左侧主题色竖条」（竖条宽 3px、高为项高一半、垂直居中），替换整块主题色填充；选中文字改用主题色。图标态与展开态一致。
- 取色器输入行收口：修复 `100%` 的 `%` 被裁（根因是输入框默认仅 20px，等宽字形下半被切），输入框与切换器统一锁定 28px 高；HEX/RGB 切换由下拉框改为就地两段式切换器（egui 0.37 每视窗只允许一个 popup，嵌套下拉会顶掉取色弹层）。切换器与输入框等高，点击左/右半格切换档位，弹层不再消失。
- 取色面板按 Ant 参考重排：HEX/RGB 切换改为下拉框并与数值输入同一行；预览色块移到色相/透明度两条滑块右侧（48×48）；面板高度 436→404px 仍高>宽。滑块 handle 圆心内缩 9px（覆盖半径+描边+按下放大），0%/100% 端点完整可点；悬停/按下加光晕与加粗外框。透明度棋盘加密到 40 列（约 7px/格），小色块 12 列；数值槽位 54px、格式下拉 64px、输入间距 6px，五项不溢出 312px 内容宽。
- 取色面板加宽到 340px（SV 312px 圆角正方形），RGB 三通道与透明度输入框统一槽位（按「999%」留宽，HEX 单独 148px）。透明度固定 0–100%、1% 粒度；滑块/滚轮/输入框共用百分比固定点换算，连续量化幂等；输入框只在实际编辑时提交，避免预乘色往返导致拖动透明度时颜色乱跳。
- 取色弹层改为以触发器左边缘定位：切换 HEX/RGB 档位导致触发器宽度变化时，弹层不再跟着平移。
- 行内下拉框（主题、语言、输出单位、并发数、HTML 枚举）改为按最宽选项自适应，统一最小宽度 96px 且不超过字段控件槽位；并发数不再固定 160px。输出单位 Auto 文案缩短为「自动 / Auto」。
- CLI 文本模式日志同步 GUI 前缀：`[时间] [级别] [silkbom_cli] : 正文`，阶段名仍在正文；`--log-file` JSONL 协议、完整级别名与退出码不变。
- 底部状态栏清理：左侧只保留「任务 已完成/全部 · 失败 N」，右侧显示通用版本 `v{版本}`；去掉 GUI 字样与平台/DPI 提示。关于页版本同样改为 `v{版本}`。
- 取色器触发器宽度改为按当前格式自适应（HEX/RGB 等宽槽位，上限 188px），文字与色块同属一个 click 区，点文字也能打开弹层；预设色块留在字段行内，不内置弹层。模板/输出目录的「选择目录」按钮 tooltip 统一。
- GUI 日志前缀改为「时间 → 级别 → 来源(target) → 任务文件 → 正文」，时间为本地 `HH:MM:SS.mmm`（libc localtime + SystemTime 毫秒），便于排列并发交错行；CLI 文本与 `--log-file` JSONL 的英文真值不变。
- 取色面板新增 HEX/RGB 档位：HEX 色值与透明度拆为两个输入框，RGB 为 R/G/B 三输入框 + 透明度；触发器文案随档位切换（HEX `#RRGGBB,NN%` / RGB `rgb()`、`rgba()`）。触发器宽度按格式等宽槽位自适应（同格式内不抖动），输入行按 Ant 口径居中对齐。
- 日志「复制全部日志」图标按钮只保留一个 tooltip（elegance 图标按钮自带 label 提示），去掉重复的 `on_hover_text` 与带括号文案。
- GUI 日志前缀改为「时间 → 级别 → 来源 → 任务文件 → 正文」；跨会话审计仍由 `--log-file` JSONL 承担。
- 三页面样式规则统一：所有卡片必须有标题、字段行走同一渲染器、按钮统一 elegance `Button`；移除两处原生 `small_button` 并加静态门禁。
- 主题色取色面板改为竖长方形（宽 260 / 内容高 356），SV 区固定为 232px 圆角正方形；参考本地 Ant Design 6.7.2：预设改圆角正方形、触发器改「带边框容器 + 透明棋格色块 + 定宽等宽色值」以消除拖动抖动，SV/色相/透明度恢复白描边圆形 handle，透明度棋格细化为滑块 16 列 / 小色块 9 列。沿用 elegance `Popover` 的圆角与关闭行为。
- 设置页外观项：主题与语言改用下拉框，字段标签缩短为「主题色 / 语言」；主题色预设改为六个圆角矩形色块（自定义取色器仍居首），色块行与标题统一左对齐。
- 蒸馏用户可见日志：bbox 与约束告警只保留事实计数，去掉零值与复述；阶段耗时、板头信息、单位推导与 mapper 警告同步精简；GUI target 缩写为 `silkbom_gui::runner`。IR `diagnostics[]` 原文未改。
- GUI 语言设置扩为「跟随系统 / English / 简体中文」三档（默认仍简体中文）；System 档按 OS 语言标签解析，`zh*` 走中文、其余回退英文。
- GUI 日志面板与「复制全部日志」按界面语言渲染中文/英文译文；英文原文仍是 CLI / `--log-file` JSONL 与测试的唯一真值，新增 `log_i18n` 识别规则与双语言字典门禁。
- BoardIR 升级到 v4：所有长度、坐标与 SVG path 数字固定为整数 nm；v1–v3 退役，不做静默升级。
- BRD 头单位与精度分母仅在解析边界量化为 nm；mapper 按输出单位投影（CLI `--unit auto|mm|mil` 与 GUI 同名设置，默认 auto 跟随 `source.board_units`）。
- 核心新增 `probe::probe{,_bytes}` 与 CLI `silkbom_cli info`，只读 BRD 头部返回版本/单位/精度分母；GUI 转换前据此记录板子元信息与 auto 解析结果。
- golden 与官方 oracle 迁移到 v4；golden IBOM 固定 mm 契约，zone 等价门禁在 Python 侧把 nm path 转为 raw mil 后比对。
- 核心新增 `probe::inspect{,_bytes}`：只读头部宽松识别类型/版本/单位，未知或未校准版本也返回可见列，与严格 `probe` 共用魔数表。
- GUI 队列每行显示类型/版本/单位；输出目录「自动（与输入同目录）」用恢复默认回到该档，工作线程数改 1/2 选项卡；移除首页 HTML 参数跳转按钮；左导航分隔线移到设置上方且切换态不改变选项卡高度。
- GUI 日志区设最小高度，空列表也保留可见框；保持 200 行渲染上限，不引入手写虚拟滚动。
- 核心新增 `artifact::output_path`：CLI、拖放与 GUI 共用 `<stem>_<8 位稳定 hex>.<ext>` 默认产物名；已有同格式后缀不重复叠加，覆盖预检与实际写入指向同一路径。
- 哈希口径收敛到 `hash.rs`：FNV-1a 只服务稳定产物短码，容器哈希保持 `ahash`/`std` 各自用途，4 处测试 LCG 合并为共享 `test_support::Lcg`。
- GUI 空闲 CPU 优化：主题按 `ThemeKey` 变化才安装，日志行入队时预格式化；输出单位下拉固定交互高度，导航分隔线统一间距且设置项不贴底。
- GUI 交互收口：成功耗时与运行日志统一为整数 ms / 自动换算 s / 最大到 m；并发日志带文件名前缀并支持复制全部日志；固定槽文字统一左基线；终态行可移除；重复开始时弹窗选择跳过已完成或重新转换全部；工作线程数改为「并发数」选择框。
- eframe 空闲重绘修正：仅在活跃任务期间请求 10Hz 重绘，runner 常驻不再让空闲窗口持续自绘。
- GUI 接入 `rust-i18n`：中文 / English 两档界面语言（设置页切换并持久化），字典与枚举 `label_key()` 分离；核心无 locale 状态，日志正文仍固定英文。耗时维持 `26ms` / `01s 023ms` / `1m 01s 234ms` 空格分隔口径。
- GUI 选项框统一 Medium 档 + 固定行高 32px：popup 展开不再撑高行；标题由顶对齐改为行中线对齐；「内置模板」/「自动」缩短默认文案。
- 产物改名：`silkbom.exe` 是 GUI，`silkbom_cli.exe` 是 CLI；删除旧 `silkbom-gui.exe`，构建/验证/文档路径同步。

## 0.6.0 — 2026-11-28

### 解析证据层

- `x1D/x2C` 解析为可选 `BoardIR.constraints` 证据层；`W-CONSTRAINT-UNMODELED` 改为指向该证据层，不再声称 x2C 已供 zone cut-out。IBOM 不读取、不伪造 `constraint_set`。
- `0x12` 跨 V172/V174 印证为 `x10/x12 → x11 → x32/x0D` 原理图脚→符号焊盘链，解析为可选 `BoardIR.pin_map`；它不是板上焊盘/网络真值。

### 样本与 oracle

- 主样本改为 `beaglebone_ai`；`am3352` 样本、golden、mm 适配夹具与 9 个专属 oracle 移除。
- 官方 oracle 只保留可迁移的 3 项（zone 结构、zone 弧/网名、VALUE），迁到 `beaglebone_ai.raw.json`（raw mil，`--unit mil`）。

### 几何与角度（行为变化）

- IR 角度统一改为 BRD 原生 `+θ/+φ`；`absolute_pad_angle = norm(dev + local)`，`local_bound`/`pad_envelope` 的 `dev` 与 `bbox.angle` 同号。关闭 90° 轴序歧义与 45° 热区放大，golden 重生成。
- PLACE_BOUND 按角度和几何类型分流：轴对齐用 AABB 四角，斜置整圆不旋转，斜置纯多边形逐端点逆旋转。`pad_envelope` 是无 PLACE_BOUND 时的已知精度口径。
- zone 起终点重合的 SVG `A` 拆两段 180° 弧（W3C F.6.2），golden 重生成；`W-X01-ARC-BBOX-MISMATCH` 定性为数据质量哨兵，sweep 由 BRD 方向位决定。

### 工程链

- 默认构建只依赖 Rust；C++/Python mapper/upstream IBOM CLI 退出日常链，仅作历史证据或 parity。
- 日志写入失败首次可见：文本模式 warning，JSON 模式 Event JSONL，`AtomicBool` 抑制刷屏；退出码不变。
- `docs/` 全量蒸馏，只保留与代码同步的契约与实施方案；历史流水不随本仓库发布，重复踩坑归纳到 `pitfalls.md`。

## 0.5.1 — 2026-11-25

- HTML 内联 pcbdata 改 gzip(level 6, `mtime=0`) + base64，新增纯 Rust `flate2`；前端解压脚本与模板不变。
- `render.js` 增加 glyph Path2D 缓存，折叠视图直接释放缓冲；BOM Assembly 列移到 References 左侧。
- favicon 改由标题 SVG 动态序列化；HTML 体积与折叠态重绘开销下降。

## 0.5.0 — 2026-11-24

- `mapper::convert` 从 `serde_json::Value` 改为强类型 `IbomDoc`；project 时间与峰值内存下降。
- `schema_version::upgrade_str` 改流式版本探测，读入侧跳过 Value 树。
- render/preview 双路径定型：`render` 读文件保留宽松 Value（兼容官方 exportJson），`preview` 强类型直通。
- 修正 `round_floats` 把 `42.0` 折叠成 `42` 的偏离；JSON 浮点统一走半偶舍入。

## 0.4.0 — 2026-11-24

- CLI 动词分层重命名：`brd2ir→parse`、`mapper→project`、`html→render`、`bom→preview`；`convert` 按阶段编排回归。
- 版本魔数低字节掩码对齐 KiCad；`CARGO_TARGET_DIR` 统一三级解析，修复 verify 全 SKIP。
- 删除空壳 `toolchain/brdenv` 与冗余缓存；脚本硬编码个人路径改占位符。

## 0.3.0 — 2026-11-24

- 采纳 ADR-006，移除 `--values/--bbox/--angles/--drawings/--props` overlay 与 `--stackup`；交付链收敛为纯数据转换。
- 丝印/装配/铜皮改由 BRD 解析侧补全：x14 线段/弧、x28 多边形、x01 弧、x30 文字。
- 验证 HTML 从 6 产物收敛为 3：`bom__brd`、`html__official`、`py__official`。

## 0.2.0 — 2026-11-21

- BoardIR v2 → v3，建立 schema 版本闸门、格式版本矩阵与多样本结构门禁。
- Cadence 17.2 成为唯一 oracle 基线；C++ 第二实现保留为历史交叉参考，不参与默认构建。

## 0.1.0 — 初始开发版本

- Rust 单二进制解析链、IBOM 投影与单文件 HTML 交付雏形。

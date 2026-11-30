# Silkbom GUI

默认桌面入口 `silkbom.exe`；CLI 为 `silkbom_cli.exe`。核心链与真值以 [ARCHITECTURE.md](ARCHITECTURE.md) 为准。栈：`eframe/egui 0.37` + `egui-elegance 0.21.1`，Win10/11、100/125/150% DPI。

## 信息架构

三入口：「首页 → HTML 参数 → 设置」。

- **首页**：转换卡（`.brd` 队列 + 居中 160px 动作槽）、转换选项、日志。入列时 `probe::inspect` 只读 1 KiB 头部，队列行显示文件名/类型/版本/单位（未知显示「未知」）、状态徽标和进度；成功态可打开 HTML/目录，运行中禁止移除。空闲只有「开始转换」，运行改为「停止转换」，互斥态不渲染禁用按钮。
- **HTML 参数**：外观和语言（2）/ 图层与颜色（11）/ 元件文字（7）/ 布局与旋转（7）/ 交互与字段（9）五组，单列写入 `HtmlConfig`，共 36 项。主题与语言为三态：`system`/`light`/`dark`、`system`/`zh-CN`/`en`。「画布显示层」改名「PCB布局」，「画布分栏比例」改名「PCB分栏比例」。图层与颜色内三棵默认收起的树：基础层（焊盘、走线、铜皮、DNP 外框）、装配层、丝印层；装配层与丝印层的总开关放在父节点标题行，子项只留分项开关。点击高亮元件与第一引脚高亮归入交互与字段，前者是开关、后者是三态下拉，不再有高亮层树。元件文字为独立分组，位号 / 规格 / 引脚三行各含「大小 + 显隐 + 恢复默认」，文字描边单独一行。BOM 布局拆为视图组成（仅 BOM / BOM+PCB / 仅 PCB）与排布方向（左右 / 上下）两个选择：仅 BOM 时方向禁用；BOM+PCB 时方向决定 BOM 与 PCB 的相对位置；仅 PCB 时方向决定顶层与底层的相对位置。所有滑块不再响应鼠标滚轮，仅可拖拽 / 键盘调整。`kicad_text_formatting`/`source_sha16`/`ibom_version` 不暴露。
- **设置**：主题、语言、主题色、配置目录、关于，固定在左导航底部。关于卡片里的 `Silkbom v…` 徽章带 GitHub 图标，点击打开 `https://github.com/zyzy811/Silkbom`；版本号取 `silkbom::version::VERSION`，与 CLI `--version` 和 exe VERSIONINFO 同源。图标源 `assets/github.svg` 为 Primer Octicons 官方 `mark-github-16.svg`（MIT，GitHub Inc.），预渲染为白色透明 PNG 内置；运行时按明暗模式上纯黑 / 纯白，不按主题色随意染色，以符合 GitHub 商标使用规则。

原则：主线优先（首页仅「开始转换」实心）、渐进披露、状态可见（徽标 + 行内进度 + 底栏统计）。少于 8 页用平面结构，工作流命令放内容画布。

## 布局与令牌

- 无顶栏；底栏 28px（左「任务 已完成/全部 · 失败 N」，右 `v{版本}`（同源版本常量））。左导航展开 180（可拖至 260）/收起 52，切换与项等高 36px，tooltip 钉右侧，设置 `bottom_up` 留 12px；选中态＝`primary_soft` 底 + 3px 主题色竖条 + 主题色文字。
- 右侧 `auto_shrink([false,true])` 单列，卡片 `take_available_width()` 且必须有标题；16px 卡标题是唯一加粗层级，字段 14px 常规。字段行 32px、标签列 128px、控件上限 360（主题色例外：用满剩余宽度容纳自适应触发器 + 6 预设色块；模板目录/输出目录路径按 360 截断，选择目录与恢复默认按钮紧跟路径文字）；统一 elegance `Button`，静态门禁 `ui_token_policy.rs` 禁止 `theme/` 外硬编码颜色/圆角/字号。
- `theme/tokens.rs` 是颜色/圆角/字号/间距/图标唯一来源：亮底 `#F5F7FA`/卡 `#FFF`/栏 `#ECEFF5`，暗底 `#1C2027`/卡 `#282D36`/栏 `#151920`；主色 `#1677FF` 只做焦点/选中/链接。圆角 4/8/12，字号 14/13/12/16，间距 4/8/12/16/24；队列列 68/44/44、行尾操作区 120。
- 行内 `Select` 用 `widgets::inline_select`：Medium、按最宽选项自适应、最小 96px、上限当前槽，展开不改尺寸。outline 按钮按下叠主题色淡底；控件边框 ≥3:1，hover 浅底，focus 2px 主题色描边。
- 主题色取色器：6 个 24×24 预设 + 自定义弹层（340px 宽、内容高 404、SV 312px、HEX/RGB 两段切换、输入行 28px/数值槽 54px）；触发器宽度按当前色值**实测排版宽度**自适应（HEX 不透明最短、RGBA 半透明最长），上限 240px，超出用单行省略号避免画到边框外——不要用 `glyph_width('0') × 槽位数` 估算（字形未加载时返回 0）。透明度按 `round(a*100/255)` 的 101 固定点量化。队列/日志用原生 `ScrollArea`；滑块悬停满 250ms 才接管滚轮（`widgets::wheel_steps`）。
- 空闲优化：`ThemeKey(mode,accent)` 缓存主题安装，日志行入队时预格式化，仅活跃任务 10Hz 自绘。

## 字段、命名与日志

- `GuiField` 是文案、存储键、分组、默认值与恢复默认的单一来源（20 项）。`shows_reset()` 只给 6 个无法一键回到默认的字段显示恢复按钮；转换开始后所有页面只读。
- 产物路径由核心 `artifact::output_path` 统一：`<stem>_<8 位 FNV-1a hex>.<ext>`，已有同格式后缀不重复叠加；显式输出目录只换目录。耗时走核心 `format_elapsed`（`26ms` / `01s 023ms` / `1m 01s 234ms`）。
- 设置项存 `silkbom.gui.theme` / `silkbom.gui.locale`，配置目录用 `eframe::storage_dir("Silkbom")`；并发数保留键 `max_workers`。
- UI 文案走 `rust-i18n`（`locales/{zh-CN,en}.yml`），三档「跟随系统 / English / 简体中文」，默认简体中文；System 用 `sys-locale`，`zh*`→zh-CN，其余→en。核心零 locale，日志正文原文固定英文，译文只在 GUI 渲染层；`tests/i18n_keys.rs` 锁双字典。
- 日志为两行式单元导轨：前缀 `时间 → 级别 → 来源 → 任务文件 → 正文`，时间本地 `HH:MM:SS.mmm`，级别缩写由核心 `log_level::abbrev` 提供。历史 5000 条、单帧最近 200 条，支持全部/仅警告与错误过滤和复制全部；最小 144 / 最大 220，不引入专用虚拟滚动。

## 核心适配与验证

`core/runner.rs` 用 `Pipeline::new(&sink, cancel)` + `board_to_html()` 走 Parse→Project→Render；`Event::Started/Warning` 驱动阶段与日志，终态经 `Notice` 投递 `Toast`。覆盖/重复转换/关窗确认用 `elegance::Modal`。`src/panic.rs` 安装全局 hook 捕获 panic 文本，`main.rs` 的 `GuardedApp` 包住 eframe `logic`/`ui`/`save`，异常时弹 `runtime-panic` 模态展示消息与源码位置（可关闭或退出）；启动失败用原生消息框兜底。管道只接收 `OutputUnit`，元信息由 `probe` 产生。

```bash
bash build.sh --test-gui   # GUI 测试 + CLI parity + rustfmt（注入 debug CLI）
bash build.sh --build-gui  # release 编译 + 同步 dist/silkbom.exe
bash build.sh --verify     # 核心全门禁
```

不要裸跑 `cargo test -p silkbom-gui`：`cli_parity` 会误拿 release CLI 比对，必须走 `--test-gui`。
